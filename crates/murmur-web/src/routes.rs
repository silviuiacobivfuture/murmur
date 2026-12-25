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
    gate::{Gate, require},
    history,
    hub::Hub,
    limits::Attempts,
    live,
    owner::{self, Owners},
    phones::{Paired, Phones},
    pictures,
    respond::{self, Response},
    squeeze::squeeze,
    upload::Uploads,
    visits::Visits,
};

const JSON: &str = "application/json";
const MAX_BODY: usize = 64 * 1024;
/// The daemon takes 512 KB of text, which can be longer as JSON.
const MAX_MESSAGE: usize = 1024 * 1024;
const BODY_PATIENCE: Duration = Duration::from_secs(20);

pub(crate) struct Context {
    pub gate: Gate,
    pub phones: Arc<Phones>,
    pub codes: Codes,
    pub attempts: Attempts,
    pub visits: Visits,
    pub daemon: Daemon,
    pub hub: Arc<Hub>,
    pub downloads: Downloads,
    pub uploads: Uploads,
    pub owners: Owners,
}

impl Context {
    pub async fn answer(&self, from: IpAddr, request: Request<Incoming>) -> Response {
        let asked = request.headers().clone();
        let mut response = self.route(from, request).await.unwrap_or_else(|error| {
            let mut response = respond::error(&error);
            if error == WebError::NotPaired {
                self.add_cookie(&mut response, &self.gate.clear_cookie());
            }
            response
        });
        squeeze(&asked, &mut response);
        respond::protect(response.headers_mut());
        response
    }

    async fn route(&self, from: IpAddr, request: Request<Incoming>) -> Result<Response, WebError> {
        let (parts, body) = request.into_parts();
        self.gate.check(&parts)?;
        let path = parts.uri.path();
        let reads = parts.method == Method::GET;
        if reads && let Some(asset) = assets::find(path, &parts.headers) {
            return Ok(asset);
        }
        let writes = parts.method == Method::POST;
        if writes && path == "/api/pair" {
            self.attempts.check(from)?;
            require(&parts.headers, JSON)?;
            return self.pair(from, &read(body, MAX_BODY).await?).await;
        }

        let token = self.gate.token(&parts.headers);
        let paired = self.identify(from, token)?;
        let daemon = &self.daemon;
        if reads {
            return match path {
                "/api/status" => api::status(daemon, &self.hub, &self.owners, &paired).await,
                "/api/history" => history::page(daemon, parts.uri.query()).await,
                "/api/item" => history::whole(daemon, parts.uri.query()).await,
                "/api/storage" => owner::storage(daemon).await,
                "/api/nets" => owner::nets(daemon).await,
                "/api/events" => live::open(&self.hub, &self.phones, paired),
                _ => match (
                    path.strip_prefix("/api/file/"),
                    path.strip_prefix("/api/picture/"),
                ) {
                    (Some(hash), _) => self.downloads.send(daemon, hash, paired).await,
                    (_, Some(wanted)) => pictures::send(daemon, wanted).await,
                    _ => Err(WebError::NotOffered),
                },
            };
        }
        if !writes || !is_known(path) {
            return Err(WebError::NotOffered);
        }
        if path == "/api/upload" {
            require(&parts.headers, "application/octet-stream")?;
            let (headers, query) = (&parts.headers, parts.uri.query());
            let uploads = &self.uploads;
            return uploads.receive(daemon, headers, query, body, paired).await;
        }
        require(&parts.headers, JSON)?;
        let limit = match path {
            "/api/send" => MAX_MESSAGE,
            _ => MAX_BODY,
        };
        self.change(path, &read(body, limit).await?, &paired).await
    }

    async fn change(&self, path: &str, body: &[u8], paired: &Paired) -> Result<Response, WebError> {
        let (daemon, uploads, owners) = (&self.daemon, &self.uploads, &self.owners);
        match path {
            "/api/decide" => api::forward::<api::Decide>(daemon, body).await,
            "/api/policy" => api::forward::<api::SetPolicy>(daemon, body).await,
            "/api/team" => api::forward::<api::SetTeam>(daemon, body).await,
            "/api/machine" => api::forward::<api::Rename>(daemon, body).await,
            "/api/dismiss" => api::forward::<api::Dismiss>(daemon, body).await,
            "/api/orchestrator" => api::forward::<api::Orchestrate>(daemon, body).await,
            "/api/restart" => api::forward::<api::Restart>(daemon, body).await,
            "/api/update" => api::forward::<api::Update>(daemon, body).await,
            "/api/sending" => api::forward::<api::SetSending>(daemon, body).await,
            "/api/popups" => api::forward::<api::SetPopups>(daemon, body).await,
            "/api/send" => api::send(daemon, uploads, body, paired).await,
            "/api/share" => api::share(daemon, uploads, body, paired).await,
            "/api/discard" => api::discard(uploads, body, paired),
            "/api/unlock" => owners.unlock(body, paired).await,
            "/api/lock" => owners.lock(body, paired),
            "/api/pin" => owners.set_pin(body, paired).await,
            "/api/remove" => owners.forward::<owner::Remove>(body, paired).await,
            "/api/pairing" => owners.pair(body, paired).await,
            "/api/revoke" => owners.forward::<owner::Revoke>(body, paired).await,
            "/api/page" => owners.forward::<owner::SetPage>(body, paired).await,
            "/api/nets" => owners.change_nets(body).await,
            "/api/space" => owners.forward::<owner::SetSpace>(body, paired).await,
            "/api/limits" => owners.forward::<owner::SetLimits>(body, paired).await,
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

/// Checked before the body is read.
fn is_known(path: &str) -> bool {
    const CHANGES: [&str; 24] = [
        "decide",
        "policy",
        "team",
        "machine",
        "dismiss",
        "send",
        "share",
        "upload",
        "discard",
        "unlock",
        "lock",
        "pin",
        "remove",
        "pairing",
        "revoke",
        "page",
        "limits",
        "space",
        "nets",
        "orchestrator",
        "restart",
        "update",
        "popups",
        "sending",
    ];
    let name = path.strip_prefix("/api/");
    name.is_some_and(|name| CHANGES.contains(&name))
}

async fn read(body: Incoming, limit: usize) -> Result<Vec<u8>, WebError> {
    let too_large = || WebError::TooLarge(limit as u64);
    // Refuses a declared size at once, and checks what really arrives.
    if body.size_hint().lower() > limit as u64 {
        return Err(too_large());
    }
    let whole = tokio::time::timeout(BODY_PATIENCE, Limited::new(body, limit).collect())
        .await
        .map_err(|_| WebError::TooSlow)?;
    match whole {
        Ok(collected) => Ok(collected.to_bytes().into()),
        Err(error) if error.is::<LengthLimitError>() => Err(too_large()),
        Err(error) => Err(WebError::Invalid(error.to_string())),
    }
}
