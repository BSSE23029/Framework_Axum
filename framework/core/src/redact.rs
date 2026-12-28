//! What must never be logged or shown: secrets in payloads and secret columns.
use serde_json::Value;

/// Columns and fields whose values must never leave the server (hashes, tokens, keys, connection strings).
pub fn is_secret(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with("_hash")
        || ["password", "secret", "token", "private_key", "api_key", "database_url"]
            .iter()
            .any(|s| n.contains(s))
}

/// Replaces secrets, at any depth, with `***`. Request payloads also carry one-time codes and card data.
pub fn payload(value: &mut Value) {
    const ALSO: [&str; 8] = [
        "phone",
        "otp",
        "code",
        "pin",
        "cvv",
        "card",
        "card_number",
        "signedpayload",
    ];
    match value {
        Value::Object(map) => {
            for (key, inner) in map.iter_mut() {
                if is_secret(key) || ALSO.contains(&key.to_ascii_lowercase().as_str()) {
                    *inner = "***".into();
                } else {
                    payload(inner);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(payload),
        _ => {}
    }
}
