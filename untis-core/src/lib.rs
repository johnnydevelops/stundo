//! Unofficial WebUntis client.
//!
//! Talks to the same endpoints the WebUntis web client uses:
//! * the JSON-RPC API (`/WebUntis/jsonrpc.do`) for login and master data,
//! * cookie-session REST endpoints (`/WebUntis/api/...`),
//! * bearer-token REST endpoints (`/WebUntis/api/rest/view/...`), authorized by a
//!   JWT obtained from `/WebUntis/api/token/new`.

mod api;
mod backend;
pub mod compose;
pub mod de;
pub mod demo;
mod intern;
pub mod models;
pub mod qr;
pub mod sso;
pub mod teacher;
pub mod teacher_web;
mod wire;

use std::sync::Arc;

use base64::Engine;
use reqwest::{
    Client as HttpClient, StatusCode, Url,
    cookie::{CookieStore, Jar},
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

pub use backend::{Backend, Client};
pub use demo::Demo;
pub use intern::RPC_TWO_FACTOR_REQUIRED;
pub use models::*;
pub use qr::QrLogin;
pub use sso::{SsoInfo, sso_info};

const USER_AGENT: &str = "Stundo/0.1 (unofficial WebUntis client)";
const SCHOOL_SEARCH_URL: &str = "https://mobile.webuntis.com/ms/schoolquery2";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("invalid server address: {0}")]
    Url(#[from] url::ParseError),
    #[error("could not parse server response: {0}")]
    Json(#[from] serde_json::Error),
    #[error("WebUntis error {code}: {message}")]
    Rpc { code: i64, message: String },
    #[error("HTTP {status} from {path}: {body}")]
    Status {
        status: StatusCode,
        path: String,
        body: String,
    },
    #[error("not logged in")]
    NotLoggedIn,
    #[error("session expired")]
    SessionExpired,
    /// The school or role does not offer this feature (or it is not implemented yet).
    #[error("not available")]
    Unsupported,
    #[error("unexpected response: {0}")]
    Unexpected(String),
    /// No connection (the demo's simulated offline mode).
    #[error("no connection")]
    Offline,
}

impl Error {
    /// The server could not be reached (as opposed to refusing the request).
    pub fn is_network(&self) -> bool {
        matches!(self, Error::Http(_) | Error::Offline)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Builds a reqwest client with rustls + ring and the bundled Mozilla root store, so it
/// behaves identically on Linux, Android and iOS without platform TLS glue.
pub fn http_client(jar: Arc<Jar>) -> Result<HttpClient> {
    build_http(jar, false)
}

/// `follow_redirects` is only for downloads from external storage; API calls must see
/// redirects, because that is how an expired session shows up.
fn build_http(jar: Arc<Jar>, follow_redirects: bool) -> Result<HttpClient> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("ring supports default TLS versions")
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(HttpClient::builder()
        .tls_backend_preconfigured(tls)
        .cookie_provider(jar)
        .user_agent(USER_AGENT)
        .gzip(true)
        // Expired sessions answer with a redirect to the login page; surface it.
        .redirect(if follow_redirects {
            reqwest::redirect::Policy::limited(5)
        } else {
            reqwest::redirect::Policy::none()
        })
        .build()?)
}

/// Searches the public school directory (same as the official app's school picker).
pub async fn search_schools(query: &str) -> Result<Vec<SchoolInfo>> {
    let client = http_client(Arc::new(Jar::default()))?;
    let res: Value = client
        .post(SCHOOL_SEARCH_URL)
        .json(&json!({
            "id": "Stundo",
            "jsonrpc": "2.0",
            "method": "searchSchool",
            "params": [{ "search": query }],
        }))
        .send()
        .await?
        .json()
        .await?;
    if let Some(err) = res.get("error") {
        return Err(rpc_error(err));
    }
    let schools = res
        .pointer("/result/schools")
        .cloned()
        .ok_or_else(|| Error::Unexpected(res.to_string()))?;
    Ok(serde_json::from_value(schools)?)
}

pub(crate) fn rpc_error(err: &Value) -> Error {
    if err.get("code").and_then(Value::as_i64) == Some(RPC_NOT_AUTHENTICATED) {
        return Error::SessionExpired;
    }
    Error::Rpc {
        code: err.get("code").and_then(Value::as_i64).unwrap_or(0),
        message: err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("unknown error")
            .to_string(),
    }
}

/// How to log in again when the server drops the session.
#[derive(Clone)]
enum Credentials {
    Password { user: String, password: String },
    Secret { user: String, secret: String },
}

/// JSON-RPC error code for "not authenticated".
const RPC_NOT_AUTHENTICATED: i64 = -8520;

/// A logged-in WebUntis session. Sessions expire after ~30 minutes of inactivity;
/// requests transparently log in again with the stored credentials and retry once.
pub struct Untis {
    http: HttpClient,
    jar: Arc<Jar>,
    base: Url,
    school: String,
    session: Option<Session>,
    jwt: Option<String>,
    credentials: Option<Credentials>,
    /// Parent accounts: the children (filled by `app_data`) and the one being shown.
    pub(crate) children: Vec<StudentRef>,
    pub(crate) active_student: Option<i64>,
    /// Mobile JSON-RPC ([`intern`]): the server's clock minus ours, in ms.
    pub(crate) clock_offset_ms: i64,
    /// Mobile JSON-RPC: the app secret fetched for a password login.
    pub(crate) app_secret: Option<String>,
}

impl Untis {
    /// `server` is the host name, e.g. `nessa.webuntis.com`; `school` is the login name
    /// of the school (the `loginName` from [`search_schools`]).
    pub fn new(server: &str, school: &str) -> Result<Self> {
        let host = server
            .trim()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_end_matches('/');
        let base: Url = format!("https://{host}/").parse()?;
        let jar = Arc::new(Jar::default());
        // The web client keeps the school in a cookie; several REST endpoints need it.
        let school_cookie = format!(
            "schoolname=\"_{}\"; Path=/",
            base64::engine::general_purpose::STANDARD.encode(school)
        );
        jar.add_cookie_str(&school_cookie, &base);
        Ok(Self {
            http: http_client(jar.clone())?,
            jar,
            base,
            school: school.to_string(),
            session: None,
            jwt: None,
            credentials: None,
            children: Vec::new(),
            active_student: None,
            clock_offset_ms: 0,
            app_secret: None,
        })
    }

    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    pub fn server(&self) -> &str {
        self.base.host_str().unwrap_or_default()
    }

    pub fn school(&self) -> &str {
        &self.school
    }

    /// Password login through the JSON-RPC `authenticate` method.
    pub async fn login(&mut self, user: &str, password: &str) -> Result<&Session> {
        self.jwt = None;
        let result: Value = self
            .rpc_once(
                "authenticate",
                json!({ "user": user, "password": password, "client": "Stundo" }),
            )
            .await?;
        let session: Session = serde_json::from_value(result)?;
        // reqwest's jar already holds JSESSIONID from Set-Cookie; keep it explicitly too
        // in case the server only returned it in the body.
        let cookie = format!("JSESSIONID={}; Path=/WebUntis", session.session_id);
        self.jar.add_cookie_str(&cookie, &self.base);
        self.session = Some(session);
        self.credentials = Some(Credentials::Password {
            user: user.into(),
            password: password.into(),
        });
        Ok(self.session.as_ref().unwrap())
    }

    pub(crate) fn remember_secret(&mut self, user: &str, secret: &str) {
        self.credentials = Some(Credentials::Secret {
            user: user.into(),
            secret: secret.into(),
        });
    }

    pub async fn logout(&mut self) -> Result<()> {
        if self.session.is_some() {
            let _: Value = self
                .rpc_once("logout", json!({}))
                .await
                .unwrap_or(Value::Null);
        }
        self.session = None;
        self.jwt = None;
        self.credentials = None;
        self.children.clear();
        self.active_student = None;
        Ok(())
    }

    async fn relogin(&mut self) -> Result<()> {
        log::info!("session expired, logging in again");
        match self.credentials.clone() {
            Some(Credentials::Password { user, password }) => {
                self.login(&user, &password).await?;
            }
            Some(Credentials::Secret { user, secret }) => {
                self.login_secret(&user, &secret).await?;
            }
            None => return Err(Error::SessionExpired),
        }
        Ok(())
    }

    /// Raw JSON-RPC call against `/WebUntis/jsonrpc.do`.
    pub async fn rpc<T: DeserializeOwned>(&mut self, method: &str, params: Value) -> Result<T> {
        match self.rpc_once(method, params.clone()).await {
            Err(Error::SessionExpired) if self.credentials.is_some() => {
                self.relogin().await?;
                self.rpc_once(method, params).await
            }
            r => r,
        }
    }

    async fn rpc_once<T: DeserializeOwned>(&self, method: &str, params: Value) -> Result<T> {
        let url = self.url("/WebUntis/jsonrpc.do")?;
        let res: Value = self
            .http
            .post(url)
            .query(&[("school", &self.school)])
            .json(&json!({ "id": "Stundo", "jsonrpc": "2.0", "method": method, "params": params }))
            .send()
            .await?
            .json()
            .await?;
        if let Some(err) = res.get("error") {
            return Err(rpc_error(err));
        }
        let result = res
            .get("result")
            .cloned()
            .ok_or_else(|| Error::Unexpected(res.to_string()))?;
        Ok(serde_json::from_value(result)?)
    }

    /// GET a REST endpoint authorized by the session cookie only.
    pub async fn get<T: DeserializeOwned, Q: Serialize + ?Sized>(
        &mut self,
        path: &str,
        query: &Q,
    ) -> Result<T> {
        self.ensure_session()?;
        match self.get_unchecked(path, query).await {
            Err(Error::SessionExpired) if self.credentials.is_some() => {
                self.relogin().await?;
                self.get_unchecked(path, query).await
            }
            r => r,
        }
    }

    /// GET a REST endpoint that requires the JWT bearer token. Fetches/refreshes the
    /// token as needed, and logs in again if the session itself expired.
    pub async fn get_bearer<T: DeserializeOwned, Q: Serialize + ?Sized>(
        &mut self,
        path: &str,
        query: &Q,
    ) -> Result<T> {
        self.ensure_session()?;
        match self.bearer_once(path, query).await {
            Err(Error::SessionExpired) if self.credentials.is_some() => {
                self.relogin().await?;
                self.bearer_once(path, query).await
            }
            r => r,
        }
    }

    async fn bearer_once<T: DeserializeOwned, Q: Serialize + ?Sized>(
        &mut self,
        path: &str,
        query: &Q,
    ) -> Result<T> {
        for attempt in 0..2 {
            let token = self.token(attempt > 0).await?;
            let res = self
                .http
                .get(self.url(path)?)
                .query(query)
                .bearer_auth(token)
                .send()
                .await?;
            if res.status() == StatusCode::UNAUTHORIZED && attempt == 0 {
                continue;
            }
            return Self::decode(path, res).await;
        }
        unreachable!()
    }

    /// GETs several bearer endpoints, at most `limit` in flight at once, and returns the
    /// results in request order. Requests that hit an expired token or session are
    /// retried one by one through [`get_bearer`](Self::get_bearer), which refreshes the
    /// token or logs in again.
    pub(crate) async fn get_bearer_many<T: DeserializeOwned>(
        &mut self,
        requests: &[(String, Vec<(String, String)>)],
        limit: usize,
    ) -> Vec<Result<T>> {
        let mut out = Vec::with_capacity(requests.len());
        for chunk in requests.chunks(limit.max(1)) {
            let results: Vec<Result<T>> = match self.token(false).await {
                Ok(token) if self.session.is_some() => {
                    let this = &*self;
                    join_all(chunk.iter().map(|(p, q)| this.bearer_with(&token, p, q))).await
                }
                _ => chunk.iter().map(|_| Err(Error::SessionExpired)).collect(),
            };
            for ((path, query), r) in chunk.iter().zip(results) {
                let stale = match &r {
                    Err(Error::SessionExpired) => true,
                    Err(Error::Status { status, .. }) => *status == StatusCode::UNAUTHORIZED,
                    _ => false,
                };
                out.push(if stale {
                    self.get_bearer(path, query).await
                } else {
                    r
                });
            }
        }
        out
    }

    async fn bearer_with<T: DeserializeOwned, Q: Serialize + ?Sized>(
        &self,
        token: &str,
        path: &str,
        query: &Q,
    ) -> Result<T> {
        let res = self
            .http
            .get(self.url(path)?)
            .query(query)
            .bearer_auth(token)
            .send()
            .await?;
        Self::decode(path, res).await
    }

    /// Resolves an attachment link: absolute URLs as they are, `/…` against the server,
    /// anything else against `/WebUntis/`.
    pub(crate) fn resolve_link(&self, link: &str) -> Result<Url> {
        if link.starts_with('/') {
            return self.url(link);
        }
        match Url::parse(link) {
            Ok(u) => Ok(u),
            Err(_) => Ok(self.base.join("WebUntis/")?.join(link)?),
        }
    }

    /// Downloads a file. URLs on the school's server get the session cookie and bearer
    /// token (with re-login); other hosts only get `headers`. A redirect to another host
    /// (file storage) is followed; one on the same host means the session expired.
    pub(crate) async fn download_bytes(
        &mut self,
        url: Url,
        headers: &[(String, String)],
    ) -> Result<Vec<u8>> {
        if url.host_str() != self.base.host_str() {
            return external_bytes(url, headers).await;
        }
        self.ensure_session()?;
        match self.download_once(&url, headers).await {
            Err(Error::SessionExpired) if self.credentials.is_some() => {
                self.relogin().await?;
                self.download_once(&url, headers).await
            }
            r => r,
        }
    }

    async fn download_once(&mut self, url: &Url, headers: &[(String, String)]) -> Result<Vec<u8>> {
        for attempt in 0..2 {
            let token = self.token(attempt > 0).await?;
            let mut req = self.http.get(url.clone()).bearer_auth(token);
            for (k, v) in headers {
                req = req.header(k.as_str(), v.as_str());
            }
            let res = req.send().await?;
            let status = res.status();
            if status == StatusCode::UNAUTHORIZED && attempt == 0 {
                continue;
            }
            if status.is_redirection() {
                let target = res
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|l| url.join(l).ok());
                return match target {
                    Some(t) if t.host_str() != self.base.host_str() => external_bytes(t, &[]).await,
                    _ => Err(Error::SessionExpired),
                };
            }
            return body_bytes(url.path(), res).await;
        }
        unreachable!()
    }

    async fn token(&mut self, refresh: bool) -> Result<String> {
        if refresh || self.jwt.is_none() {
            let path = "/WebUntis/api/token/new";
            let res = self.http.get(self.url(path)?).send().await?;
            let status = res.status();
            if status.is_redirection() {
                return Err(Error::SessionExpired);
            }
            let body = res.text().await?;
            if !status.is_success() {
                return Err(Error::Status {
                    status,
                    path: path.into(),
                    body: truncate(body),
                });
            }
            self.jwt = Some(body.trim().to_string());
        }
        Ok(self.jwt.clone().unwrap())
    }

    async fn decode<T: DeserializeOwned>(path: &str, res: reqwest::Response) -> Result<T> {
        let status = res.status();
        // An expired session redirects to the login page instead of answering 401.
        if status.is_redirection() {
            return Err(Error::SessionExpired);
        }
        let body = res.text().await?;
        if !status.is_success() {
            return Err(Error::Status {
                status,
                path: path.into(),
                body: truncate(body),
            });
        }
        serde_json::from_str(&body).map_err(|e| {
            log::warn!(
                "decode {path} failed: {e}; body: {}",
                truncate(body.clone())
            );
            Error::Json(e)
        })
    }

    /// GET without requiring a session (used during login) and without retry.
    pub(crate) async fn get_unchecked<T: DeserializeOwned, Q: Serialize + ?Sized>(
        &self,
        path: &str,
        query: &Q,
    ) -> Result<T> {
        let res = self.http.get(self.url(path)?).query(query).send().await?;
        Self::decode(path, res).await
    }

    pub(crate) fn http(&self) -> &HttpClient {
        &self.http
    }

    pub(crate) fn url_for(&self, path: &str) -> Result<Url> {
        self.url(path)
    }

    pub(crate) fn set_session(&mut self, session: Session) {
        self.jwt = None;
        self.session = Some(session);
    }

    /// Value of a cookie the server set for `/WebUntis`.
    pub(crate) fn cookie(&self, name: &str) -> Option<String> {
        let url = self.url("/WebUntis/").ok()?;
        let header = self.jar.cookies(&url)?;
        header.to_str().ok()?.split(';').find_map(|kv| {
            let (k, v) = kv.trim().split_once('=')?;
            (k == name).then(|| v.to_string())
        })
    }

    fn ensure_session(&self) -> Result<()> {
        self.session.as_ref().map(|_| ()).ok_or(Error::NotLoggedIn)
    }

    fn url(&self, path: &str) -> Result<Url> {
        Ok(self.base.join(path.trim_start_matches('/'))?)
    }
}

fn truncate(mut s: String) -> String {
    if s.len() > 2000 {
        let mut cut = 2000;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
        s.push('…');
    }
    s
}

/// GET from a host other than the school's server (signed storage URLs, OneDrive):
/// no cookies, no token, redirects followed.
async fn external_bytes(url: Url, headers: &[(String, String)]) -> Result<Vec<u8>> {
    let client = build_http(Arc::new(Jar::default()), true)?;
    let path = url.path().to_string();
    let mut req = client.get(url);
    for (k, v) in headers {
        req = req.header(k.as_str(), v.as_str());
    }
    body_bytes(&path, req.send().await?).await
}

async fn body_bytes(path: &str, res: reqwest::Response) -> Result<Vec<u8>> {
    let status = res.status();
    if !status.is_success() {
        return Err(Error::Status {
            status,
            path: path.into(),
            body: truncate(res.text().await.unwrap_or_default()),
        });
    }
    Ok(res.bytes().await?.to_vec())
}

/// Polls all futures concurrently on the current task (no spawning, so it works on any
/// executor) and returns their outputs in order.
pub(crate) async fn join_all<F: std::future::Future>(
    futures: impl IntoIterator<Item = F>,
) -> Vec<F::Output> {
    use std::task::Poll;
    let mut futures: Vec<_> = futures.into_iter().map(Box::pin).collect();
    let mut outputs: Vec<Option<F::Output>> = futures.iter().map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut pending = false;
        for (f, out) in futures.iter_mut().zip(outputs.iter_mut()) {
            if out.is_none() {
                match f.as_mut().poll(cx) {
                    Poll::Ready(v) => *out = Some(v),
                    Poll::Pending => pending = true,
                }
            }
        }
        if pending {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;
    outputs
        .into_iter()
        .map(|o| o.expect("polled to completion"))
        .collect()
}
