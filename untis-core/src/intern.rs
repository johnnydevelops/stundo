//! The Untis Mobile JSON-RPC interface (`/WebUntis/jsonrpc_intern.do`).
//!
//! Every call authenticates itself with a one-time code from the app shared secret
//! (TOTP, see [`crate::qr::totp`]) in an `auth` object, instead of a session cookie.
//! The class register writes teachers need (attendance, Lehrstoff, homework,
//! Klassenbuch entries) exist only here. See docs/TEACHER-API.md.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{Credentials, Error, Result, Untis, qr::totp};

/// The server rejects a `clientTime` too far from its clock with this code and reports
/// its own time in `error.data.serverTime`.
const RPC_CLOCK_SKEW: i64 = -8524;
/// `getAppSharedSecret`: the account has two-factor authentication; retry with the code.
pub const RPC_TWO_FACTOR_REQUIRED: i64 = -8519;
/// Client version sent like Untis Mobile does (`v` query parameter).
const CLIENT_VERSION: &str = "i2.2";

impl Untis {
    /// The app shared secret (TOTP key) for a username + password, as Untis Mobile gets
    /// it after a password login. `token` is the two-factor code when the account needs
    /// one (the first attempt without it fails with [`RPC_TWO_FACTOR_REQUIRED`]).
    pub async fn app_shared_secret(
        &self,
        user: &str,
        password: &str,
        token: Option<&str>,
    ) -> Result<String> {
        let res = self
            .post_intern(
                "getAppSharedSecret",
                json!({ "userName": user, "password": password, "token": token }),
            )
            .await?
            .map_err(RpcFault::into_error)?;
        res.as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .ok_or_else(|| Error::Unexpected("getAppSharedSecret returned no secret".into()))
    }

    /// Calls a mobile JSON-RPC method with the `auth` object added to `params` (an
    /// object). Needs the app secret: QR logins have it; password logins fetch it once
    /// with [`Untis::app_shared_secret`]. Corrects for a skewed device clock once.
    pub async fn intern<T: DeserializeOwned>(&mut self, method: &str, params: Value) -> Result<T> {
        let (user, secret) = self.intern_secret().await?;
        let mut retried = false;
        loop {
            let mut p = params.clone();
            let obj = p
                .as_object_mut()
                .ok_or_else(|| Error::Unexpected("intern params must be an object".into()))?;
            obj.insert("auth".into(), self.intern_auth(&user, &secret)?);
            match self.post_intern(method, p).await? {
                Ok(v) => return Ok(serde_json::from_value(v)?),
                Err(f) if f.code == RPC_CLOCK_SKEW && !retried => {
                    let Some(server) = f.data.pointer("/serverTime").and_then(Value::as_i64) else {
                        return Err(f.into_error());
                    };
                    self.clock_offset_ms = server - now_ms();
                    log::info!(
                        "server clock differs by {} ms; retrying",
                        self.clock_offset_ms
                    );
                    retried = true;
                }
                Err(f) => return Err(f.into_error()),
            }
        }
    }

    /// `{"user", "otp", "clientTime"}` for the current (server-corrected) time.
    pub(crate) fn intern_auth(&self, user: &str, secret: &str) -> Result<Value> {
        let ms = now_ms() + self.clock_offset_ms;
        let otp = totp(secret, (ms / 1000).max(0) as u64)?;
        Ok(json!({ "user": user, "otp": otp, "clientTime": ms }))
    }

    /// The username and app secret for signed calls. A password login exchanges its
    /// password for the secret once and keeps it.
    async fn intern_secret(&mut self) -> Result<(String, String)> {
        match self.credentials.clone() {
            Some(Credentials::Secret { user, secret }) => Ok((user, secret)),
            Some(Credentials::Password { user, password }) => {
                if let Some(secret) = &self.app_secret {
                    return Ok((user, secret.clone()));
                }
                let secret = self.app_shared_secret(&user, &password, None).await?;
                self.app_secret = Some(secret.clone());
                Ok((user, secret))
            }
            None => Err(Error::SessionExpired),
        }
    }

    /// One POST to `jsonrpc_intern.do`: `Ok(Ok(result))`, or `Ok(Err(fault))` for a
    /// JSON-RPC error (with its `data`, e.g. `serverTime`).
    async fn post_intern(
        &self,
        method: &str,
        params: Value,
    ) -> Result<std::result::Result<Value, RpcFault>> {
        let url = self.url_for("/WebUntis/jsonrpc_intern.do")?;
        let res: Value = self
            .http()
            .post(url)
            .query(&[
                ("m", method),
                ("school", self.school()),
                ("v", CLIENT_VERSION),
            ])
            .json(&json!({
                "id": "Stundo",
                "jsonrpc": "2.0",
                "method": method,
                "params": [params],
            }))
            .send()
            .await?
            .json()
            .await?;
        Ok(match res.get("error") {
            Some(err) => Err(RpcFault {
                code: err.get("code").and_then(Value::as_i64).unwrap_or(0),
                error: err.clone(),
                data: err.get("data").cloned().unwrap_or(Value::Null),
            }),
            None => Ok(res.get("result").cloned().unwrap_or(Value::Null)),
        })
    }
}

/// A JSON-RPC error from `jsonrpc_intern.do`.
struct RpcFault {
    code: i64,
    error: Value,
    data: Value,
}

impl RpcFault {
    fn into_error(self) -> Error {
        crate::rpc_error(&self.error)
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
