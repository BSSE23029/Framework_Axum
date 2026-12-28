//! KuickPay hosted checkout as the Node integration drives it: a token from `/KPToken`, then the
//! browser posts the signed form to `/Redirection`. The return and webhook share one check: MD5 of `OrderId=..&TransactionId=..&KuickpaySecuredKey=..&ResponseCode=..`.
use super::{Checkout, Gateway, Outcome, Payment, Status};
use crate::util::{decimal, form_fields, need, same};
use async_trait::async_trait;
use fw_core::{Error, Incoming, Result};
use std::collections::BTreeMap;

pub struct KuickPay {
    institution: String,
    secret: String,
    base: String,
}

impl KuickPay {
    pub fn from_env() -> Result<Self> {
        let what = "KuickPay is not configured";
        Ok(Self {
            institution: need("KUICKPAY_INSTITUTION_ID", what)?,
            secret: need("KUICKPAY_SECURED_KEY", what)?,
            base: need("KUICKPAY_BASE_URL", what)?,
        })
    }
}

fn md5_hex(input: &str) -> String {
    format!("{:x}", md5::compute(input.as_bytes()))
}

/// "12", "12.5" or "12.50" to 1250 or 1200; anything else is not an amount.
fn cents(amount: &str) -> Option<i64> {
    let (whole, part) = amount.split_once('.').unwrap_or((amount, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || part.len() > 2 || !digits(whole) || !digits(part) {
        return None;
    }
    let part: i64 = format!("{part:0<2}").parse().ok()?;
    whole.parse::<i64>().ok()?.checked_mul(100)?.checked_add(part)
}

#[async_trait]
impl Gateway for KuickPay {
    fn name(&self) -> &'static str {
        "kuickpay"
    }

    async fn checkout(&self, http: &reqwest::Client, p: &Payment) -> Result<Checkout> {
        let base = self.base.trim_end_matches('/');
        let res = http
            .post(format!("{base}/KPToken"))
            .json(&serde_json::json!({ "InstitutionID": self.institution, "KuickpaySecuredKey": self.secret }))
            .send()
            .await?;
        let body: serde_json::Value = res.error_for_status()?.json().await?;
        let token = body["auth_token"]
            .as_str()
            .ok_or_else(|| Error::Upstream("kuickpay gave no token".into()))?;
        let whole = decimal(p.amount_cents);
        let amount = whole.strip_suffix(".00").unwrap_or(&whole).to_owned();
        let signature = md5_hex(&format!("{}{}{}{}", self.institution, p.reference, amount, self.secret));
        let merchant = fw_core::config::var("MERCHANT_NAME").unwrap_or_else(|| "Ilmversity".into());
        let fields: BTreeMap<String, String> = [
            ("InstitutionID", self.institution.clone()),
            ("OrderID", p.reference.clone()),
            ("MerchantName", merchant),
            ("Amount", amount.clone()),
            ("TransactionDescription", format!("Payment for {}", p.description)),
            (
                "CustomerMobileNumber",
                p.phone.chars().filter(char::is_ascii_digit).collect(),
            ),
            ("CustomerEmail", p.email.clone()),
            ("SuccessUrl", p.return_url.clone()),
            ("FailureUrl", p.return_url.clone()),
            (
                "CheckoutUrl",
                p.return_url.replace("/payments/return/", "/payments/webhook/"),
            ),
            ("OrderDate", chrono::Utc::now().format("%Y-%m-%d").to_string()),
            ("Token", token.to_owned()),
            ("GrossAmount", amount),
            ("TaxAmount", "0".into()),
            ("Discount", "0".into()),
            ("Signature", signature),
            ("PaymentMethod", "all".into()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        Ok(Checkout {
            url: format!("{base}/Redirection"),
            method: "POST",
            fields,
            gateway_ref: None,
        })
    }

    fn verify(&self, req: &Incoming) -> Result<Outcome> {
        let f = form_fields(req)?;
        let get = |k: &str| f.get(k).cloned().unwrap_or_default();
        let (order, txn, code) = (get("OrderId"), get("TransactionId"), get("ResponseCode"));
        if order.is_empty() || txn.is_empty() || code.is_empty() {
            return Err(Error::Unauthorised("bad_signature"));
        }
        let expected = md5_hex(&format!(
            "OrderId={order}&TransactionId={txn}&KuickpaySecuredKey={}&ResponseCode={code}",
            self.secret
        ));
        if !same(&get("Signature").to_lowercase(), &expected) {
            return Err(Error::Unauthorised("bad_signature"));
        }
        Ok(Outcome {
            event_id: format!("{order}:{txn}:{code}"),
            status: if code == "00" { Status::Paid } else { Status::Failed },
            reference: order,
            // Not covered by the MD5 signature; still refused when it is not the price of the order.
            amount_cents: cents(&get("amountPaid")),
            gateway_ref: Some(txn.clone()),
            payment_id: Some(txn),
            ..Outcome::default()
        })
    }
}
