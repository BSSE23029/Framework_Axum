use std::env;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tenancy {
    None,
    Shared,
    PerDatabase,
}

#[derive(Clone)]
pub struct Config {
    pub bind: String,
    pub database_url: String,
    pub security_database_url: String,
    pub jwt_secret: String,
    pub tenancy: Tenancy,
    pub rate_per_minute: u32,
    pub body_limit: usize,
    pub cors_origins: Vec<String>,
    /// Proxies whose `x-forwarded-for` is believed.
    pub trusted_proxies: Vec<std::net::IpAddr>,
}

/// Reads one setting; crates use this for their own keys so naming stays uniform.
pub fn var(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.is_empty())
}

impl Config {
    pub fn from_env() -> crate::Result<Self> {
        Self::read(var)
    }

    /// Reads and checks every setting, so one start reports everything that is wrong.
    pub fn read(get: impl Fn(&str) -> Option<String>) -> crate::Result<Self> {
        let mut wrong = Vec::new();
        let mut need = |key: &str| {
            get(key).unwrap_or_else(|| {
                wrong.push(format!("{key} is not set"));
                String::new()
            })
        };
        let database_url = need("DATABASE_URL");
        let security_database_url = need("SECURITY_DATABASE_URL");
        let jwt_secret = need("JWT_SECRET");
        if !jwt_secret.is_empty() && jwt_secret.len() < 32 {
            wrong.push("JWT_SECRET needs 32 characters or more".into());
        }
        let tenancy = match get("TENANCY").as_deref() {
            None | Some("shared") => Tenancy::Shared,
            Some("none") => Tenancy::None,
            Some("database") => Tenancy::PerDatabase,
            Some(_) => {
                wrong.push("TENANCY is none, shared or database".into());
                Tenancy::Shared
            }
        };
        let rate_per_minute = number(&get, "RATE_PER_MINUTE", 100, &mut wrong);
        let body_limit = number(&get, "BODY_LIMIT", 10 * 1024 * 1024, &mut wrong);
        let listed = |key: &str| get(key).unwrap_or_default();
        let cors_origins: Vec<String> = listed("CORS_ORIGINS")
            .split(',')
            .map(|o| o.trim().to_owned())
            .filter(|o| !o.is_empty())
            .collect();
        if cors_origins
            .iter()
            .any(|o| !o.starts_with("http://") && !o.starts_with("https://"))
        {
            wrong.push("CORS_ORIGINS are full origins, such as https://app.example.com".into());
        }
        let mut trusted_proxies = Vec::new();
        for ip in listed("TRUSTED_PROXIES")
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            match ip.parse() {
                Ok(ip) => trusted_proxies.push(ip),
                Err(_) => wrong.push(format!("TRUSTED_PROXIES: {ip} is not an IP address")),
            }
        }
        if !wrong.is_empty() {
            return Err(crate::Error::Internal(wrong.join("; ")));
        }
        Ok(Self {
            bind: get("BIND").unwrap_or_else(|| "127.0.0.1:8080".into()),
            database_url,
            security_database_url,
            jwt_secret,
            tenancy,
            rate_per_minute,
            body_limit,
            cors_origins,
            trusted_proxies,
        })
    }
}

fn number<T: std::str::FromStr>(
    get: impl Fn(&str) -> Option<String>,
    key: &str,
    default: T,
    wrong: &mut Vec<String>,
) -> T {
    match get(key).map(|v| v.parse()) {
        None => default,
        Some(Ok(n)) => n,
        Some(Err(_)) => {
            wrong.push(format!("{key} is not a number"));
            default
        }
    }
}
