//! Finds the answer to each request. Anything not listed here is refused.

use std::{net::IpAddr, sync::Arc, time::Duration};

use http_body_util::{BodyExt, LengthLimitError, Limited};
use hyper::{
    Method, Request,
    body::{Body as _, Incoming},
    header::{HeaderValue, SET_COOKIE},
};
use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::{
    WebError, api, assets,
    codes::Codes,
    daemon::Daemon,
    download::Downloads,
    gate::{Gate, require_json},
    hub::Hub,
    limits::Attempts,
    live,
    phones::{Paired, Phones},
    respond::{self, Response},
};

const MAX_BODY: usize = 64 * 1024;
const BODY_PATIENCE: Duration = Duration::from_secs(20);

pub(crate) struct Context {
    pub gate: Gate,
    pub phones: Arc<Phones>,
    pub codes: Codes,
    pub attempts: Attempts,
    pub daemon: Daemon,
    pub hub: Arc<Hub>,
    pub downloads: Downloads,
}

impl Context {
    pub async fn answer(&self, from: IpAddr, request: Request<Incoming>) -> Response {
        let mut response = self.route(from, request).await.unwrap_or_else(|error| {
            let mut response = respond::error(&error);
            if error == WebError::NotPaired {
                self.add_cookie(&mut response, &self.gate.clear_cookie());
            }
            response
        });
        respond::protect(response.headers_mut());
        response
    }

    async fn route(&self, from: IpAddr, request: Request<Incoming>) -> Result<Response, WebError> {
        let (parts, body) = request.into_parts();
        self.gate.check(&parts)?;
        let path = parts.uri.path();
        let reads = parts.method == Method::GET;
        if reads && let Some(asset) = assets::find(path) {
            return Ok(asset);
        }
        let writes = parts.method == Method::POST;
        if writes && path == "/api/pair" {
            self.attempts.check(from)?;
            require_json(&parts.headers)?;
            return self.pair(from, &read(body).await?).await;
        }

        let token = self.gate.token(&parts.headers);
        let paired = self.identify(from, token)?;
        let daemon = &self.daemon;
        if reads {
            return match path {
                "/api/status" => api::status(daemon, &self.hub).await,
                "/api/history" => api::history(daemon, parts.uri.query()).await,
                "/api/events" => live::open(&self.hub, &self.phones, paired),
                _ => match path.strip_prefix("/api/file/") {
                    Some(hash) => self.downloads.send(daemon, hash, paired).await,
                    None => Err(WebError::NotOffered),
                },
            };
        }
        let known = matches!(
            path,
            "/api/decide"
                | "/api/policy"
                | "/api/team"
                | "/api/send"
                | "/api/machine"
                | "/api/dismiss"
        );
        if !writes || !known {
            return Err(WebError::NotOffered);
        }
        require_json(&parts.headers)?;
        let body = read(body).await?;
        match path {
            "/api/decide" => api::forward::<api::Decide>(daemon, &body).await,
            "/api/policy" => api::forward::<api::SetPolicy>(daemon, &body).await,
            "/api/team" => api::forward::<api::SetTeam>(daemon, &body).await,
            "/api/send" => api::forward::<api::Send>(daemon, &body).await,
            "/api/machine" => api::forward::<api::Rename>(daemon, &body).await,
            "/api/dismiss" => api::forward::<api::Dismiss>(daemon, &body).await,
            _ => Err(WebError::NotOffered),
        }
    }

    /// A wrong token counts as a failed attempt; a missing one is just a phone
    /// that is not paired yet.
    fn identify(&self, from: IpAddr, token: Option<&str>) -> Result<Paired, WebError> {
        let token = token.ok_or(WebError::NotPaired)?;
        if let Some(paired) = self.phones.authenticate(token) {
            return Ok(paired);
        }
        self.attempts.check(from)?;
        self.attempts.failed(from);
        Err(WebError::NotPaired)
    }

    async fn pair(&self, from: IpAddr, body: &[u8]) -> Result<Response, WebError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Pair {
            code: String,
            name: Label,
        }
        #[derive(Serialize)]
        struct Welcome {
            name: Label,
        }
        let Pair { code, name } = api::parse(body)?;
        self.codes
            .redeem(&code)
            .inspect_err(|_| self.attempts.failed(from))?;
        let phones = self.phones.clone();
        let (name, token) = tokio::task::spawn_blocking(move || phones.add(&name))
            .await
            .map_err(|error| WebError::Io(error.to_string()))??;
        let mut response = respond::json(&Welcome { name })?;
        self.add_cookie(&mut response, &self.gate.set_cookie(&token));
        Ok(response)
    }

    fn add_cookie(&self, response: &mut Response, cookie: &str) {
        if let Ok(value) = HeaderValue::from_str(cookie) {
            response.headers_mut().insert(SET_COOKIE, value);
        }
    }
}

async fn read(body: Incoming) -> Result<Vec<u8>, WebError> {
    // Refuses a declared size at once, and checks what really arrives.
    if body.size_hint().lower() > MAX_BODY as u64 {
        return Err(WebError::TooLarge);
    }
    let whole = tokio::time::timeout(BODY_PATIENCE, Limited::new(body, MAX_BODY).collect())
        .await
        .map_err(|_| WebError::TooSlow)?;
    match whole {
        Ok(collected) => Ok(collected.to_bytes().into()),
        Err(error) if error.is::<LengthLimitError>() => Err(WebError::TooLarge),
        Err(error) => Err(WebError::Invalid(error.to_string())),
    }
}
