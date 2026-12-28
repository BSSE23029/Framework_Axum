//! Token check in Rust, everything database-related in the single gate query.
use crate::request::Trace;
use crate::{auth, App, Error, Incoming, Result, Tenancy};
use axum::http::StatusCode;

#[derive(Clone, Copy)]
pub enum Access {
    Public,
    Session,
    Permission(&'static str),
    /// Every one of these permissions.
    All(&'static [&'static str]),
}

#[derive(Clone, Debug, Default)]
pub struct Ctx {
    pub user_id: i64,
    pub tenant_id: i64,
    pub role_id: i64,
    pub scope: String,
    /// What the gate found: role permissions in this tenant plus live plan grants.
    pub permissions: Vec<String>,
    /// This tenant, plus its descendants when the scope is `tree`.
    pub tenant_ids: Vec<i64>,
    pub seniority: i32,
    pub department_id: Option<i64>,
    pub designation_id: Option<i64>,
    pub session_id: uuid::Uuid,
    pub device_uid: String,
    pub platform: String,
    pub needs_refresh: bool,
    pub renewed_token: Option<String>,
    /// The files of a multipart request, so hooks and handlers can read them.
    pub files: std::sync::Arc<Vec<crate::request::Upload>>,
}

impl Ctx {
    pub fn can(&self, permission: &str) -> bool {
        self.permissions.iter().any(|p| p == permission)
    }
}

pub async fn authorise(app: &App, req: &Incoming, access: Access) -> Result<Ctx> {
    let device_uid = req.header("x-device-id").unwrap_or("unknown").to_owned();
    let platform = req.header("x-platform").unwrap_or("unknown").to_owned();
    let mut ctx = Ctx {
        device_uid,
        platform,
        files: req.files.clone(),
        ..Ctx::default()
    };
    let needed: Vec<String> = match access {
        Access::Public => return Ok(ctx),
        Access::Session => Vec::new(),
        Access::Permission(p) => vec![p.to_owned()],
        Access::All(all) => all.iter().map(|p| (*p).to_owned()).collect(),
    };
    let token = req.header("authorization").and_then(|v| v.strip_prefix("Bearer "));
    let claims = auth::verify(app, token.ok_or(Error::Unauthorised("missing_token"))?)?;
    let acting: Option<i64> = match req.header("x-acting-role") {
        Some(v) => Some(
            v.parse()
                .map_err(|_| Error::BadRequest("x-acting-role must be a number".into()))?,
        ),
        None => None,
    };
    let ask = Ask {
        device: Some(ctx.device_uid.clone()),
        acting,
        needed,
        log_as: Some(format!("{} {}", req.method, req.path)),
        renew: auth::wants_renewal(&claims),
    };
    gate(app, &claims, &mut ctx, ask, Some(&req.trace)).await?;
    Ok(ctx)
}

/// A socket's handshake and rechecks: the same gate, without a device id, which socket clients do not send.
/// `log_as` records the call in `user_activity`.
pub async fn authorise_socket(app: &App, claims: &auth::Claims, log_as: Option<String>) -> Result<Ctx> {
    let mut ctx = Ctx::default();
    let ask = Ask {
        device: None,
        acting: None,
        needed: Vec::new(),
        log_as,
        renew: false,
    };
    gate(app, claims, &mut ctx, ask, None).await?;
    Ok(ctx)
}

/// What the gate query is asked.
struct Ask {
    device: Option<String>,
    acting: Option<i64>,
    needed: Vec<String>,
    log_as: Option<String>,
    renew: bool,
}

async fn gate(app: &App, claims: &auth::Claims, ctx: &mut Ctx, ask: Ask, trace: Option<&Trace>) -> Result<()> {
    let row = sqlx::query_file!(
        "src/sql/gate.sql",
        claims.sid,
        claims.sub,
        ask.device,
        ask.acting,
        &ask.needed,
        ask.log_as,
        ask.renew,
        (app.cfg.tenancy == Tenancy::None).then_some(1_i64)
    )
    .fetch_one(&app.main)
    .await?;
    if let Some(trace) = trace {
        trace.identify(claims.sub, row.tenant_id);
    }
    match row.reason.as_str() {
        "ok" => {}
        "denied" | "role_not_owned" => return Err(Error::Forbidden),
        "expired" => return Err(Error::Unauthorised("session_expired")),
        "device_mismatch" => return Err(Error::Unauthorised("device_mismatch")),
        _ => return Err(Error::Unauthorised("invalid_session")),
    }
    ctx.user_id = claims.sub;
    ctx.session_id = claims.sid;
    ctx.tenant_id = row.tenant_id.unwrap_or_default();
    ctx.role_id = row.role_id.unwrap_or_default();
    ctx.scope = row.scope.unwrap_or_default();
    ctx.needs_refresh = row.needs_refresh;
    ctx.permissions = row.permissions;
    ctx.tenant_ids = row.tenant_ids;
    ctx.seniority = row.seniority.unwrap_or(i32::MAX);
    ctx.department_id = row.department_id;
    ctx.designation_id = row.designation_id;
    if ask.renew {
        ctx.renewed_token = Some(auth::sign(app, claims.sub, claims.sid)?);
    }
    Ok(())
}

/// For `otp: true` APIs: the caller's device must have passed an OTP check.
pub async fn require_trusted_device(app: &App, ctx: &Ctx) -> Result<()> {
    let trusted = sqlx::query_file_scalar!("src/sql/trusted_device.sql", ctx.session_id)
        .fetch_one(&app.main)
        .await?;
    match trusted {
        true => Ok(()),
        false => Err(Error::Custom(
            StatusCode::FORBIDDEN,
            "otp_required",
            "verify this device with a one-time code".into(),
        )),
    }
}
