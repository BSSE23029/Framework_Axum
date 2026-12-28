//! Authorize.net Accept Hosted. Checkout gets a token from getHostedPaymentPageRequest; webhooks carry
//! `X-ANET-Signature: sha512=<HMAC-SHA512 of the raw body, keyed by the signature key>`.
use super::{Checkout, Gateway, Outcome, Payment, Status};
use crate::util::{decimal, hmac_sha512_hex, need, same};
use async_trait::async_trait;
use fw_core::{config, Error, Incoming, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub struct AuthorizeNet {
    login: String,
    key: String,
    signature_key: String,
    api: String,
    page: String,
}

impl AuthorizeNet {
    pub fn from_env() -> Result<Self> {
        let what = "Authorize.net is not configured";
        Ok(Self {
            login: need("AUTHORIZE_NET_LOGIN_ID", what)?,
            key: need("AUTHORIZE_NET_TRANSACTION_KEY", what)?,
            signature_key: need("AUTHORIZE_NET_SIGNATURE_KEY", what)?,
            api: config::var("AUTHORIZE_NET_API_URL").unwrap_or_else(|| "https://apitest.authorize.net".into()),
            page: config::var("AUTHORIZE_NET_PAGE_URL")
                .unwrap_or_else(|| "https://test.authorize.net/payment/payment".into()),
        })
    }
}

/// Authorize.net validates its JSON against an XML schema, so field order matters; `serde_json::Value`
/// would sort the keys.
fn ordered(fields: &[(&str, String)]) -> String {
    let body: Vec<String> = fields.iter().map(|(k, v)| format!("{}:{v}", text(k))).collect();
    format!("{{{}}}", body.join(","))
}

fn text(value: &str) -> String {
    Value::from(value).to_string()
}

/// The answer to charging a stored card. `Unknown` must never be retried blindly.
pub enum Charge {
    Paid(String),
    Declined,
    Unknown,
}

impl AuthorizeNet {
    async fn api(&self, http: &reqwest::Client, request: &str, fields: &[(&str, String)]) -> Result<Value> {
        let auth = ordered(&[("name", text(&self.login)), ("transactionKey", text(&self.key))]);
        let mut all = vec![("merchantAuthentication", auth)];
        all.extend_from_slice(fields);
        let res = http
            .post(format!("{}/xml/v1/request.api", self.api))
            .header("content-type", "application/json")
            .body(ordered(&[(request, ordered(&all))]))
            .send()
            .await?;
        let body = res.text().await?;
        serde_json::from_str(body.trim_start_matches('\u{feff}')).map_err(|e| Error::Upstream(e.to_string()))
    }

    /// Stores a card tokenised in the browser by Accept.js; card numbers never reach this server.
    pub async fn create_profile(
        &self,
        http: &reqwest::Client,
        customer: &str,
        email: &str,
        descriptor: &str,
        value: &str,
    ) -> Result<(String, String)> {
        let opaque = ordered(&[("dataDescriptor", text(descriptor)), ("dataValue", text(value))]);
        let payment = ordered(&[("payment", ordered(&[("opaqueData", opaque)]))]);
        let profile = ordered(&[
            ("merchantCustomerId", text(customer)),
            ("email", text(email)),
            ("paymentProfiles", payment),
        ]);
        let v = self
            .api(
                http,
                "createCustomerProfileRequest",
                &[("profile", profile), ("validationMode", text("testMode"))],
            )
            .await?;
        match (
            v["customerProfileId"].as_str(),
            v["customerPaymentProfileIdList"][0].as_str(),
        ) {
            (Some(c), Some(p)) if v["messages"]["resultCode"] == "Ok" => Ok((c.to_owned(), p.to_owned())),
            _ => Err(Error::BadRequest("authorize.net refused the card".into())),
        }
    }

    pub async fn charge(
        &self,
        http: &reqwest::Client,
        (customer, profile): (&str, &str),
        amount_cents: i64,
        reference: &str,
    ) -> Charge {
        let payment = ordered(&[("paymentProfileId", text(profile))]);
        let request = ordered(&[
            ("transactionType", text("authCaptureTransaction")),
            ("amount", text(&decimal(amount_cents))),
            (
                "profile",
                ordered(&[("customerProfileId", text(customer)), ("paymentProfile", payment)]),
            ),
            ("order", ordered(&[("invoiceNumber", text(reference))])),
        ]);
        let fields = [("refId", text(reference)), ("transactionRequest", request)];
        let Ok(v) = self.api(http, "createTransactionRequest", &fields).await else {
            return Charge::Unknown;
        };
        let result = &v["transactionResponse"];
        match result["responseCode"].as_str() {
            Some("1") => result["transId"]
                .as_str()
                .map_or(Charge::Unknown, |id| Charge::Paid(id.to_owned())),
            Some("2") | Some("3") => Charge::Declined,
            // Held for review, or no transaction answer at all: the webhook settles it later.
            _ => Charge::Unknown,
        }
    }
}

#[async_trait]
impl Gateway for AuthorizeNet {
    fn name(&self) -> &'static str {
        "authorize_net"
    }

    async fn checkout(&self, http: &reqwest::Client, p: &Payment) -> Result<Checkout> {
        let order = ordered(&[
            ("invoiceNumber", text(&p.reference)),
            ("description", text(&p.description)),
        ]);
        let request = ordered(&[
            ("transactionType", text("authCaptureTransaction")),
            ("amount", text(&decimal(p.amount_cents))),
            ("order", order),
        ]);
        let options = json!({ "showReceipt": false, "url": p.return_url, "urlText": "Continue",
            "cancelUrl": p.return_url, "cancelUrlText": "Cancel" });
        let setting = ordered(&[
            ("settingName", text("hostedPaymentReturnOptions")),
            ("settingValue", text(&options.to_string())),
        ]);
        let settings = ordered(&[("setting", format!("[{setting}]"))]);
        let fields = [("transactionRequest", request), ("hostedPaymentSettings", settings)];
        let v = self.api(http, "getHostedPaymentPageRequest", &fields).await?;
        let token = v["token"].as_str().filter(|_| v["messages"]["resultCode"] == "Ok");
        let token = token.ok_or_else(|| Error::Upstream("authorize.net refused the checkout".into()))?;
        Ok(Checkout {
            url: self.page.clone(),
            method: "POST",
            fields: BTreeMap::from([("token".to_owned(), token.to_owned())]),
            gateway_ref: None,
        })
    }

    fn verify(&self, req: &Incoming) -> Result<Outcome> {
        let header = req
            .header("x-anet-signature")
            .ok_or(Error::Unauthorised("bad_signature"))?;
        let key = hex::decode(&self.signature_key)
            .map_err(|_| Error::Internal("authorize.net signature key is not hex".into()))?;
        let expected = format!("sha512={}", hmac_sha512_hex(&key, &req.body));
        if !same(&header.to_lowercase(), &expected) {
            return Err(Error::Unauthorised("bad_signature"));
        }
        let event: Value = serde_json::from_slice(&req.body).map_err(|e| Error::BadRequest(e.to_string()))?;
        let payload = &event["payload"];
        // A capture held for review is also reported as created, with response code 4.
        let held = payload["responseCode"].as_i64().is_some_and(|c| c != 1);
        let status = match event["eventType"].as_str() {
            Some("net.authorize.payment.authcapture.created")
            | Some("net.authorize.payment.capture.created")
            | Some("net.authorize.payment.fraud.approved")
                if !held =>
            {
                Status::Paid
            }
            Some("net.authorize.payment.fraud.declined") => Status::Failed,
            _ => Status::Pending,
        };
        Ok(Outcome {
            event_id: event["notificationId"].as_str().unwrap_or_default().to_owned(),
            reference: payload["invoiceNumber"].as_str().unwrap_or_default().to_owned(),
            status,
            amount_cents: payload["authAmount"].as_f64().map(|a| (a * 100.0).round() as i64),
            gateway_ref: payload["id"].as_str().map(str::to_owned),
            payment_id: payload["id"].as_str().map(str::to_owned),
            ..Outcome::default()
        })
    }
}
