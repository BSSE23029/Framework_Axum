//! Stripe over the HTTP API (form-encoded). Webhooks: `Stripe-Signature` is HMAC-SHA256 over
//! `t.body` with the endpoint secret; timestamps older than 5 minutes are refused.
use super::{Billing, Checkout, Gateway, Outcome, Payment, Status};
use crate::util::{hmac_sha256_hex, need, same};
use async_trait::async_trait;
use chrono::Utc;
use fw_core::{Error, Incoming, Result};
use reqwest::Method;
use serde_json::Value;
use std::collections::BTreeMap;

const VERSION: &str = "2025-03-31.basil";

pub struct Stripe {
    key: String,
    secret: String,
    base: String,
}

fn bad(e: impl std::fmt::Display) -> Error {
    Error::BadRequest(e.to_string())
}

/// The `id` of a Stripe object.
pub fn id_of(object: &Value) -> Result<String> {
    let id = object["id"].as_str().map(str::to_owned);
    id.ok_or_else(|| Error::Upstream("stripe gave no id".into()))
}

impl Stripe {
    pub fn from_env() -> Result<Self> {
        let what = "Stripe is not configured";
        Ok(Self {
            key: need("STRIPE_SECRET_KEY", what)?,
            secret: need("STRIPE_WEBHOOK_SECRET", what)?,
            base: fw_core::config::var("STRIPE_API_BASE").unwrap_or_else(|| "https://api.stripe.com".into()),
        })
    }

    /// One API call. A refusal (4xx) is `BadRequest`; anything else that is not a success is
    /// `Upstream`, meaning the outcome is unknown. A repeated `idempotency` key acts once.
    pub async fn call(
        &self,
        http: &reqwest::Client,
        method: Method,
        path: &str,
        form: &[(&str, &str)],
        idempotency: Option<&str>,
    ) -> Result<Value> {
        let mut req = http
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(&self.key)
            .header("Stripe-Version", VERSION);
        if let Some(key) = idempotency {
            req = req.header("Idempotency-Key", key);
        }
        if !form.is_empty() {
            req = req
                .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(serde_urlencoded::to_string(form).map_err(bad)?);
        }
        let res = req.send().await?;
        let status = res.status();
        if status.is_success() {
            return Ok(res.json().await?);
        }
        let message = format!("stripe returned {status}");
        Err(
            match status.is_client_error() && status.as_u16() != 409 && status.as_u16() != 429 {
                true => Error::BadRequest(message),
                false => Error::Upstream(message),
            },
        )
    }
}

fn billing(kind: &str, obj: &Value) -> Option<Billing> {
    let text = |v: &Value| v.as_str().map(str::to_owned);
    match kind {
        // An unpaid first invoice ends this way, without a `deleted` event.
        "customer.subscription.updated" if obj["status"] == "incomplete_expired" => Some(Billing::Ended {
            subscription: text(&obj["id"])?,
        }),
        "customer.subscription.deleted" => Some(Billing::Ended {
            subscription: text(&obj["id"])?,
        }),
        "invoice.paid" | "invoice.payment_failed" => {
            let lines = obj["lines"]["data"].as_array()?;
            let proration = |l: &&Value| l["parent"]["subscription_item_details"]["proration"] == true;
            let line = lines.iter().find(|l| !proration(l)).or(lines.first())?;
            Some(Billing::Invoice {
                price: text(&line["pricing"]["price_details"]["price"]).or_else(|| text(&line["price"]["id"])),
                subscription: text(&obj["parent"]["subscription_details"]["subscription"])
                    .or_else(|| text(&obj["subscription"]))?,
                invoice: text(&obj["id"])?,
                period_end: line["period"]["end"].as_i64().or_else(|| obj["period_end"].as_i64())?,
                first_or_cycle: matches!(
                    obj["billing_reason"].as_str(),
                    Some("subscription_create" | "subscription_cycle")
                ),
                paid: kind == "invoice.paid",
            })
        }
        _ => None,
    }
}

#[async_trait]
impl Gateway for Stripe {
    fn name(&self) -> &'static str {
        "stripe"
    }

    async fn checkout(&self, http: &reqwest::Client, p: &Payment) -> Result<Checkout> {
        let currency = p.currency.to_lowercase();
        let amount = p.amount_cents.to_string();
        let form = [
            ("mode", "payment"),
            ("success_url", p.return_url.as_str()),
            ("cancel_url", p.return_url.as_str()),
            ("client_reference_id", p.reference.as_str()),
            ("customer_email", p.email.as_str()),
            ("line_items[0][quantity]", "1"),
            ("line_items[0][price_data][currency]", currency.as_str()),
            ("line_items[0][price_data][unit_amount]", amount.as_str()),
            ("line_items[0][price_data][product_data][name]", p.description.as_str()),
        ];
        let body = self
            .call(http, Method::POST, "/v1/checkout/sessions", &form, Some(&p.reference))
            .await?;
        let url = body["url"]
            .as_str()
            .ok_or_else(|| Error::Upstream("stripe gave no checkout url".into()))?;
        Ok(Checkout {
            url: url.to_owned(),
            method: "GET",
            fields: BTreeMap::new(),
            gateway_ref: body["id"].as_str().map(str::to_owned),
        })
    }

    fn verify(&self, req: &Incoming) -> Result<Outcome> {
        let header = req
            .header("stripe-signature")
            .ok_or(Error::Unauthorised("bad_signature"))?;
        let (mut ts, mut sigs) = (None, Vec::new());
        for part in header.split(',') {
            match part.split_once('=') {
                Some(("t", v)) => ts = Some(v),
                Some(("v1", v)) => sigs.push(v),
                _ => {}
            }
        }
        let ts = ts.ok_or(Error::Unauthorised("bad_signature"))?;
        let age = Utc::now().timestamp() - ts.parse::<i64>().map_err(|_| Error::Unauthorised("bad_signature"))?;
        if age.abs() > 300 {
            return Err(Error::Unauthorised("stale_signature"));
        }
        let mut signed = format!("{ts}.").into_bytes();
        signed.extend_from_slice(&req.body);
        let expected = hmac_sha256_hex(self.secret.as_bytes(), &signed);
        if !sigs.iter().any(|s| same(s, &expected)) {
            return Err(Error::Unauthorised("bad_signature"));
        }
        let event: Value = serde_json::from_slice(&req.body).map_err(bad)?;
        let obj = &event["data"]["object"];
        let kind = event["type"].as_str().unwrap_or_default();
        let status = match kind {
            "checkout.session.completed" if obj["payment_status"] == "paid" => Status::Paid,
            "checkout.session.async_payment_succeeded" => Status::Paid,
            "checkout.session.async_payment_failed" | "checkout.session.expired" => Status::Failed,
            _ => Status::Pending,
        };
        let session = kind.starts_with("checkout.session.");
        Ok(Outcome {
            event_id: event["id"].as_str().unwrap_or_default().to_owned(),
            reference: obj["client_reference_id"].as_str().unwrap_or_default().to_owned(),
            status,
            amount_cents: obj["amount_total"].as_i64().or_else(|| obj["amount_paid"].as_i64()),
            gateway_ref: obj["id"].as_str().filter(|_| session).map(str::to_owned),
            currency: obj["currency"].as_str().map(str::to_uppercase),
            payment_id: obj["payment_intent"].as_str().map(str::to_owned),
            payment_type: None,
            billing: billing(kind, obj),
        })
    }
}
