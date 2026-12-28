//! Azure Blob with account-key service SAS URLs, signed by hand like `s3.rs` (no Azure SDK).
//! Uploads go through the server: a direct PUT needs an `x-ms-blob-type` header a URL cannot carry.
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use fw_core::storage::Storage;
use fw_core::{config::var, Error, Result};
use hmac::{Hmac, Mac};
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use sha2::Sha256;

const VERSION: &str = "2020-12-06";

pub struct Azure {
    account: String,
    key: Vec<u8>,
    container: String,
    endpoint: String,
    http: reqwest::Client,
}

impl Azure {
    /// Config: AZURE_STORAGE_ACCOUNT, AZURE_STORAGE_KEY, AZURE_STORAGE_CONTAINER, optional AZURE_BLOB_ENDPOINT.
    pub fn from_env(http: reqwest::Client) -> Result<Self> {
        let need = |k: &'static str| var(k).ok_or(Error::NotImplemented(k));
        let account = need("AZURE_STORAGE_ACCOUNT")?;
        Ok(Self {
            key: B64
                .decode(need("AZURE_STORAGE_KEY")?)
                .map_err(|_| Error::Internal("AZURE_STORAGE_KEY is not base64".into()))?,
            container: need("AZURE_STORAGE_CONTAINER")?,
            endpoint: var("AZURE_BLOB_ENDPOINT").unwrap_or_else(|| format!("https://{account}.blob.core.windows.net")),
            account,
            http,
        })
    }

    /// A URL for one blob with `permissions` ("r", "cw", "d"), valid for `seconds`.
    fn sas(&self, permissions: &str, key: &str, seconds: u32) -> String {
        let expiry = (chrono::Utc::now() + chrono::Duration::seconds(seconds.into()))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let resource = format!("/blob/{}/{}/{key}", self.account, self.container);
        // Field order: https://learn.microsoft.com/rest/api/storageservices/create-service-sas (2020-12-06).
        // sp, st, se, resource, si, sip, spr, sv, sr, snapshot, ses, rscc, rscd, rsce, rscl, rsct
        let to_sign = [
            permissions,
            "",
            &expiry,
            &resource,
            "",
            "",
            "",
            VERSION,
            "b",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
        ]
        .join("\n");
        // HMAC accepts keys of any length, so this cannot fail.
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.key).expect("hmac accepts any key length");
        mac.update(to_sign.as_bytes());
        let signature = B64.encode(mac.finalize().into_bytes());
        // Keys are generated here (uuid and extension), and base64 needs only these three escapes.
        let signature = signature.replace('+', "%2B").replace('/', "%2F").replace('=', "%3D");
        let endpoint = self.endpoint.trim_end_matches('/');
        format!(
            "{endpoint}/{}/{key}?sv={VERSION}&sr=b&sp={permissions}&se={}&sig={signature}",
            self.container,
            expiry.replace(':', "%3A")
        )
    }

    fn request(&self, method: Method, permissions: &str, key: &str) -> RequestBuilder {
        self.http.request(method, self.sas(permissions, key, 300))
    }
}

async fn send(request: RequestBuilder) -> Result<Response> {
    let response = request.send().await?;
    match response.status() {
        StatusCode::NOT_FOUND => Err(Error::NotFound),
        s if !s.is_success() => Err(Error::Upstream(format!("storage returned {s}"))),
        _ => Ok(response),
    }
}

#[async_trait]
impl Storage for Azure {
    fn name(&self) -> &'static str {
        "azure"
    }

    async fn put(&self, key: &str, bytes: &[u8], content_type: &str) -> Result<()> {
        let request = self
            .request(Method::PUT, "cw", key)
            .header("x-ms-blob-type", "BlockBlob")
            .header("x-ms-blob-content-type", content_type)
            .body(bytes.to_vec());
        send(request).await?;
        Ok(())
    }

    async fn get(&self, key: &str) -> Result<Vec<u8>> {
        Ok(send(self.request(Method::GET, "r", key)).await?.bytes().await?.to_vec())
    }

    async fn delete(&self, key: &str) -> Result<()> {
        send(self.request(Method::DELETE, "d", key)).await?;
        Ok(())
    }

    async fn size(&self, key: &str) -> Result<i64> {
        send(self.request(Method::HEAD, "r", key))
            .await?
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| Error::Upstream("no content-length from storage".into()))
    }

    fn presign(&self, method: &str, key: &str, seconds: u32) -> Option<String> {
        (method == "GET").then(|| self.sas("r", key, seconds))
    }
}
