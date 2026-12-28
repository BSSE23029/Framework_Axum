//! S3 presigned URLs, signed with AWS SigV4 by hand (no AWS SDK).
use async_trait::async_trait;
use fw_core::storage::Storage;
use fw_core::{config::var, Error, Result};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

#[derive(Clone)]
pub struct S3 {
    region: String,
    access: String,
    secret: String,
    bucket: String,
    endpoint: String,
    http: reqwest::Client,
}

impl S3 {
    /// Config: S3_REGION, S3_ACCESS_KEY, S3_SECRET_ACCESS_KEY, S3_BUCKET, optional S3_ENDPOINT.
    pub fn from_env(http: reqwest::Client) -> Result<Self> {
        let need = |k: &'static str| var(k).ok_or(Error::NotImplemented(k));
        let region = need("S3_REGION")?;
        let endpoint = var("S3_ENDPOINT").unwrap_or_else(|| format!("https://s3.{region}.amazonaws.com"));
        Ok(Self {
            access: need("S3_ACCESS_KEY")?,
            secret: need("S3_SECRET_ACCESS_KEY")?,
            bucket: need("S3_BUCKET")?,
            region,
            endpoint,
            http,
        })
    }

    /// The same account and region, another bucket when one is named.
    pub fn in_bucket(mut self, bucket: Option<String>) -> Self {
        self.bucket = bucket.unwrap_or(self.bucket);
        self
    }

    /// Path-style presigned URL for `method` on `key`, valid for `expires` seconds.
    fn signed(&self, method: &str, key: &str, expires: u32) -> String {
        let now = chrono::Utc::now();
        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date = &amz_date[..8];
        let endpoint = self.endpoint.trim_end_matches('/');
        let host = endpoint.split("://").last().unwrap_or(endpoint);
        let scope = format!("{date}/{}/s3/aws4_request", self.region);
        let path = format!(
            "/{}/{}",
            enc(&self.bucket),
            key.split('/').map(enc).collect::<Vec<_>>().join("/")
        );
        let query = [
            ("X-Amz-Algorithm", "AWS4-HMAC-SHA256".to_owned()),
            ("X-Amz-Credential", format!("{}/{scope}", self.access)),
            ("X-Amz-Date", amz_date.clone()),
            ("X-Amz-Expires", expires.to_string()),
            ("X-Amz-SignedHeaders", "host".to_owned()),
        ];
        let canonical_query = query
            .iter()
            .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
            .collect::<Vec<_>>()
            .join("&");
        let canonical = format!("{method}\n{path}\n{canonical_query}\nhost:{host}\n\nhost\nUNSIGNED-PAYLOAD");
        let to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
            hex::encode(Sha256::digest(canonical.as_bytes()))
        );
        let k_date = mac(format!("AWS4{}", self.secret).as_bytes(), date.as_bytes());
        let k_region = mac(&k_date, self.region.as_bytes());
        let k_service = mac(&k_region, b"s3");
        let k_signing = mac(&k_service, b"aws4_request");
        let signature = hex::encode(mac(&k_signing, to_sign.as_bytes()));
        format!("{endpoint}{path}?{canonical_query}&X-Amz-Signature={signature}")
    }
}

impl S3 {
    async fn call(&self, method: reqwest::Method, key: &str, body: Option<Vec<u8>>) -> Result<reqwest::Response> {
        let url = self.signed(method.as_str(), key, 300);
        let request = self.http.request(method, url);
        let request = match body {
            Some(bytes) => request.body(bytes),
            None => request,
        };
        let response = request.send().await?;
        match response.status() {
            reqwest::StatusCode::NOT_FOUND => Err(Error::NotFound),
            s if !s.is_success() => Err(Error::Upstream(format!("storage returned {s}"))),
            _ => Ok(response),
        }
    }
}

#[async_trait]
impl Storage for S3 {
    fn name(&self) -> &'static str {
        "s3"
    }

    async fn put(&self, key: &str, bytes: &[u8], _content_type: &str) -> Result<()> {
        self.call(reqwest::Method::PUT, key, Some(bytes.to_vec())).await?;
        Ok(())
    }

    async fn get(&self, key: &str) -> Result<Vec<u8>> {
        Ok(self
            .call(reqwest::Method::GET, key, None)
            .await?
            .bytes()
            .await?
            .to_vec())
    }

    async fn delete(&self, key: &str) -> Result<()> {
        self.call(reqwest::Method::DELETE, key, None).await?;
        Ok(())
    }

    async fn size(&self, key: &str) -> Result<i64> {
        let response = self.call(reqwest::Method::HEAD, key, None).await?;
        response
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| Error::Upstream("no content-length from storage".into()))
    }

    fn presign(&self, method: &str, key: &str, seconds: u32) -> Option<String> {
        Some(self.signed(method, key, seconds))
    }
}

fn mac(key: &[u8], data: &[u8]) -> Vec<u8> {
    // HMAC accepts keys of any length, so this cannot fail.
    let mut m = Hmac::<Sha256>::new_from_slice(key).expect("hmac accepts any key length");
    m.update(data);
    m.finalize().into_bytes().to_vec()
}

/// RFC 3986 unreserved characters pass through; everything else is percent-encoded.
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
