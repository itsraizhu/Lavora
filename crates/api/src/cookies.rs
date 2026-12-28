use http::header::COOKIE;
use http::{HeaderMap, HeaderValue};

pub const SESSION_COOKIE_NAME: &str = "lavora_session";

#[must_use]
pub fn build_session_cookie_header(
    raw_token: &str,
    max_age_secs: i64,
    secure: bool,
) -> Option<HeaderValue> {
    let secure_attr = if secure { "; Secure" } else { "" };
    let value = format!(
        "{SESSION_COOKIE_NAME}={raw_token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{secure_attr}",
        max_age_secs.max(0)
    );
    HeaderValue::from_str(&value).ok()
}

#[must_use]
pub fn build_clear_session_cookie_header(secure: bool) -> Option<HeaderValue> {
    let secure_attr = if secure { "; Secure" } else { "" };
    let value =
        format!("{SESSION_COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{secure_attr}");
    HeaderValue::from_str(&value).ok()
}

#[must_use]
pub fn extract_session_cookie(headers: &HeaderMap) -> Option<String> {
    for header_value in headers.get_all(COOKIE) {
        let Ok(raw_cookie_header) = header_value.to_str() else {
            continue;
        };
        for pair in raw_cookie_header.split(';') {
            let Some((name, value)) = pair.trim().split_once('=') else {
                continue;
            };
            if name.trim() == SESSION_COOKIE_NAME {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_owned());
                }
            }
        }
    }
    None
}
