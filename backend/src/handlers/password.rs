//! 密碼強度規則（與會員註冊表單一致：大寫、小寫、數字、符號）

/// 密碼需同時包含大寫、小寫、數字與符號。
pub fn is_strong_password(password: &str) -> bool {
    let mut has_upper = false;
    let mut has_lower = false;
    let mut has_digit = false;
    let mut has_symbol = false;

    for ch in password.chars() {
        if ch.is_ascii_uppercase() {
            has_upper = true;
        } else if ch.is_ascii_lowercase() {
            has_lower = true;
        } else if ch.is_ascii_digit() {
            has_digit = true;
        } else if ch.is_ascii_punctuation() {
            has_symbol = true;
        }
    }

    has_upper && has_lower && has_digit && has_symbol
}

pub const PASSWORD_RULE_MESSAGE: &str =
    "password must contain uppercase, lowercase, digit and symbol";
