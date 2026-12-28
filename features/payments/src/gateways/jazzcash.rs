//! JazzCash hosted checkout (Page Redirection, pp_Version 1.1), status inquiry and refunds, following
//! Node. Hash: the non-empty `pp` values sorted by name, joined as `salt&v1&v2...`, HMAC-SHA256
//! keyed by the integrity salt, uppercase hex.
use super::{Checkout, Gateway, Outcome, Payment, Status};
use crate::util::{form_fields, hmac_sha256_hex, need, same};
use async_trait::async_trait;
use chrono::{Duration, FixedOffset, Utc};
use fw_core::{config, Error, Incoming, Result};
use serde_json::Value;
use std::collections::BTreeMap;

/// 124 = voucher issued and waiting for cash; 199/999/9999 = JazzCash does not know yet.
const NO_RESULT: [&str; 7] = ["", "124", "157", "210", "199", "999", "9999"];

type Fields = BTreeMap<String, String>;

pub struct JazzCash {
    merchant: String,
    password: String,
    salt: String,
    url: String,
    api: String,
}

/// What the refund call said. `Unknown` may or may not have moved money.
pub enum Refund {
    Done,
    Refused,
    Unknown,
}

impl JazzCash {
    pub fn from_env() -> Result<Self> {
        let what = "JazzCash is not configured";
        Ok(Self {
            merchant: need("JAZZCASH_MERCHANT_ID", what)?,
            password: need("JAZZCASH_PASSWORD", what)?,
            salt: need("JAZZCASH_INTEGRITY_SALT", what)?,
            url: need("JAZZCASH_CHECKOUT_URL", what)?,
            api: config::var("JAZZCASH_API_URL")
                .unwrap_or_else(|| "https://sandbox.jazzcash.com.pk/ApplicationAPI/API".into()),
        })
    }

    fn signed(&self, pairs: &[(&str, &str)]) -> Fields {
        let mut fields: Fields = pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        fields.insert("pp_SecureHash".into(), secure_hash(&self.salt, &fields));
        fields
    }

    fn signature_matches(&self, fields: &Fields) -> bool {
        let received = fields.get("pp_SecureHash").map(|h| h.to_uppercase());
        received.is_some_and(|h| same(&h, &secure_hash(&self.salt, fields)))
    }

    async fn call(&self, http: &reqwest::Client, path: &str, pairs: &[(&str, &str)]) -> Result<Fields> {
        let url = format!("{}{path}", self.api.trim_end_matches('/'));
        let res = http.post(url).json(&self.signed(pairs)).send().await?;
        // JazzCash answers some refusals with HTTP 500 and a normal body.
        let body: BTreeMap<String, Value> = res.json().await?;
        let reply: Fields = body
            .into_iter()
            .filter_map(|(k, v)| match v {
                Value::String(s) => Some((k, s)),
                Value::Number(n) => Some((k, n.to_string())),
                _ => None,
            })
            .collect();
        if reply.contains_key("pp_SecureHash") && !self.signature_matches(&reply) {
            return Err(Error::Upstream("jazzcash reply signature is invalid".into()));
        }
        Ok(reply)
    }

    /// The result of a payment we have not heard about. `Pending` while JazzCash has none.
    pub async fn inquire(&self, http: &reqwest::Client, reference: &str) -> Result<Outcome> {
        let pairs = [
            ("pp_TxnRefNo", reference),
            ("pp_MerchantID", &self.merchant),
            ("pp_Password", &self.password),
            ("pp_Version", "1.1"),
        ];
        let reply = self.call(http, "/PaymentInquiry/Inquire", &pairs).await?;
        let get = |k: &str| reply.get(k).map(|v| v.trim().to_owned()).unwrap_or_default();
        // pp_ResponseCode is the inquiry's own result; the payment's is pp_PaymentResponseCode.
        if get("pp_ResponseCode") != "000" {
            return Err(Error::Upstream(format!(
                "jazzcash inquiry failed: {}",
                get("pp_ResponseCode")
            )));
        }
        Ok(Outcome {
            reference: reference.to_owned(),
            status: status_of(&get("pp_PaymentResponseCode")),
            amount_cents: reply.get("pp_Amount").and_then(|a| a.parse().ok()),
            currency: reply.get("pp_TxnCurrency").cloned(),
            payment_id: reply
                .get("pp_RetrievalReferenceNo")
                .or(reply.get("pp_RetreivalReferenceNo"))
                .cloned(),
            payment_type: reply.get("pp_TxnType").cloned(),
            ..Outcome::default()
        })
    }

    /// Mobile account and card only; vouchers are refunded in the merchant portal.
    pub async fn refund(
        &self,
        http: &reqwest::Client,
        reference: &str,
        payment_type: &str,
        amount_paisa: i64,
    ) -> Result<Refund> {
        let amount = amount_paisa.to_string();
        let mut pairs = vec![
            ("pp_TxnRefNo", reference),
            ("pp_Amount", amount.as_str()),
            ("pp_TxnCurrency", "PKR"),
            ("pp_MerchantID", self.merchant.as_str()),
            ("pp_Password", self.password.as_str()),
        ];
        let mpin;
        let path = match payment_type {
            "MWALLET" => {
                mpin = need("JAZZCASH_MERCHANT_MPIN", "JazzCash wallet refunds are not configured")?;
                pairs.push(("pp_MerchantMPIN", mpin.as_str()));
                "/Purchase/DoMWalletRefundTransaction"
            }
            "MIGS" => "/authorize/Refund",
            _ => {
                return Err(Error::BadRequest(
                    "this payment is refunded in the JazzCash merchant portal".into(),
                ))
            }
        };
        Ok(match self.call(http, path, &pairs).await {
            Ok(reply) => match reply.get("pp_ResponseCode").or(reply.get("responseCode")) {
                Some(code) if code == "000" => Refund::Done,
                Some(code) if !NO_RESULT.contains(&code.as_str()) => Refund::Refused,
                _ => Refund::Unknown,
            },
            Err(_) => Refund::Unknown,
        })
    }
}

fn secure_hash(salt: &str, fields: &Fields) -> String {
    let mut parts = vec![salt];
    let signed = fields
        .iter()
        .filter(|(k, v)| k.starts_with("pp") && *k != "pp_SecureHash" && !v.is_empty());
    parts.extend(signed.map(|(_, v)| v.as_str()));
    hmac_sha256_hex(salt.as_bytes(), parts.join("&").as_bytes()).to_uppercase()
}

fn status_of(code: &str) -> Status {
    match code {
        "000" | "121" => Status::Paid,
        c if NO_RESULT.contains(&c) => Status::Pending,
        _ => Status::Failed,
    }
}

/// JazzCash rejects these characters; 200 at most.
fn clean(text: &str) -> String {
    let banned = |c: char| "<>\\*=%/:'\"{}|".contains(c);
    text.chars()
        .map(|c| if banned(c) { ' ' } else { c })
        .take(200)
        .collect()
}

#[async_trait]
impl Gateway for JazzCash {
    fn name(&self) -> &'static str {
        "jazzcash"
    }

    async fn checkout(&self, _http: &reqwest::Client, p: &Payment) -> Result<Checkout> {
        if p.currency != "PKR" {
            return Err(Error::BadRequest("JazzCash takes PKR only".into()));
        }
        if !["", "MWALLET", "MIGS", "OTC"].contains(&p.txn_type.as_str()) {
            return Err(Error::BadRequest("txn_type must be MWALLET, MIGS or OTC".into()));
        }
        let karachi = FixedOffset::east_opt(5 * 3600).expect("valid offset");
        let now = Utc::now().with_timezone(&karachi);
        let life = if p.txn_type == "OTC" {
            Duration::hours(72)
        } else {
            Duration::minutes(60)
        };
        let stamp = |t: chrono::DateTime<FixedOffset>| t.format("%Y%m%d%H%M%S").to_string();
        let (sent, expiry) = (stamp(now), stamp(now + life));
        let amount = p.amount_cents.to_string();
        let description = clean(&p.description);
        let fields = self.signed(&[
            ("pp_Version", "1.1"),
            ("pp_TxnType", &p.txn_type),
            ("pp_Language", "EN"),
            ("pp_MerchantID", &self.merchant),
            ("pp_SubMerchantID", ""),
            ("pp_Password", &self.password),
            ("pp_BankID", ""),
            ("pp_ProductID", ""),
            ("pp_TxnRefNo", &p.reference),
            ("pp_Amount", &amount),
            ("pp_TxnCurrency", &p.currency),
            ("pp_TxnDateTime", &sent),
            ("pp_TxnExpiryDateTime", &expiry),
            ("pp_BillReference", &p.reference),
            ("pp_Description", &description),
            ("pp_ReturnURL", &p.return_url),
        ]);
        Ok(Checkout {
            url: self.url.clone(),
            method: "POST",
            fields,
            gateway_ref: None,
        })
    }

    fn verify(&self, req: &Incoming) -> Result<Outcome> {
        let fields = form_fields(req)?;
        let foreign = fields.get("pp_MerchantID").is_some_and(|m| *m != self.merchant);
        if foreign || !self.signature_matches(&fields) {
            return Err(Error::Unauthorised("bad_signature"));
        }
        let get = |k: &str| fields.get(k).cloned().unwrap_or_default();
        let (code, reference) = (get("pp_ResponseCode"), get("pp_TxnRefNo"));
        Ok(Outcome {
            event_id: format!("{reference}:{code}"),
            status: status_of(code.trim()),
            reference,
            amount_cents: fields.get("pp_Amount").and_then(|a| a.parse().ok()),
            gateway_ref: fields.get("pp_RetreivalReferenceNo").cloned(),
            currency: fields.get("pp_TxnCurrency").cloned(),
            payment_id: fields.get("pp_RetreivalReferenceNo").cloned(),
            payment_type: fields.get("pp_TxnType").cloned(),
            ..Outcome::default()
        })
    }
}
