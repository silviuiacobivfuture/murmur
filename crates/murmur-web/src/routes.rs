//! Finds the answer to each request. Anything not listed here is refused.

use std::{net::IpAddr, sync::Arc, time::Duration};

use http_body_util::{BodyExt, LengthLimitError, Limited};
use hyper::{
    Method, Request,
    body::{Body as _, Incoming},
    header::{HeaderValue, SET_COOKIE},
    http::request::Parts,
};
use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::{
    WebError, api, asks, assets,
    codes::Codes,
    daemon::Daemon,
    download::Downloads,
    gate::{Gate, require},
    history,
    https::Scheme,
    hubs::Hubs,
    limits::Attempts,
    live, messages,
    owner::{self, Owners},
    passes::{self, Book},
    people,
    phones::{Paired, Phones},
    pictures,
    respond::{self, Response},
    roles, rooms,
    signature::Signatures,
    squeeze::squeeze,
    upload::Uploads,
    view::Views,
    visits::Visits,
};

pub(crate) const JSON: &str = "application/json";
pub(crate) const MAX_BODY: usize = 64 * 1024;
/// The daemon takes 512 KB of text, which can be longer as JSON.
const MAX_MESSAGE: usize = 1024 * 1024;
const BODY_PATIENCE: Duration = Duration::from_secs(20);

pub(crate) struct Context {
    pub gate: Gate,
    pub phones: Arc<Phones>,
    pub book: Option<Arc<dyn Book>>,
    pub codes: Codes,
    pub signatures: Signatures,
    pub attempts: Attempts,
    pub visits: Visits,
    pub daemon: Daemon,
    pub hubs: Hubs,
    pub downloads: Downloads,
    pub views: Views,
    pub uploads: Uploads,
    pub owners: Owners,
}

impl Context {
    pub async fn answer(&self, from: IpAddr, request: Request<Incoming>) -> Response {
        let asked = request.headers().clone();
        let scheme = Scheme::of(request.extensions());
        let mut response = self.route(from, request).await.unwrap_or_else(|error| {
            let mut response = respond::error(&error);
            if error == WebError::NotPaired {
                self.add_cookies(&mut response, &self.gate.clear_cookies(scheme));
            }
            response
        });
        squeeze(&asked, &mut response);
        respond::name_version(response.headers_mut());
        respond::protect(response.headers_mut());
        response
    }

    async fn route(&self, from: IpAddr, request: Request<Incoming>) -> Result<Response, WebError> {
        let (mut parts, body) = request.into_parts();
        let scheme = Scheme::of(&parts.extensions);
        let path = parts.uri.path();
        let reads = parts.method == Method::GET;
        if reads && path == "/api/here" {
            let host = self.gate.check_host(&parts)?;
            return passes::here(self.book.clone(), &parts, &host).await;
        }
        self.gate.check(&parts)?;
        if reads && let Some(asset) = assets::answer(&parts) {
            return Ok(asset);
        }
        let writes = parts.method == Method::POST;
        if writes && path == "/api/pair" {
            self.attempts.check(from)?;
            require(&parts.headers, JSON)?;
            return self
                .pair((from, scheme), &read(body, MAX_BODY).await?)
                .await;
        }
        if writes && path == "/api/enter" {
            self.attempts.check(from)?;
            require(&parts.headers, JSON)?;
            let token = self.gate.token(&parts).map(str::to_owned);
            let had = token.map(|token| self.signatures.admit(&self.phones, &mut parts, &token));
            let had = had.transpose()?.flatten();
            let body = read(body, MAX_BODY).await?;
            had.as_ref().map_or(Ok(()), |had| had.vouch(&body))?;
            return self.enter((from, scheme), &body, had).await;
        }
        let token = self.cookie(from, &parts)?;
        if reads && path == "/api/nonce" {
            return self.signatures.fresh();
        }
        let paired = self.signatures.admit(&self.phones, &mut parts, &token)?;
        let paired = paired.ok_or(WebError::NotPaired)?;
        let (room, path) = room_of(parts.uri.path());
        let mut daemon = Daemon {
            room,
            ..self.daemon.clone()
        };
        daemon.open = self.owners.unlocked.find(&daemon, &paired);
        let (daemon, path) = (&daemon, path.as_str());
        if reads {
            paired.vouch(&[])?;
            return match path {
                "/api/status" => {
                    let hub = self.hubs.of(daemon).await?;
                    api::status(daemon, &hub, &paired, self.gate.is_here(from)).await
                }
                "/api/history" => history::page(daemon, parts.uri.query()).await,
                "/api/item" => history::whole(daemon, parts.uri.query()).await,
                "/api/storage" => owner::storage(daemon).await,
                "/api/nets" => owner::nets(daemon).await,
                "/api/inbox" => roles::inbox(daemon).await,
                "/api/events" => {
                    let hub = self.hubs.of(daemon).await?;
                    live::open(&hub, &self.phones, paired)
                }
                _ => {
                    if let Some(hash) = path.strip_prefix("/api/file/") {
                        self.downloads.send(daemon, hash, paired).await
                    } else if let Some(wanted) = path.strip_prefix("/api/picture/") {
                        pictures::send(daemon, wanted).await
                    } else if let Some(wanted) = path.strip_prefix("/api/view/") {
                        let files = (&self.downloads, &self.uploads);
                        let query = parts.uri.query();
                        self.views
                            .send(daemon, files, (wanted, query), paired)
                            .await
                    } else {
                        Err(WebError::NotOffered)
                    }
                }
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
            "/api/send" | "/api/dialog" | "/api/asks/route" | "/api/asks/context"
            // Each byte of the file is a number.
            | "/api/template" => MAX_MESSAGE,
            _ => MAX_BODY,
        };
        let body = read(body, limit).await?;
        paired.vouch(&body)?;
        if path == "/api/key" {
            let phones = &self.phones;
            return self.signatures.register(phones, parts, &body, paired).await;
        }
        if path == "/api/passes" {
            return passes::give(daemon, &body, &paired, scheme).await;
        }
        let is_here = self.gate.is_here(from);
        self.change(daemon, path, &body, (&paired, is_here)).await
    }

    async fn change(
        &self,
        daemon: &Daemon,
        path: &str,
        body: &[u8],
        by: (&Paired, bool),
    ) -> Result<Response, WebError> {
        let (uploads, owners) = (&self.uploads, &self.owners);
        let (paired, is_here) = by;
        if let Some(group) = path.strip_prefix("/api/asks/") {
            return asks::handle(owners, daemon, group, body, by).await;
        }
        let managing = ["create", "join", "find", "leave", "password", "accept"];
        if managing
            .iter()
            .any(|one| path.strip_prefix("/api/") == Some(one))
        {
            let status = daemon.status().await?;
            let checked = owners.check_managing(daemon, &status, paired, is_here);
            checked.await?;
            return match path {
                "/api/create" => rooms::create(daemon, body).await,
                "/api/join" => rooms::join(daemon, body).await,
                "/api/find" => rooms::find(daemon, body).await,
                "/api/leave" => rooms::leave(owners, daemon, &status, body).await,
                "/api/password" => rooms::change_password(owners, daemon, body).await,
                _ => people::accept(daemon, body).await,
            };
        }
        match path {
            "/api/template" => api::template(body),
            "/api/decide" => api::forward::<api::Decide>(daemon, body).await,
            "/api/policy" => api::forward::<api::SetPolicy>(daemon, body).await,
            "/api/machine" => api::forward::<api::Rename>(daemon, body).await,
            "/api/dismiss" => api::forward::<api::Dismiss>(daemon, body).await,
            "/api/lead" => api::forward::<api::Lead>(daemon, body).await,
            "/api/restart" => api::forward::<api::Restart>(daemon, body).await,
            "/api/update" => api::forward::<api::Update>(daemon, body).await,
            "/api/sending" => api::forward::<api::SetSending>(daemon, body).await,
            "/api/paste" => api::forward::<api::Paste>(daemon, body).await,
            "/api/popups" => api::forward::<api::SetPopups>(daemon, body).await,
            "/api/send" => api::send(daemon, uploads, body, paired).await,
            "/api/takeback" => messages::write::<messages::TakeBack>(daemon, body).await,
            "/api/again" => messages::write::<messages::Again>(daemon, body).await,
            "/api/tell" => messages::write::<messages::Tell>(daemon, body).await,
            "/api/transfer" => messages::write::<messages::Transfer>(daemon, body).await,
            "/api/share" => api::share(daemon, uploads, body, paired).await,
            "/api/discard" => api::discard(uploads, body, paired),
            "/api/unlock" => owners.unlock(daemon, body, paired).await,
            "/api/lock" => owners.lock(daemon, body, paired),
            "/api/pin" => owners.set_pin(daemon, body, paired).await,
            "/api/remove" => owners.with_password::<owner::Remove>(daemon, body).await,
            "/api/pairing" => owners.pair(daemon, body).await,
            "/api/revoke" => owners.forward::<owner::Revoke>(daemon, body).await,
            "/api/page" => owners.forward::<owner::SetPage>(daemon, body).await,
            "/api/nets" => owners.change_nets(daemon, body).await,
            "/api/space" => owners.forward::<owner::SetSpace>(daemon, body).await,
            "/api/limits" => owners.forward::<owner::SetLimits>(daemon, body).await,
            "/api/invite" => people::invite(owners, daemon, body).await,
            "/api/uninvite" => {
                owners
                    .forward::<people::CancelInvitation>(daemon, body)
                    .await
            }
            "/api/name" => owners.forward::<people::NameHuman>(daemon, body).await,
            "/api/exclude" => {
                owners
                    .with_password::<people::RemoveHuman>(daemon, body)
                    .await
            }
            "/api/dialog" => roles::answer_dialog(owners, daemon, body).await,
            "/api/read" => api::forward::<roles::MarkRead>(daemon, body).await,
            "/api/work" => roles::work(daemon, body).await,
            "/api/about" => roles::machine(daemon, body).await,
            "/api/block" => roles::block(daemon, body).await,
            "/api/wait" => api::forward::<roles::Wait>(daemon, body).await,
            "/api/claude" => owners.forward::<roles::AddClaude>(daemon, body).await,
            "/api/start" => owners.forward::<roles::Start>(daemon, body).await,
            "/api/allow" => owners.forward::<roles::AllowStart>(daemon, body).await,
            "/api/role" => owners.forward::<roles::AskRole>(daemon, body).await,
            "/api/answer" => roles::answer_role(owners, daemon, body).await,
            "/api/cancel" => owners.forward::<roles::CancelRole>(daemon, body).await,
            "/api/order" => owners.forward::<roles::SetOrder>(daemon, body).await,
            _ => Err(WebError::NotOffered),
        }
    }

    /// The cookie of a paired phone. A wrong one counts as a failed attempt; a
    /// missing one is just a phone that is not paired yet.
    fn cookie(&self, from: IpAddr, parts: &Parts) -> Result<String, WebError> {
        let token = self.gate.token(parts).ok_or(WebError::NotPaired)?;
        if self.phones.authenticate(token).is_some() {
            return Ok(token.to_owned());
        }
        self.attempts.check(from)?;
        self.attempts.failed(from);
        Err(WebError::NotPaired)
    }

    async fn pair(
        &self,
        (from, scheme): (IpAddr, Scheme),
        body: &[u8],
    ) -> Result<Response, WebError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Pair {
            code: String,
            name: Label,
        }
        let Pair { code, name } = api::parse(body)?;
        // Another machine may have made it.
        let code = self.codes.redeem(&code).is_err().then_some(code);
        let (book, phones) = (self.book.clone(), self.phones.clone());
        let paired = passes::pair(book, phones, code, name).await;
        let (name, token) = paired.inspect_err(|error| self.note(from, error))?;
        self.welcome(name, scheme, Some(&token))
    }

    async fn enter(
        &self,
        (from, scheme): (IpAddr, Scheme),
        body: &[u8],
        had: Option<Paired>,
    ) -> Result<Response, WebError> {
        let (book, phones) = (self.book.clone(), self.phones.clone());
        let entered = passes::enter(book, phones, body, had).await;
        let (name, token) = entered.inspect_err(|error| self.note(from, error))?;
        self.welcome(name, scheme, token.as_deref())
    }

    /// Counts a wrong guess.
    fn note(&self, from: IpAddr, error: &WebError) {
        if matches!(error, WebError::BadCode | WebError::BadPass) {
            self.attempts.failed(from);
        }
    }

    fn welcome(
        &self,
        name: Label,
        scheme: Scheme,
        token: Option<&str>,
    ) -> Result<Response, WebError> {
        #[derive(Serialize)]
        struct Welcome {
            name: Label,
        }
        let mut response = respond::json(&Welcome { name })?;
        if let Some(token) = token {
            self.add_cookies(&mut response, &[self.gate.set_cookie(scheme, token)]);
        }
        Ok(response)
    }

    fn add_cookies(&self, response: &mut Response, cookies: &[String]) {
        for cookie in cookies {
            if let Ok(value) = HeaderValue::from_str(cookie) {
                response.headers_mut().append(SET_COOKIE, value);
            }
        }
    }
}

/// Splits `/api/<room>/status` into the room's ID and `/api/status`. The
/// ID is in the path because live updates, pictures and downloads cannot send
/// headers. The daemon checks whether this machine is in that room.
fn room_of(path: &str) -> (Option<String>, String) {
    let is_id = |text: &str| {
        let digit = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        text.len() == 32 && text.bytes().all(digit)
    };
    let split = path
        .strip_prefix("/api/")
        .and_then(|rest| rest.split_once('/'));
    match split {
        Some((id, rest)) if is_id(id) => (Some(id.into()), format!("/api/{rest}")),
        _ => (None, path.into()),
    }
}

/// Checked before the body is read.
fn is_known(path: &str) -> bool {
    const CHANGES: &[&str] = &[
        "decide", "policy", "machine", "dismiss", "send", "share", "upload", "discard", "unlock",
        "lock", "pin", "remove", "pairing", "revoke", "page", "limits", "space", "nets", "lead",
        "restart", "update", "popups", "paste", "sending", "invite", "uninvite", "name", "exclude",
        "accept", "dialog", "read", "work", "block", "about", "wait", "claude", "start", "allow",
        "role", "answer", "cancel", "order", "passes", "create", "join", "find", "leave",
        "password", "key", "takeback", "again", "tell", "transfer", "template",
    ];
    let Some(name) = path.strip_prefix("/api/") else {
        return false;
    };
    let group = name.strip_prefix("asks/");
    group.map_or(CHANGES.contains(&name), |group| {
        asks::GROUPS.contains(&group)
    })
}

pub(crate) async fn read(body: Incoming, limit: usize) -> Result<Vec<u8>, WebError> {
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
