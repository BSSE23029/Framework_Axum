//! Server emit: APIs reach connected sockets through `app.realtime`, always inside one tenant.
use async_trait::async_trait;
use serde_json::Value;
use std::sync::{Arc, RwLock};

/// Implemented by the socket server. `path` names the delegate, `room` is a full room name from below.
#[async_trait]
pub trait Emitter: Send + Sync {
    async fn emit(&self, path: &str, room: String, event: &str, data: &Value);
}

/// Room names are built here only, so no client-chosen name can reach another tenant or a user's own room.
pub fn tenant_room(tenant_id: i64) -> String {
    format!("t{tenant_id}")
}

pub fn user_room(tenant_id: i64, user_id: i64) -> String {
    format!("t{tenant_id}:user:{user_id}")
}

pub fn named_room(tenant_id: i64, name: &str) -> String {
    format!("t{tenant_id}:room:{name}")
}

/// Does nothing until the server has registered its sockets.
#[derive(Clone, Default)]
pub struct Realtime(Arc<RwLock<Option<Arc<dyn Emitter>>>>);

impl Realtime {
    pub fn connect(&self, emitter: Arc<dyn Emitter>) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = Some(emitter);
    }

    async fn emit(&self, path: &str, room: String, event: &str, data: &Value) {
        let emitter = self.0.read().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(emitter) = emitter {
            emitter.emit(path, room, event, data).await;
        }
    }

    pub async fn to_tenant(&self, path: &str, tenant_id: i64, event: &str, data: &Value) {
        self.emit(path, tenant_room(tenant_id), event, data).await;
    }

    pub async fn to_user(&self, path: &str, tenant_id: i64, user_id: i64, event: &str, data: &Value) {
        self.emit(path, user_room(tenant_id, user_id), event, data).await;
    }

    pub async fn to_room(&self, path: &str, tenant_id: i64, room: &str, event: &str, data: &Value) {
        self.emit(path, named_room(tenant_id, room), event, data).await;
    }
}
