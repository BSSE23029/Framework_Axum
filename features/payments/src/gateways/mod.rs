//! One trait, one module per gateway. A gateway builds a hosted checkout from amounts the caller
//! read from the database, and checks the signature of anything coming back to us.
use async_trait::async_trait;
use fw_core::{Error, Incoming, Result};
use std::collections::BTreeMap;

pub mod authorize_net;
pub mod jazzcash;
pub mod kuickpay;
pub mod stripe;

pub const KNOWN: &[&str] = &["jazzcash", "stripe", "kuickpay", "authorize_net"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    Paid,
    Failed,
    #[default]
    Pending,
}

pub struct Payment {
    pub reference: String,
    pub amount_cents: i64,
    pub currency: String,
    pub description: String,
    pub email: String,
    pub phone: String,
    pub return_url: String,
    /// JazzCash only: `MWALLET`, `MIGS` or `OTC`; empty lets the customer choose.
    pub txn_type: String,
}

#[derive(serde::Serialize)]
pub struct Checkout {
    pub url: String,
    pub method: &'static str,
    pub fields: BTreeMap<String, String>,
    #[serde(skip)]
    pub gateway_ref: Option<String>,
}

/// What a gateway-billed subscription reported.
pub enum Billing {
    /// `first_or_cycle` invoices must carry the plan price; proration invoices do not.
    Invoice {
        subscription: String,
        invoice: String,
        period_end: i64,
        /// The Stripe price billed, so the plan follows Stripe even if we missed a change.
        price: Option<String>,
        first_or_cycle: bool,
        paid: bool,
    },
    Ended {
        subscription: String,
    },
}

/// A verified gateway event. `amount_cents` is checked against the stored transaction when present.
#[derive(Default)]
pub struct Outcome {
    pub event_id: String,
    pub reference: String,
    pub status: Status,
    pub amount_cents: Option<i64>,
    pub gateway_ref: Option<String>,
    pub currency: Option<String>,
    /// The id a refund is made against, and how the customer paid.
    pub payment_id: Option<String>,
    pub payment_type: Option<String>,
    pub billing: Option<Billing>,
}

#[async_trait]
pub trait Gateway: Send + Sync {
    fn name(&self) -> &'static str;
    async fn checkout(&self, http: &reqwest::Client, payment: &Payment) -> Result<Checkout>;
    fn verify(&self, req: &Incoming) -> Result<Outcome>;
}

pub fn by_name(name: &str) -> Result<Box<dyn Gateway>> {
    Ok(match name {
        "jazzcash" => Box::new(jazzcash::JazzCash::from_env()?),
        "stripe" => Box::new(stripe::Stripe::from_env()?),
        "kuickpay" => Box::new(kuickpay::KuickPay::from_env()?),
        "authorize_net" => Box::new(authorize_net::AuthorizeNet::from_env()?),
        _ => return Err(Error::NotFound),
    })
}
