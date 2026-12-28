//! Checks shared by inputs: `#[validate(custom(function = fw_core::validators::phone))]`.
use validator::ValidationError;

fn check(ok: bool, message: &'static str) -> Result<(), ValidationError> {
    match ok {
        true => Ok(()),
        false => Err(ValidationError::new(message)),
    }
}

pub fn not_blank(value: &str) -> Result<(), ValidationError> {
    check(!value.trim().is_empty(), "must not be blank")
}

/// Digits with an optional leading `+`, 7 to 15 of them (E.164).
pub fn phone(value: &str) -> Result<(), ValidationError> {
    let digits = value.strip_prefix('+').unwrap_or(value);
    check(
        (7..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()),
        "not a phone number",
    )
}

/// A three-letter uppercase currency code.
pub fn currency(value: &str) -> Result<(), ValidationError> {
    check(
        value.len() == 3 && value.bytes().all(|b| b.is_ascii_uppercase()),
        "not a currency code",
    )
}

/// Lowercase letters, digits, `-` and `_`.
pub fn slug(value: &str) -> Result<(), ValidationError> {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_';
    check(!value.is_empty() && value.bytes().all(allowed), "not a slug")
}
