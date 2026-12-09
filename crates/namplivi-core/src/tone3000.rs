//! TONE3000's API v1 (https://www.tone3000.com/api): signing in to the user's account by OAuth 2.0
//! with PKCE, through the default browser and a loopback redirect, or through a code typed on
//! https://www.tone3000.com/activate (RFC 8628); then the requests made with the session.
//!
//! Only the publishable key travels with the application; it is the `client_id` of both flows.
//! Network calls block: the application makes them off its interface thread.

use std::fmt;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::text::{fill, t};

pub mod download;
mod redirect;
#[cfg(any(test, feature = "test-server"))]
pub mod test_server;
pub mod tones;
mod wire;

/// The environment variable that lets the tests reach the real TONE3000: an access token of a
/// signed-in account (the device flow with scope `read` gives one).
#[cfg(test)]
const REAL_TOKEN: &str = "NAMPLIVI_TONE3000_TOKEN";

/// The site, which serves the API under `/api/v1`.
pub const SITE: &str = "https://www.tone3000.com";
/// Where a code of the fallback sign-in is typed.
pub const ACTIVATE: &str = "https://www.tone3000.com/activate";
/// The application's publishable key: made to be shipped, unlike the secret key, which never is.
pub const CLIENT_ID: &str = "t3k_pub_JTU9L_STItZ5WNf1JATDzaqxDRqaDbXd";
/// What the application calls itself on the network. Cloudflare, in front of TONE3000, refuses
/// some downloads to a client without a User-Agent of its own (HTTP 403, "error code: 1010").
pub const USER_AGENT: &str = concat!("Namplivi/", env!("CARGO_PKG_VERSION"));
/// How long one request may take, from its connection to the end of its answer; for a file
/// downloaded, how long its connection and its answer's head may take.
const REQUEST_LIMIT: Duration = Duration::from_secs(30);
/// How long a file downloaded may go without receiving anything. Its whole transfer has no
/// bound: on a slow link a large file takes longer than `REQUEST_LIMIT`.
const IDLE_LIMIT: Duration = Duration::from_secs(30);
/// How many random bytes one sign-in needs: 32 for the PKCE verifier, 16 for the state.
pub const RANDOM_BYTES: usize = 48;

/// The secrets of one browser sign-in: the verifier, sent only with the code exchange; its
/// SHA-256 challenge, sent with the authorization request; and the state, which the redirect must
/// bring back unchanged.
#[derive(Clone, PartialEq, Eq)]
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

impl Pkce {
    /// From `random`, bytes the caller draws from the system's secure generator.
    pub fn from_random(random: &[u8; RANDOM_BYTES]) -> Pkce {
        let verifier = base64url(&random[..32]);
        let challenge = base64url(&Sha256::digest(verifier.as_bytes()));
        Pkce {
            verifier,
            challenge,
            state: base64url(&random[32..]),
        }
    }
}

impl std::fmt::Debug for Pkce {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pkce { .. }")
    }
}

/// The session: what the service gave at sign-in or at the last refresh. Its `Debug` shows no
/// token.
#[derive(Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: String,
    pub refresh: String,
    /// When the access token expires, in seconds since 1970; `None` when the service did not say.
    pub expires_at: Option<u64>,
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Tokens {{ expires_at: {:?}, .. }}", self.expires_at)
    }
}

impl Tokens {
    /// From the token endpoint's answer, received at `now` (seconds since 1970).
    pub fn from_answer(body: &str, now: u64) -> Result<Tokens, Error> {
        let value = json(body)?;
        let text = |name: &str| text_field(&value, name).ok_or_else(|| missing(name));
        Ok(Tokens {
            access: text("access_token")?,
            refresh: text("refresh_token")?,
            expires_at: value
                .get("expires_in")
                .and_then(Value::as_f64)
                .map(|seconds| now.saturating_add(seconds.max(0.0) as u64)),
        })
    }

    /// Whether the access token is past, or within `REFRESH_MARGIN` of, its end at `now`.
    pub fn expired(&self, now: u64) -> bool {
        self.expires_at
            .is_some_and(|end| now.saturating_add(REFRESH_MARGIN) >= end)
    }
}

/// What hears each refresh of a [`Session`]: the tokens it replaced, then the new ones.
pub type Keeper = Arc<dyn Fn(&Tokens, &Tokens) + Send + Sync>;

/// The session every request of one sign-in shares, from any thread. A refresh happens under its
/// lock: requests made together refresh one refresh token once, since the service may refuse
/// it the second time. Its keeper hears each refresh as it happens, whatever then becomes of the
/// request that needed it.
pub struct Session {
    tokens: Mutex<Tokens>,
    keeper: Option<Keeper>,
}

impl Session {
    pub fn new(tokens: Tokens) -> Session {
        Session {
            tokens: Mutex::new(tokens),
            keeper: None,
        }
    }

    pub fn kept_by(tokens: Tokens, keeper: Keeper) -> Session {
        Session {
            tokens: Mutex::new(tokens),
            keeper: Some(keeper),
        }
    }

    pub fn tokens(&self) -> Tokens {
        self.lock().clone()
    }

    fn lock(&self) -> MutexGuard<'_, Tokens> {
        self.tokens.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Session {{ {:?} }}", *self.lock())
    }
}

/// A session as the application keeps it between runs, with the account's name, so that the
/// dialog names the account at once. In two parts: the system's credential store holds at most
/// 2560 bytes per credential, and an access token and a refresh token together may pass that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub tokens: Tokens,
    pub account: String,
}

/// The first line of the first part: the version of this format.
const KEPT_VERSION: &str = "1";

impl Kept {
    /// The first part: the format's version, the access token's end, the account, the access
    /// token, one per line. The second: the refresh token.
    pub fn to_parts(&self) -> (String, String) {
        let end = self
            .tokens
            .expires_at
            .map_or_else(|| "-".to_string(), |end| end.to_string());
        let account = self.account.replace(['\r', '\n'], " ");
        (
            format!("{KEPT_VERSION}\n{end}\n{account}\n{}", self.tokens.access),
            self.tokens.refresh.clone(),
        )
    }

    /// `None` when the parts are not of this format.
    pub fn from_parts(first: &str, second: &str) -> Option<Kept> {
        let mut lines = first.splitn(4, '\n');
        if lines.next()? != KEPT_VERSION {
            return None;
        }
        let expires_at = match lines.next()? {
            "-" => None,
            end => Some(end.parse().ok()?),
        };
        let account = lines.next()?.to_string();
        let access = lines.next()?.to_string();
        if access.is_empty() || second.is_empty() {
            return None;
        }
        Some(Kept {
            tokens: Tokens {
                access,
                refresh: second.to_string(),
                expires_at,
            },
            account,
        })
    }
}

/// How long before its end an access token is refreshed, as TONE3000's own clients do.
const REFRESH_MARGIN: u64 = 60;

/// Why a request to TONE3000, or a sign-in, did not succeed. Its `Display` is the log's English
/// line, which never holds a token, a code or a verifier; [`Error::text`] is what the user hears.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The service could not be reached: no network, no name resolution, a TLS failure.
    Network(String),
    /// The service answered with an error status, and the `error` or `message` it gave.
    Refused { status: u16, reason: Option<String> },
    /// The service refused the session itself: it is cleared, and the user signs in again.
    SessionEnded,
    /// The browser came back with a state this sign-in did not send.
    StateMismatch,
    /// The user refused the access in the browser.
    Denied,
    /// The browser came back with another error of the authorization: its code.
    Authorization(String),
    /// The code of the fallback sign-in expired before it was typed.
    Expired,
    /// The sign-in was abandoned: its dialog closed, or another sign-in replaced it.
    Cancelled,
    /// The default browser could not be opened.
    NoBrowser,
    /// An answer without what it should hold: which field, or what was wrong.
    Unreadable(String),
    /// The folder a tone is downloaded into, or its tone folder, could not be written: what the
    /// system said.
    Folder(String),
    /// A fault of Namplivi stopped the work: what stopped.
    Internal(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Network(detail) => write!(f, "TONE3000 out of reach: {detail}"),
            Error::Refused { status, reason } => write!(
                f,
                "TONE3000 refused: HTTP {status}{}",
                reason
                    .as_deref()
                    .map(|r| format!(", {r}"))
                    .unwrap_or_default()
            ),
            Error::SessionEnded => f.write_str("TONE3000 session refused by the service"),
            Error::StateMismatch => f.write_str("sign-in redirect with another state, refused"),
            Error::Denied => f.write_str("access denied in the browser"),
            Error::Authorization(code) => write!(f, "authorization refused: {code}"),
            Error::Expired => f.write_str("sign-in code expired"),
            Error::Cancelled => f.write_str("sign-in cancelled"),
            Error::NoBrowser => f.write_str("the default browser could not be opened"),
            Error::Unreadable(what) => write!(f, "TONE3000 answer unreadable: {what}"),
            Error::Folder(detail) => write!(f, "download folder not written: {detail}"),
            Error::Internal(what) => write!(f, "internal error: {what}"),
        }
    }
}

impl Error {
    /// What the application says of it.
    pub fn text(&self) -> String {
        match self {
            Error::Network(_) => t("TONE3000 could not be reached. Check the Internet connection."),
            Error::Refused { status: 429, .. } => t(
                "TONE3000 is receiving too many requests from Namplivi. Wait a minute, then try again.",
            ),
            Error::Refused { status, .. } => fill(
                &t("TONE3000 refused the request (HTTP {0})."),
                &[&status.to_string()],
            ),
            Error::SessionEnded => t("The TONE3000 session has ended. Sign in again."),
            Error::StateMismatch => t(
                "The browser's answer does not match this sign-in. It was refused; sign in again.",
            ),
            Error::Denied => t("Access to the TONE3000 account was refused in the browser."),
            Error::Authorization(_) => t("TONE3000 refused the sign-in."),
            Error::Expired => t("The sign-in code has expired. Ask for a new one."),
            Error::Cancelled => t("Sign-in cancelled."),
            Error::NoBrowser => t("The browser could not be opened. Sign in with a code instead."),
            Error::Unreadable(_) => t("TONE3000 gave an answer Namplivi cannot read."),
            Error::Folder(_) => t("Namplivi could not write the downloaded files."),
            Error::Internal(_) => t("The download stopped on an error in Namplivi."),
        }
    }
}

/// The text field `name` of `value`, trimmed; `None` when it is absent or blank.
fn text_field(value: &Value, name: &str) -> Option<String> {
    value
        .get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn missing(field: &str) -> Error {
    Error::Unreadable(format!("no {field}"))
}

fn json(body: &str) -> Result<Value, Error> {
    serde_json::from_str(body).map_err(|e| Error::Unreadable(format!("not JSON ({e})")))
}

/// Seconds since 1970, now.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The page the browser shows once it is back at the application, in the interface's language.
#[derive(Clone, Debug)]
pub struct Pages {
    /// The `lang` of the page: the interface's language code.
    pub language: String,
    pub title: String,
    /// Shown when the redirect brought a code back; the exchange follows.
    pub signed_in: String,
    /// Shown when it brought an error, or another state.
    pub failed: String,
}

impl Pages {
    /// The page, in the interface's language.
    pub fn new(language: &str) -> Pages {
        Pages {
            language: language.to_string(),
            title: t("Namplivi and TONE3000"),
            signed_in: t("Signed in to TONE3000. You can return to Namplivi."),
            failed: t("Sign-in to TONE3000 failed. Return to Namplivi to know why."),
        }
    }
}

/// The code of the fallback sign-in, to type on the activation page, and what polling it needs.
#[derive(Clone, PartialEq, Eq)]
pub struct DeviceCode {
    device_code: String,
    /// "XXXX-XXXX", to type at `verification_uri`.
    pub user_code: String,
    pub verification_uri: String,
    /// Its lifetime in seconds.
    pub expires_in: u64,
    /// The seconds to wait between two polls.
    pub interval: u64,
}

impl fmt::Debug for DeviceCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceCode")
            .field("user_code", &self.user_code)
            .field("verification_uri", &self.verification_uri)
            .field("expires_in", &self.expires_in)
            .field("interval", &self.interval)
            .finish_non_exhaustive()
    }
}

/// RFC 8628, section 3.2: the interval when the service gives none.
const DEFAULT_INTERVAL: u64 = 5;
/// RFC 8628, section 3.5: what `slow_down` adds to the interval.
const SLOW_DOWN: u64 = 5;

impl DeviceCode {
    pub fn from_answer(body: &str) -> Result<DeviceCode, Error> {
        let value = json(body)?;
        let text = |name: &str| text_field(&value, name).ok_or_else(|| missing(name));
        Ok(DeviceCode {
            device_code: text("device_code")?,
            user_code: text("user_code")?,
            verification_uri: text("verification_uri")?,
            expires_in: value
                .get("expires_in")
                .and_then(Value::as_u64)
                .ok_or_else(|| missing("expires_in"))?,
            interval: value
                .get("interval")
                .and_then(Value::as_u64)
                .unwrap_or(DEFAULT_INTERVAL),
        })
    }
}

/// The signed-in account, from `GET /user`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    /// Its display name, which only verified creators have, otherwise its username.
    pub name: String,
}

impl Account {
    pub fn from_answer(body: &str) -> Result<Account, Error> {
        let value = json(body)?;
        let name = text_field(&value, "display_name")
            .or_else(|| text_field(&value, "username"))
            .ok_or_else(|| missing("username"))?;
        Ok(Account { name })
    }
}

/// The requests the API takes with a session.
#[derive(Clone, Copy)]
enum Method {
    Get,
    Put,
    Delete,
}

/// A status and a body, as received.
struct Answer {
    status: u16,
    body: String,
}

/// TONE3000, or a server standing in for it in the tests.
pub struct Service {
    /// The site's address without a final slash; the API is under `/api/v1`.
    base: String,
    agent: ureq::Agent,
    /// What bounds a file downloaded: its connection and its answer's head, then each wait for
    /// more of it.
    request_limit: Duration,
    idle_limit: Duration,
}

impl Service {
    pub fn new(base: &str) -> Service {
        Service::with_limits(base, REQUEST_LIMIT, IDLE_LIMIT)
    }

    /// `request` bounds a request, and a file's connection and answer's head; `idle`, each wait
    /// for more of a file.
    pub fn with_limits(base: &str, request: Duration, idle: Duration) -> Service {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .timeout_global(Some(request))
            .build()
            .new_agent();
        Service {
            base: base.trim_end_matches('/').to_string(),
            agent,
            request_limit: request,
            idle_limit: idle,
        }
    }

    /// The real service.
    pub fn tone3000() -> Service {
        Service::new(SITE)
    }

    fn answer(
        result: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<Answer, Error> {
        let mut response = result.map_err(|e| Error::Network(e.to_string()))?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|e| Error::Network(e.to_string()))?;
        Ok(Answer { status, body })
    }

    /// A form POST to the token endpoint, or to the device authorization's.
    fn post_form(&self, path: &str, fields: &[(&str, &str)]) -> Result<Answer, Error> {
        Self::answer(
            self.agent
                .post(self.api(path))
                .header("Content-Type", "application/x-www-form-urlencoded")
                .send(form_encode(fields)),
        )
    }

    /// The tokens of a successful answer of the token endpoint; its error otherwise.
    fn tokens(answer: Answer) -> Result<Tokens, Error> {
        if answer.status == 200 {
            Tokens::from_answer(&answer.body, now())
        } else {
            Err(refusal(&answer))
        }
    }

    /// Asks for a code of the fallback sign-in.
    pub fn start_device(&self) -> Result<DeviceCode, Error> {
        let answer = self.post_form(
            "/oauth/device_authorization",
            &[("client_id", CLIENT_ID), ("scope", "read")],
        )?;
        if answer.status != 200 {
            return Err(refusal(&answer));
        }
        DeviceCode::from_answer(&answer.body)
    }

    /// Polls for the session at the pace the service asks, until the code is typed and accepted,
    /// refused, or expired; `cancel` abandons it.
    pub fn wait_device(&self, code: &DeviceCode, cancel: &AtomicBool) -> Result<Tokens, Error> {
        let started = std::time::Instant::now();
        let lifetime = Duration::from_secs(code.expires_in);
        let mut interval = Duration::from_secs(code.interval);
        loop {
            // Sleeps in small steps, so that a cancel is seen at once.
            let until = std::time::Instant::now() + interval;
            while std::time::Instant::now() < until {
                if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err(Error::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(50).min(interval));
            }
            if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(Error::Cancelled);
            }
            if started.elapsed() >= lifetime {
                return Err(Error::Expired);
            }
            let answer = self.post_form(
                "/oauth/token",
                &[
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ("device_code", &code.device_code),
                    ("client_id", CLIENT_ID),
                ],
            )?;
            if answer.status == 200 {
                return Tokens::from_answer(&answer.body, now());
            }
            let refused = refusal(&answer);
            let reason = match &refused {
                Error::Refused { reason, .. } => reason.as_deref(),
                _ => None,
            };
            match reason {
                Some("authorization_pending") => {}
                Some("slow_down") => interval += Duration::from_secs(SLOW_DOWN),
                Some("expired_token") => return Err(Error::Expired),
                Some("access_denied") => return Err(Error::Denied),
                _ => return Err(refused),
            }
        }
    }

    /// A new access token for `tokens`. A refusal of the refresh token itself (400 or 401) ends
    /// the session; any other failure leaves it as it is, to try again later.
    pub fn refresh(&self, tokens: &Tokens) -> Result<Tokens, Error> {
        let answer = self.post_form(
            "/oauth/token",
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", &tokens.refresh),
                ("client_id", CLIENT_ID),
            ],
        )?;
        match answer.status {
            200 => {
                // A service may keep the refresh token and not send it again.
                let body = json(&answer.body)?;
                let mut fresh = body.as_object().cloned().unwrap_or_default();
                fresh
                    .entry("refresh_token")
                    .or_insert_with(|| Value::String(tokens.refresh.clone()));
                Tokens::from_answer(&Value::Object(fresh).to_string(), now())
            }
            400 | 401 => Err(Error::SessionEnded),
            _ => Err(refusal(&answer)),
        }
    }

    /// The access token to send: the session's, refreshed first when it is at its end.
    fn access(&self, session: &Session) -> Result<String, Error> {
        let mut tokens = session.lock();
        if tokens.expired(now()) {
            self.refresh_into(session, &mut tokens)?;
        }
        Ok(tokens.access.clone())
    }

    /// The access token to send again after the service refused `refused`: the session's, if
    /// another request already refreshed it, otherwise refreshed now.
    fn access_after_refusal(&self, session: &Session, refused: &str) -> Result<String, Error> {
        let mut tokens = session.lock();
        if tokens.access == refused {
            self.refresh_into(session, &mut tokens)?;
        }
        Ok(tokens.access.clone())
    }

    fn refresh_into(&self, session: &Session, tokens: &mut Tokens) -> Result<(), Error> {
        let fresh = self.refresh(tokens)?;
        if let Some(keeper) = &session.keeper {
            keeper(tokens, &fresh);
        }
        *tokens = fresh;
        Ok(())
    }

    /// `GET` of `path` (under `/api/v1`, with its query) with the session, refreshed first when
    /// its access token is at its end, and once more when the service refuses it anyway.
    pub fn get(&self, session: &Session, path: &str) -> Result<Value, Error> {
        let answer = self.send(session, Method::Get, path)?;
        match answer.status {
            200 => json(&answer.body),
            _ => Err(refusal(&answer)),
        }
    }

    /// Adds the tone `id` to the account's favorites, or removes it: the service does either
    /// again without complaint.
    pub fn set_favorite(&self, session: &Session, id: u64, favorite: bool) -> Result<(), Error> {
        let method = if favorite {
            Method::Put
        } else {
            Method::Delete
        };
        let answer = self.send(session, method, &format!("/tones/{id}/favorite"))?;
        match answer.status {
            200..=299 => Ok(()),
            _ => Err(refusal(&answer)),
        }
    }

    /// `method` on `path` with the session, as `get` sends it; a refusal of the session after
    /// its refresh ends it.
    fn send(&self, session: &Session, method: Method, path: &str) -> Result<Answer, Error> {
        let access = self.access(session)?;
        let mut answer = self.send_with(&access, method, path)?;
        if answer.status == 401 {
            let access = self.access_after_refusal(session, &access)?;
            answer = self.send_with(&access, method, path)?;
        }
        if answer.status == 401 {
            return Err(Error::SessionEnded);
        }
        Ok(answer)
    }

    fn send_with(&self, access: &str, method: Method, path: &str) -> Result<Answer, Error> {
        let bearer = format!("Bearer {access}");
        let url = self.api(path);
        let sent = match method {
            Method::Put => self
                .agent
                .put(url)
                .header("Authorization", bearer)
                .send_empty(),
            Method::Delete => self
                .agent
                .delete(url)
                .header("Authorization", bearer)
                .call(),
            Method::Get => self.agent.get(url).header("Authorization", bearer).call(),
        };
        Self::answer(sent)
    }

    /// Page `page` of the tones `query` asks for, filtered as the query's choices say.
    pub fn tones(
        &self,
        session: &Session,
        query: &tones::Query,
        page: u32,
    ) -> Result<tones::Page, Error> {
        let value = self.get(session, &query.path(page))?;
        tones::Page::from_answer(&value, query)
    }

    /// The signed-in account.
    pub fn account(&self, session: &Session) -> Result<Account, Error> {
        let value = self.get(session, "/user")?;
        Account::from_answer(&value.to_string())
    }

    /// Signs in through the default browser: `open` opens the authorization page, `random` gives
    /// this sign-in its secrets. Waits for the browser's return to a loopback address, then
    /// exchanges the code for the session. `cancel` abandons the wait.
    pub fn sign_in_with_browser(
        &self,
        random: &[u8; RANDOM_BYTES],
        pages: &Pages,
        cancel: &AtomicBool,
        open: impl FnOnce(&str) -> bool,
    ) -> Result<Tokens, Error> {
        let pkce = Pkce::from_random(random);
        let redirect = redirect::Redirect::listen()
            .map_err(|e| Error::Network(format!("loopback listener: {e}")))?;
        let uri = redirect.uri();
        if !open(&self.authorize_url(&pkce, &uri)) {
            return Err(Error::NoBrowser);
        }
        let code = redirect.wait(&pkce.state, pages, cancel)?;
        Self::tokens(self.post_form(
            "/oauth/token",
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("code_verifier", &pkce.verifier),
                ("redirect_uri", &uri),
                ("client_id", CLIENT_ID),
            ],
        )?)
    }

    fn api(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.base)
    }

    /// The page the browser opens to sign in and let the application in.
    pub fn authorize_url(&self, pkce: &Pkce, redirect_uri: &str) -> String {
        let query = form_encode(&[
            ("client_id", CLIENT_ID),
            ("redirect_uri", redirect_uri),
            ("response_type", "code"),
            ("code_challenge", &pkce.challenge),
            ("code_challenge_method", "S256"),
            ("state", &pkce.state),
        ]);
        format!("{}?{query}", self.api("/oauth/authorize"))
    }
}

/// The error of an answer that is not a success: its status, and the `error` or `message` field of
/// its body when it is JSON. The rest of the body never goes further.
fn refusal(answer: &Answer) -> Error {
    let reason = serde_json::from_str::<Value>(&answer.body)
        .ok()
        .and_then(|v| {
            ["error", "message"]
                .iter()
                .find_map(|k| v.get(*k).and_then(Value::as_str).map(str::to_string))
        });
    Error::Refused {
        status: answer.status,
        reason,
    }
}

/// Base64url without padding (RFC 4648, section 5), as PKCE writes its values.
fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
        }
    }
    out
}

/// `application/x-www-form-urlencoded`, for a query or a request body.
pub fn form_encode(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The pairs of a query or a form body, decoded. A malformed escape is kept as it is.
pub fn form_decode(text: &str) -> Vec<(String, String)> {
    text.split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(k), percent_decode(v))
        })
        .collect()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = |b: u8| char::from(b).to_digit(16);
                match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        i += 2;
                    }
                    _ => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests;
