//! Socket.IO over a real listener: the handshake, tenant-scoped rooms, server emit and revoked sessions.
use async_trait::async_trait;
use axum::extract::State;
use futures_util::{SinkExt, StreamExt};
use fw_core::{sqlx, App, Incoming, Reply, Result, Route};
use fw_server::{Client, Delegate};
use fw_testkit::Env;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

const PATH: &str = "/chat-socket";
const BIG: &str = "/upload-socket";

fn chats() -> Vec<Arc<dyn Delegate>> {
    vec![Arc::new(Chat(PATH, 1_000_000)), Arc::new(Chat(BIG, 3_000_000))]
}

/// (path, largest message)
struct Chat(&'static str, u64);

#[async_trait]
impl Delegate for Chat {
    fn path(&self) -> &'static str {
        self.0
    }
    fn max_payload(&self) -> u64 {
        self.1
    }
    fn session_recheck(&self) -> Duration {
        Duration::from_millis(200)
    }
    async fn connected(&self, client: &Client) {
        client.emit(
            "ready",
            &json!({ "user": client.ctx().user_id, "query": client.query().contains("room=7") }),
        );
    }
    async fn handle(&self, client: &Client, event: &str, data: Value) -> Result<Option<Value>> {
        let room = data["room"].as_str().unwrap_or_default();
        match event {
            "join" => client.join(room),
            "say" => client.to_room(PATH, room, "said", &data).await,
            "can" => return Ok(Some(json!(client.ctx().can("notify.send")))),
            "size" => return Ok(Some(json!(data["text"].as_str().map_or(0, str::len)))),
            "fail" => return Err(fw_core::Error::Forbidden),
            _ => return Ok(None),
        }
        Ok(Some(json!({ "tenant": client.ctx().tenant_id })))
    }
}

/// An API that emits to the sockets, as a `committed` hook would.
async fn announce(State(app): State<App>, req: Incoming) -> Result<Reply> {
    let ctx = fw_core::authorise(&app, &req, fw_core::Access::Session).await?;
    let data = json!({ "by": ctx.user_id });
    app.realtime
        .to_room(PATH, ctx.tenant_id, "lobby", "room-news", &data)
        .await;
    app.realtime
        .to_user(PATH, ctx.tenant_id, ctx.user_id, "user-news", &data)
        .await;
    app.realtime.to_tenant(PATH, ctx.tenant_id, "tenant-news", &data).await;
    Reply::ok(&data)
}

struct Server {
    env: Env,
    address: String,
}

async fn server() -> Server {
    serve(Env::new().await).await
}

async fn serve(env: Env) -> Server {
    let own = vec![Route::new("POST", "/announce", announce)];
    let router = fw_server::router_with(&env.app, own, chats()).expect("router");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = listener.local_addr().expect("address").to_string();
    tokio::spawn(fw_server::serve(listener, router, std::future::pending()));
    Server { env, address }
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// The parts of Engine.IO 4 and Socket.IO 5 that a client needs.
struct Socket(Ws);

impl Socket {
    /// Returns the socket and the server's answer to the namespace CONNECT (`40...` or `44...`).
    async fn open(address: &str, auth: Value, header: Option<&str>) -> (Self, String) {
        Self::open_on(address, PATH, auth, header).await
    }

    async fn open_on(address: &str, path: &str, auth: Value, header: Option<&str>) -> (Self, String) {
        let url = format!("ws://{address}{path}/?EIO=4&transport=websocket&room=7");
        let mut request = url.into_client_request().expect("request");
        if let Some(token) = header {
            request
                .headers_mut()
                .insert("accesstoken", token.parse().expect("header"));
        }
        let (ws, _) = tokio_tungstenite::connect_async(request).await.expect("upgrade");
        let mut socket = Self(ws);
        assert!(socket.next().await.expect("open").starts_with('0'));
        socket.send(format!("40{auth}")).await;
        let answer = socket.next().await.expect("connect answer");
        (socket, answer)
    }

    async fn join(address: &str, token: &str) -> Self {
        let (mut socket, answer) = Self::open(address, json!({ "token": token }), None).await;
        assert!(answer.starts_with("40"), "{answer}");
        assert_eq!(socket.event().await.0, "ready");
        socket
    }

    async fn send(&mut self, text: String) {
        self.0.send(Message::Text(text.into())).await.expect("send");
    }

    /// The next packet, or `None` once the connection is over or quiet for a second.
    async fn next(&mut self) -> Option<String> {
        loop {
            let frame = tokio::time::timeout(Duration::from_secs(1), self.0.next())
                .await
                .ok()??
                .ok()?;
            match frame {
                // Engine.IO's heartbeat.
                Message::Text(text) if text.as_str() == "2" => self.send("3".into()).await,
                Message::Text(text) => return Some(text.to_string()),
                _ => {}
            }
        }
    }

    async fn event(&mut self) -> (String, Value) {
        let text = self.next().await.expect("event");
        let parts: Value = serde_json::from_str(text.strip_prefix("42").unwrap_or(&text)).expect(&text);
        (parts[0].as_str().expect("name").to_owned(), parts[1].clone())
    }

    /// Emits with acknowledgement id 1 and returns the ack's value.
    async fn ask(&mut self, event: &str, data: Value) -> Value {
        self.send(format!("421{}", json!([event, data]))).await;
        let text = self.next().await.expect("ack");
        let ack: Value = serde_json::from_str(text.strip_prefix("431").expect(&text)).expect("json");
        ack[0].clone()
    }
}

#[tokio::test]
async fn only_a_live_token_connects_and_never_from_the_query() {
    let s = server().await;
    let (_, token) = s.env.user("sock-auth", 1, &["member"]).await;
    for auth in [json!({}), json!({ "token": "junk" })] {
        let (mut socket, answer) = Socket::open(&s.address, auth, None).await;
        assert!(answer.starts_with("44") && answer.contains("Unauthorized"), "{answer}");
        socket.send(format!("42{}", json!(["join", { "room": "x" }]))).await;
        assert_eq!(socket.next().await, None, "a refused socket gets nothing");
    }
    let (_, answer) = Socket::open(&s.address, json!({}), Some(&token)).await;
    assert!(answer.starts_with("40"), "{answer}");

    let url = format!("ws://{}{PATH}/?EIO=4&transport=websocket&token={token}", s.address);
    let (ws, _) = tokio_tungstenite::connect_async(url).await.expect("upgrade");
    let mut socket = Socket(ws);
    socket.next().await.expect("open");
    socket.send("40".into()).await;
    assert!(socket.next().await.expect("answer").starts_with("44"));
}

#[tokio::test]
async fn rooms_and_server_emit_stay_inside_the_tenant() {
    let s = server().await;
    let (first, first_token) = s.env.user("sock-one", 1, &["member"]).await;
    let (_, peer_token) = s.env.user("sock-peer", 1, &["member"]).await;
    let (_, other_token) = s.env.user("sock-two", 2, &["member"]).await;
    let mut one = Socket::join(&s.address, &first_token).await;
    let mut peer = Socket::join(&s.address, &peer_token).await;
    let mut other = Socket::join(&s.address, &other_token).await;
    assert_eq!(one.ask("join", json!({ "room": "lobby" })).await["tenant"], 1);
    assert_eq!(other.ask("join", json!({ "room": "lobby" })).await["tenant"], 2);

    // The same room name in the other tenant is another room.
    other
        .send(format!("42{}", json!(["say", { "room": "lobby", "text": "two" }])))
        .await;
    assert_eq!(other.event().await.1["text"], "two");
    assert_eq!(one.next().await, None);
    // Naming another tenant's or a user's room reaches nobody.
    for room in ["t2:room:lobby".to_owned(), format!("t1:user:{first}")] {
        peer.ask("say", json!({ "room": room })).await;
        assert_eq!(one.next().await, None, "{room}");
        assert_eq!(other.next().await, None, "{room}");
    }

    let res = s.env.call("POST", "/announce", &first_token, Value::Null).await;
    assert_eq!(res.status, 404, "test routes live on the served router only");
    let reply = reqwest::Client::new()
        .post(format!("http://{}/announce", s.address))
        .bearer_auth(&first_token)
        .header("x-device-id", fw_testkit::DEVICE)
        .send()
        .await
        .expect("announce");
    assert_eq!(reply.status(), 200);
    let mut got = [one.event().await.0, one.event().await.0, one.event().await.0];
    got.sort();
    assert_eq!(got, ["room-news", "tenant-news", "user-news"]);
    assert_eq!(
        peer.event().await.0,
        "tenant-news",
        "not the room it never joined, nor another user's"
    );
    assert_eq!(peer.next().await, None);
    assert_eq!(other.next().await, None);
}

#[tokio::test]
async fn pings_answer_errors_are_reported_and_revoked_sessions_are_dropped() {
    let s = server().await;
    let (user, token) = s.env.user("sock-end", 1, &["member"]).await;
    let (mut socket, _) = Socket::open(&s.address, json!({ "token": token }), None).await;
    assert_eq!(
        socket.event().await,
        ("ready".into(), json!({ "user": user, "query": true }))
    );
    socket.send(format!("42{}", json!(["client-ping", 5]))).await;
    assert_eq!(socket.event().await, ("client-pong".into(), json!(5)));
    socket.send(format!("42{}", json!(["fail"]))).await;
    let error = socket.event().await;
    assert_eq!(error.0, "error");
    assert_eq!(error.1, json!({ "event": "fail", "message": "Handler error occurred" }));

    sqlx::query("update sessions set revoked_at = now() where user_id = $1")
        .bind(user)
        .execute(&s.env.app.main)
        .await
        .expect("revoke");
    assert_eq!(socket.event().await.0, "session_ended");
    assert_eq!(socket.next().await.as_deref(), Some("41"));
}

#[tokio::test]
async fn events_are_handled_in_the_order_sent() {
    let s = server().await;
    let (_, token) = s.env.user("sock-order", 1, &["member"]).await;
    let mut socket = Socket::join(&s.address, &token).await;
    socket.send(format!("42{}", json!(["join", { "room": "lobby" }]))).await;
    for n in 0..100 {
        socket
            .send(format!("42{}", json!(["say", { "room": "lobby", "n": n }])))
            .await;
    }
    for n in 0..100 {
        assert_eq!(socket.event().await.1["n"], n);
    }
}

#[tokio::test]
async fn rights_are_the_gates_and_losing_the_tenant_ends_the_connection() {
    let s = server().await;
    let (admin, admin_token) = s.env.user("sock-boss", 1, &["admin"]).await;
    let (_, member_token) = s.env.user("sock-member", 1, &["member"]).await;
    let mut boss = Socket::join(&s.address, &admin_token).await;
    let mut member = Socket::join(&s.address, &member_token).await;
    assert_eq!(boss.ask("can", json!({})).await, true);
    assert_eq!(member.ask("can", json!({})).await, false);

    s.env
        .sql(&format!("update user_roles set active = false where user_id = {admin}"))
        .await;
    assert_eq!(boss.event().await.0, "session_ended");
    assert_eq!(boss.next().await.as_deref(), Some("41"));
    assert_eq!(member.ask("can", json!({})).await, false, "others stay");
}

#[tokio::test]
async fn each_path_has_its_own_message_limit() {
    let s = server().await;
    let (_, token) = s.env.user("sock-big", 1, &["member"]).await;
    let text = json!({ "text": "x".repeat(1_200_000) });
    let (mut big, answer) = Socket::open_on(&s.address, BIG, json!({ "token": token }), None).await;
    assert!(answer.starts_with("40"), "{answer}");
    big.event().await;
    assert_eq!(big.ask("size", text.clone()).await, 1_200_000);

    let mut small = Socket::join(&s.address, &token).await;
    small.send(format!("421{}", json!(["size", text]))).await;
    assert_eq!(small.next().await.as_deref(), Some("41"), "disconnected, not answered");
}

#[tokio::test]
async fn socket_handshakes_are_limited_and_logged() {
    let s = serve(Env::with(|c| c.rate_per_minute = 3, Vec::new()).await).await;
    let url = format!("ws://{}{PATH}/?EIO=4&transport=websocket", s.address);
    for _ in 0..3 {
        tokio_tungstenite::connect_async(url.as_str()).await.expect("upgrade");
    }
    let refused = tokio_tungstenite::connect_async(url.as_str())
        .await
        .expect_err("limited");
    assert!(refused.to_string().contains("429"), "{refused}");
    tokio::time::sleep(Duration::from_millis(200)).await;
    let logged: i64 = sqlx::query_scalar("select count(*) from request_log where path = $1")
        .bind(format!("{PATH}/"))
        .fetch_one(&s.env.app.security)
        .await
        .expect("log");
    assert_eq!(logged, 4);
}

#[tokio::test]
async fn a_socket_path_may_not_swallow_an_api() {
    let env = Env::new().await;
    struct Greedy;
    #[async_trait]
    impl Delegate for Greedy {
        fn path(&self) -> &'static str {
            "/notification"
        }
        async fn handle(&self, _: &Client, _: &str, _: Value) -> Result<Option<Value>> {
            Ok(None)
        }
    }
    assert!(fw_server::router_with(&env.app, Vec::new(), vec![Arc::new(Greedy)]).is_err());
    let nested: Vec<Arc<dyn Delegate>> = vec![Arc::new(Chat("/chat-socket", 1)), Arc::new(Chat("/chat", 1))];
    assert!(fw_server::router_with(&env.app, Vec::new(), nested).is_err());
}
