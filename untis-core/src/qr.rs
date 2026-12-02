//! Login with an app secret, as encoded in the QR code from the WebUntis profile page:
//! `untis://setschool?url=xyz.webuntis.com&school=abc&user=name&key=BASE32SECRET&schoolNumber=…`
//!
//! The key is a TOTP secret (SHA-1, 30 s, 6 digits). The OTP is sent to the internal
//! mobile API `getUserData2017`, which sets a session cookie.

use ring::hmac;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Error, Result, Session, Untis};

/// The fields of an `untis://setschool` link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrLogin {
    pub server: String,
    pub school: String,
    pub user: String,
    pub secret: String,
}

impl QrLogin {
    pub fn parse(uri: &str) -> Result<Self> {
        let url = url::Url::parse(uri.trim())?;
        let get = |k: &str| {
            url.query_pairs()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.into_owned())
                .filter(|v| !v.is_empty())
                .ok_or_else(|| Error::Unexpected(format!("QR code has no `{k}`")))
        };
        Ok(Self {
            server: get("url")?,
            school: get("school")?,
            user: get("user")?,
            secret: get("key")?,
        })
    }
}

/// RFC 6238 TOTP with SHA-1 / 30 s / 6 digits.
pub fn totp(secret_b32: &str, unix_secs: u64) -> Result<u32> {
    let cleaned: String = secret_b32
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '=')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let key = data_encoding::BASE32_NOPAD
        .decode(cleaned.as_bytes())
        .map_err(|e| Error::Unexpected(format!("invalid secret: {e}")))?;
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &key);
    let tag = hmac::sign(&key, &(unix_secs / 30).to_be_bytes());
    let h = tag.as_ref();
    let off = (h[h.len() - 1] & 0x0f) as usize;
    let bin = u32::from_be_bytes([h[off] & 0x7f, h[off + 1], h[off + 2], h[off + 3]]);
    Ok(bin % 1_000_000)
}

impl Untis {
    /// Log in with a username + app secret (from the QR code).
    pub async fn login_secret(&mut self, user: &str, secret: &str) -> Result<&Session> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let otp = totp(secret, now.as_secs())?;
        let url = self.url_for("/WebUntis/jsonrpc_intern.do")?;
        let res: Value = self
            .http()
            .post(url)
            .query(&[
                ("m", "getUserData2017"),
                ("school", self.school()),
                ("v", "i2.2"),
            ])
            .json(&json!({
                "id": "UntisX",
                "jsonrpc": "2.0",
                "method": "getUserData2017",
                "params": [{ "auth": {
                    "clientTime": now.as_millis() as u64,
                    "user": user,
                    "otp": otp,
                }}],
            }))
            .send()
            .await?
            .json()
            .await?;
        if let Some(err) = res.get("error") {
            return Err(crate::rpc_error(err));
        }
        // The session cookie is now in the jar; find out who we are.
        let cfg: Value = self.get_unchecked("/WebUntis/api/app/config", &()).await?;
        let user_cfg = cfg
            .pointer("/data/loginServiceConfig/user")
            .ok_or_else(|| Error::Unexpected("app config has no user".into()))?;
        let person_id = user_cfg
            .get("personId")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let person_type = user_cfg
            .get("persons")
            .and_then(Value::as_array)
            .and_then(|ps| {
                ps.iter()
                    .find(|p| p.get("id").and_then(Value::as_i64) == Some(person_id))
            })
            .and_then(|p| p.get("type").and_then(Value::as_i64))
            .unwrap_or(0);
        let klasse_id = self
            .get_unchecked::<Value, _>("/WebUntis/api/daytimetable/config", &())
            .await
            .ok()
            .and_then(|v| v.pointer("/data/klasseId").and_then(Value::as_i64))
            .unwrap_or(0);
        let session_id = self.cookie("JSESSIONID").unwrap_or_default();
        self.remember_secret(user, secret);
        self.set_session(Session {
            session_id,
            person_type,
            person_id,
            klasse_id,
        });
        Ok(self.session().unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6238_vector() {
        // RFC 6238 test secret "12345678901234567890", T = 59 → 94287082 (8 digits).
        let secret = data_encoding::BASE32_NOPAD.encode(b"12345678901234567890");
        assert_eq!(totp(&secret, 59).unwrap(), 287082);
        assert_eq!(totp(&secret, 1111111109).unwrap(), 81804);
    }

    #[test]
    fn parses_qr() {
        let q = QrLogin::parse(
            "untis://setschool?url=demo.webuntis.com&school=demo&user=max&key=ABCDEF&schoolNumber=1",
        )
        .unwrap();
        assert_eq!(q.server, "demo.webuntis.com");
        assert_eq!(q.user, "max");
        assert_eq!(q.secret, "ABCDEF");
    }
}
