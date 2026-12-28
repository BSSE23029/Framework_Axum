//! Socket.IO (protocol 5, WebSocket transport) for the existing clients: one delegate per path, as in Node.
//! The token comes in `auth.token` or the `accesstoken` header, never the query. Every room is inside the
//! caller's tenant, which comes from the database.
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use fw_core::realtime::{named_room, tenant_room, user_room, Emitter};
use fw_core::{access::authorise_socket, auth, App, Ctx, Error, Result};
use serde_json::{json, Value};
use socketioxide::adapter::LocalAdapter;
use socketioxide::extract::{AckSender, Event, SocketRef, TryData};
use socketioxide::handler::{ConnectHandler, FromMessageParts};
pub use socketioxide::socket::DisconnectReason;
use socketioxide::socket::Socket;
use socketioxide::{SocketIo, TransportType};
use tokio::sync::mpsc;

/// Events a connection may have waiting; a client that gets further ahead is disconnected.
const WAITING: usize = 256;

/// The events of one socket path.
#[async_trait]
pub trait Delegate: Send + Sync + 'static {
    /// The client's `path` option, such as `/chat-socket`.
    fn path(&self) -> &'static str;

    /// One inbound event. A connection's events are handled one at a time, in the order sent. A returned value answers the client's acknowledgement callback; an error reaches
    /// the client as an `error` event. Check here that `client.ctx()` may join or act on what `data` names.
    async fn handle(&self, client: &Client, event: &str, data: Value) -> Result<Option<Value>>;

    async fn connected(&self, _client: &Client) {}

    async fn disconnected(&self, _client: &Client, _reason: DisconnectReason) {}

    /// Largest event a client may send on this path; a larger one closes the connection. It is checked after
    /// the message is received, which the WebSocket library itself caps at 64 MB.
    fn max_payload(&self) -> u64 {
        1_000_000
    }

    /// How often an open connection's session is checked again.
    fn session_recheck(&self) -> Duration {
        Duration::from_secs(60)
    }
}

/// One authenticated connection. It offers only tenant-scoped rooms, never the raw socket.
pub struct Client {
    pub app: App,
    claims: auth::Claims,
    ctx: RwLock<Arc<Ctx>>,
    tenant_id: i64,
    socket: SocketRef,
}

impl Client {
    /// Who this is, as of the last session check.
    pub fn ctx(&self) -> Arc<Ctx> {
        self.ctx.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The handshake query string; anything in it is the client's claim, not an identity.
    pub fn query(&self) -> &str {
        self.socket.req_parts().uri.query().unwrap_or_default()
    }

    pub fn join(&self, room: &str) {
        self.socket.join(named_room(self.tenant_id, room));
    }

    pub fn leave(&self, room: &str) {
        self.socket.leave(named_room(self.tenant_id, room));
    }

    /// To this connection only.
    pub fn emit(&self, event: &str, data: &Value) {
        if let Err(e) = self.socket.emit(event, data) {
            tracing::debug!(%e, event, "socket emit failed");
        }
    }

    /// To everyone in the room, this connection included if it joined.
    pub async fn to_room(&self, path: &str, room: &str, event: &str, data: &Value) {
        self.app.realtime.to_room(path, self.tenant_id, room, event, data).await;
    }
}

struct Servers(HashMap<&'static str, SocketIo>);

#[async_trait]
impl Emitter for Servers {
    async fn emit(&self, path: &str, room: String, event: &str, data: &Value) {
        let Some(io) = self.0.get(path) else {
            tracing::warn!(path, "no socket delegate on this path");
            return;
        };
        if let Err(e) = io.to(room).emit(event, data).await {
            tracing::warn!(%e, path, event, "socket emit failed");
        }
    }
}

/// Puts each delegate in front of the router and connects `app.realtime`. A socket path takes every request
/// that starts with it, so it may not be the start of an API route.
pub fn attach(app: &App, mut router: Router, routes: &[&str], delegates: Vec<Arc<dyn Delegate>>) -> Result<Router> {
    let mut servers = HashMap::new();
    for delegate in delegates {
        let path = delegate.path();
        let overlaps = |other: &&str| other.starts_with(path) || path.starts_with(*other);
        let taken = path.len() < 2 || servers.keys().any(overlaps) || routes.iter().any(|r| r.starts_with(path));
        if taken || !path.starts_with('/') {
            return Err(Error::Internal(format!("socket path {path} is not free")));
        }
        let (layer, io) = SocketIo::builder()
            .req_path(path)
            .transports([TransportType::Websocket])
            .ping_interval(Duration::from_secs(25))
            .ping_timeout(Duration::from_secs(20))
            .max_payload(delegate.max_payload())
            .build_layer();
        let app = app.clone();
        let authenticate = move |socket: SocketRef, TryData(data): TryData<Value>| {
            let (app, delegate) = (app.clone(), delegate.clone());
            async move { open(app, delegate, socket, data.ok()).await }
        };
        io.ns("/", connected.with(authenticate));
        router = router.layer(layer);
        servers.insert(path, io);
    }
    app.realtime.connect(Arc::new(Servers(servers)));
    Ok(router)
}

/// What waits for the connection's worker.
enum Job {
    Event { name: String, data: Value, ack: AckSender },
    Closed(DisconnectReason),
}

#[derive(Clone)]
struct Session {
    client: Arc<Client>,
    delegate: Arc<dyn Delegate>,
    queue: mpsc::Sender<Job>,
}

/// The handshake. The worker, handlers and rooms are set up here, before the client is told it is connected.
async fn open(
    app: App,
    delegate: Arc<dyn Delegate>,
    socket: SocketRef,
    data: Option<Value>,
) -> std::result::Result<(), &'static str> {
    let header = socket.req_parts().headers.get("accesstoken");
    let token = data
        .as_ref()
        .and_then(|d| d["token"].as_str())
        .or_else(|| header.and_then(|v| v.to_str().ok()))
        .unwrap_or_default();
    let log_as = format!("SOCKET {}", delegate.path());
    let signed_in = async {
        let claims = auth::verify(&app, token)?;
        let ctx = authorise_socket(&app, &claims, Some(log_as)).await?;
        Ok::<_, Error>((claims, ctx))
    };
    let (claims, ctx) = signed_in.await.map_err(|e| {
        tracing::warn!(%e, path = delegate.path(), "socket refused");
        "Unauthorized"
    })?;

    socket.join([tenant_room(ctx.tenant_id), user_room(ctx.tenant_id, ctx.user_id)]);
    let client = Arc::new(Client {
        app,
        claims,
        tenant_id: ctx.tenant_id,
        ctx: RwLock::new(Arc::new(ctx)),
        socket: socket.clone(),
    });
    let (queue, jobs) = mpsc::channel(WAITING);
    tokio::spawn(work(client.clone(), delegate.clone(), jobs));
    socket.extensions.insert(Session {
        client,
        delegate,
        queue,
    });
    socket.on_fallback(async |_: Queued| {});
    socket.on_disconnect(closed);
    Ok(())
}

/// Runs one connection's hooks and events, one after another.
async fn work(client: Arc<Client>, delegate: Arc<dyn Delegate>, mut jobs: mpsc::Receiver<Job>) {
    delegate.connected(&client).await;
    while let Some(job) = jobs.recv().await {
        match job {
            Job::Event { name, data, ack } => match delegate.handle(&client, &name, data).await {
                Ok(Some(reply)) => {
                    let _ = ack.send(&reply);
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!(event = %name, error = %e, "socket delegate failed");
                    client.emit("error", &json!({ "event": name, "message": "Handler error occurred" }));
                }
            },
            Job::Closed(reason) => {
                delegate.disconnected(&client, reason).await;
                break;
            }
        }
    }
}

fn size(value: &socketioxide::handler::Value) -> usize {
    match value {
        socketioxide::handler::Value::Str(text, files) => {
            text.len() + files.iter().flatten().map(|f| f.len()).sum::<usize>()
        }
        socketioxide::handler::Value::Bytes(bytes) => bytes.len(),
    }
}

/// Queues an event while the packet is being read: socketioxide starts a task per handler, which loses the order.
struct Queued;

impl FromMessageParts<LocalAdapter> for Queued {
    type Error = std::convert::Infallible;

    fn from_message_parts(
        socket: &Arc<Socket<LocalAdapter>>,
        value: &mut socketioxide::handler::Value,
        ack_id: &Option<i64>,
    ) -> std::result::Result<Self, Self::Error> {
        let Some(Session {
            client,
            delegate,
            queue,
        }) = socket.extensions.get::<Session>()
        else {
            return Ok(Self);
        };
        // socketioxide limits polling only, so WebSocket messages are measured here.
        if size(value) as u64 > delegate.max_payload() {
            tracing::warn!(user = client.ctx().user_id, "socket message too large");
            let _ = socket.clone().disconnect();
            return Ok(Self);
        }
        let Ok(Event(name)) = Event::from_message_parts(socket, value, ack_id) else {
            return Ok(Self);
        };
        let data = TryData::<Value>::from_message_parts(socket, value, ack_id)
            .ok()
            .and_then(|d| d.0.ok())
            .unwrap_or_default();
        // Answered at once, so a busy handler does not look like a lost connection.
        if name == "client-ping" {
            client.emit("client-pong", &data);
            return Ok(Self);
        }
        let Ok(ack) = AckSender::from_message_parts(socket, value, ack_id);
        if queue.try_send(Job::Event { name, data, ack }).is_err() {
            tracing::warn!(
                user = client.ctx().user_id,
                "socket events arrive faster than they are handled"
            );
            let _ = socket.clone().disconnect();
        }
        Ok(Self)
    }
}

async fn connected(socket: SocketRef) {
    let Some(Session { client, delegate, .. }) = socket.extensions.get::<Session>() else {
        return;
    };
    while socket.connected() {
        tokio::time::sleep(delegate.session_recheck()).await;
        if !socket.connected() {
            break;
        }
        match authorise_socket(&client.app, &client.claims, None).await {
            Ok(ctx) if ctx.tenant_id == client.tenant_id => {
                *client.ctx.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(ctx);
                continue;
            }
            Ok(_) | Err(Error::Unauthorised(_) | Error::Forbidden) => {}
            // Ending it here would be for good: clients do not reconnect after a server disconnect.
            Err(e) => {
                tracing::error!(%e, "socket session recheck failed");
                continue;
            }
        }
        client.emit("session_ended", &json!({}));
        let _ = socket.clone().disconnect();
        break;
    }
}

async fn closed(socket: SocketRef, reason: DisconnectReason) {
    if let Some(Session { queue, .. }) = socket.extensions.get::<Session>() {
        socket.extensions.clear();
        let _ = queue.send(Job::Closed(reason)).await;
    }
}
