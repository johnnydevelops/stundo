//! Single sign-on (Microsoft 365) detection.
//!
//! The school's WebUntis start page (`/WebUntis/?school=<login name>`) embeds its login
//! configuration as JSON inside the HTML, e.g.
//! `"ssoOffice365":true,"ssoOffice365LoginUrl":"oauth2/authorization/office365",
//! "hideWuLogin":false`. The login itself runs in a platform web view (see the app's
//! `Platform::sso_login`); afterwards the app credentials (`untis://setschool?…`) are
//! read from `/WebUntis/api/profile/access` inside that session and used for the normal
//! secret (QR) login.

use std::sync::Arc;

use reqwest::cookie::Jar;

use crate::{Result, build_http};

/// How a school lets its users sign in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SsoInfo {
    /// "Sign in with Microsoft 365" is offered.
    pub office365: bool,
    /// Path below `/WebUntis/` that starts the Microsoft login.
    pub office365_login_url: String,
    /// The school hides the username/password form.
    pub hide_password_login: bool,
}

impl SsoInfo {
    /// Reads the fields from the start page's HTML. Missing fields count as off.
    pub fn parse(html: &str) -> Self {
        let office365 = json_bool(html, "ssoOffice365").unwrap_or(false);
        let mut url = json_string(html, "ssoOffice365LoginUrl").unwrap_or_default();
        // Only a relative path on the school's own server is accepted.
        if url.is_empty() || url.contains("://") || url.starts_with("//") {
            url = "oauth2/authorization/office365".into();
        }
        Self {
            office365,
            office365_login_url: url.trim_start_matches('/').to_string(),
            hide_password_login: json_bool(html, "hideWuLogin").unwrap_or(false),
        }
    }

    /// The page that sets the school cookie; load it before [`Self::login_url`].
    pub fn school_url(server: &str, school: &str) -> String {
        let mut url = reqwest::Url::parse(&format!("https://{server}/WebUntis/"))
            .unwrap_or_else(|_| reqwest::Url::parse("https://invalid/WebUntis/").unwrap());
        url.query_pairs_mut().append_pair("school", school);
        url.to_string()
    }

    /// Where the Microsoft login starts.
    pub fn login_url(&self, server: &str) -> String {
        format!("https://{server}/WebUntis/{}", self.office365_login_url)
    }
}

/// The value after `"key":` (whitespace allowed), as raw text up to the next `,` or `}`.
fn json_raw<'a>(html: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let mut rest = html;
    while let Some(i) = rest.find(&needle) {
        let after = rest[i + needle.len()..].trim_start();
        if let Some(v) = after.strip_prefix(':') {
            return Some(v.trim_start());
        }
        rest = &rest[i + needle.len()..];
    }
    None
}

fn json_bool(html: &str, key: &str) -> Option<bool> {
    let v = json_raw(html, key)?;
    if v.starts_with("true") {
        Some(true)
    } else if v.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn json_string(html: &str, key: &str) -> Option<String> {
    let v = json_raw(html, key)?.strip_prefix('"')?;
    // Let serde handle escapes (`\/` and the like).
    let end = v
        .char_indices()
        .scan(false, |escaped, (i, c)| {
            let stop = !*escaped && c == '"';
            *escaped = !*escaped && c == '\\';
            Some((i, stop))
        })
        .find(|(_, stop)| *stop)?
        .0;
    serde_json::from_str(&format!("\"{}\"", &v[..end])).ok()
}

/// Fetches the school's start page and reads its sign-in options.
pub async fn sso_info(server: &str, school: &str) -> Result<SsoInfo> {
    let http = build_http(Arc::new(Jar::default()), true)?;
    let html = http
        .get(SsoInfo::school_url(server, school))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    Ok(SsoInfo::parse(&html))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_embedded_config() {
        let html = r#"<script>window.__x = {"a":1,"ssoOidc":false,"ssoOffice365":true,
            "ssoOffice365LoginUrl":"oauth2\/authorization\/office365", "hideWuLogin" : true};</script>"#;
        let info = SsoInfo::parse(html);
        assert!(info.office365);
        assert!(info.hide_password_login);
        assert_eq!(info.office365_login_url, "oauth2/authorization/office365");
        assert_eq!(
            info.login_url("x.webuntis.com"),
            "https://x.webuntis.com/WebUntis/oauth2/authorization/office365"
        );
    }

    #[test]
    fn missing_or_off() {
        assert_eq!(SsoInfo::parse("<html></html>").office365, false);
        let info = SsoInfo::parse(r#"{"ssoOffice365":false,"hideWuLogin":false}"#);
        assert!(!info.office365 && !info.hide_password_login);
    }

    #[test]
    fn rejects_foreign_login_url() {
        let info =
            SsoInfo::parse(r#"{"ssoOffice365":true,"ssoOffice365LoginUrl":"https://evil/x"}"#);
        assert_eq!(info.office365_login_url, "oauth2/authorization/office365");
    }

    #[test]
    fn school_url_is_encoded() {
        assert_eq!(
            SsoInfo::school_url("x.webuntis.com", "Gym Süd+1"),
            "https://x.webuntis.com/WebUntis/?school=Gym+S%C3%BCd%2B1"
        );
    }
}
