//! One request and its answer, with the limits, the waiting and the attempts.

use std::{io::Read, sync::Arc, time::Duration};

use serde::de::DeserializeOwned;
use serde_json::Value;
use ureq::{
    Agent, Body, Error, Timeout,
    http::{HeaderMap, Request, Response},
    tls::RootCerts,
};

use crate::{Address, ApiKey, Limits, PlaneError, address::without_login, meter::Meter, net, text};

/// How often something is read before it is given up.
const ATTEMPTS: u32 = 3;

pub(crate) struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
    /// Where a redirect leads.
    to: Option<String>,
}

/// Why there is no answer.
struct Lost {
    /// The request may have reached the server.
    sent: bool,
    error: PlaneError,
}

#[derive(Debug)]
pub(crate) struct Http {
    agent: Agent,
    pub address: Address,
    key: ApiKey,
    pub(crate) meter: Arc<Meter>,
    pub limits: Limits,
}

/// A change: `None` as the body for deleting.
pub(crate) struct Write<'a> {
    pub method: &'static str,
    pub path: String,
    pub body: Option<&'a Value>,
    /// Ends the sentence "it is not known whether Plane ...".
    pub what: &'static str,
}

impl Http {
    pub fn new(address: Address, key: ApiKey, roots: RootCerts, limits: Limits) -> Self {
        Self {
            agent: net::agent(address.is_secure(), roots, &limits),
            meter: Meter::of(&key),
            address,
            key,
            limits,
        }
    }

    /// Reads something. This can be repeated without harm.
    pub fn get(&self, path: &str) -> Result<Answer, PlaneError> {
        self.read(path, true)
    }

    /// Reads something that is open to everybody, without showing the key.
    pub fn get_open(&self, path: &str) -> Result<Answer, PlaneError> {
        self.read(path, false)
    }

    pub fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        what: &'static str,
    ) -> Result<T, PlaneError> {
        let answer = self.get(path)?;
        self.json(&self.good(answer, what)?)
    }

    fn read(&self, path: &str, with_key: bool) -> Result<Answer, PlaneError> {
        let mut patience = self.limits.patience;
        let mut pause = self.limits.pause;
        let mut attempt = 1;
        loop {
            let error = match self.exchange("GET", path, None, with_key, &mut patience) {
                Ok(answer) if answer.status < 500 => return Ok(answer),
                Ok(answer) => PlaneError::Server {
                    status: answer.status,
                },
                Err(lost) => lost.error,
            };
            if attempt >= ATTEMPTS || !error.is_temporary() || is_limit(&error) {
                return Err(error);
            }
            attempt += 1;
            std::thread::sleep(pause);
            pause *= 2;
        }
    }

    /// Changes something. It is sent again only if it surely never arrived.
    pub fn write(&self, write: &Write<'_>) -> Result<Answer, PlaneError> {
        let mut patience = self.limits.patience;
        let mut pause = self.limits.pause;
        let mut attempt = 1;
        loop {
            match self.exchange(write.method, &write.path, write.body, true, &mut patience) {
                // A proxy or Plane itself can fail after the change was made.
                Ok(answer) if answer.status >= 500 => return Err(PlaneError::Unsure(write.what)),
                Ok(answer) => return Ok(answer),
                Err(lost) if lost.sent => return Err(PlaneError::Unsure(write.what)),
                Err(Lost { error, .. }) => {
                    if attempt >= ATTEMPTS || !error.is_temporary() || is_limit(&error) {
                        return Err(error);
                    }
                }
            }
            attempt += 1;
            std::thread::sleep(pause);
            pause *= 2;
        }
    }

    /// Sends until the server does not refuse it for too many requests: a refused
    /// one had no effect.
    fn exchange(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        with_key: bool,
        patience: &mut Duration,
    ) -> Result<Answer, Lost> {
        let unsent = |error| Lost { sent: false, error };
        loop {
            if with_key {
                self.meter
                    .enter(self.limits.per_minute, patience)
                    .map_err(unsent)?;
            }
            let response = self.send(method, path, body, with_key)?;
            if response.status() != 429 {
                if with_key && number(response.headers(), "x-ratelimit-remaining") == Some(0) {
                    self.meter.empty();
                }
                return self.receive(response);
            }
            let seconds = number(response.headers(), "retry-after");
            if !with_key {
                let seconds = seconds.unwrap_or(60);
                return Err(unsent(PlaneError::RateLimit { seconds }));
            }
            self.meter.refused(seconds.map(Duration::from_secs));
        }
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        with_key: bool,
    ) -> Result<Response<Body>, Lost> {
        let mut request = Request::builder()
            .method(method)
            .uri(self.address.url(path))
            .header("accept", "application/json");
        if with_key {
            request = request.header("x-api-key", self.key.secret());
        }
        let outcome = match body {
            Some(body) => request
                .header("content-type", "application/json")
                .body(body.to_string())
                .map(|request| self.agent.run(request)),
            None => request.body(()).map(|request| self.agent.run(request)),
        };
        match outcome {
            Ok(Ok(response)) => Ok(response),
            Ok(Err(error)) => Err(Lost {
                sent: may_have_arrived(&error),
                error: self.explain(error),
            }),
            Err(_) => Err(Lost {
                sent: false,
                error: PlaneError::Input("it does not fit into a request"),
            }),
        }
    }

    fn receive(&self, response: Response<Body>) -> Result<Answer, Lost> {
        let lost = |error| Lost { sent: true, error };
        let status = response.status().as_u16();
        let to = response.headers().get("location").map(|value| {
            let address = String::from_utf8_lossy(value.as_bytes()).into_owned();
            let address = without_login(address.split(['?', '#']).next().unwrap_or_default());
            self.foreign(&address)
        });
        let limit = self.limits.bytes;
        let mut bytes = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| lost(self.explain(Error::from(error))))?;
        if bytes.len() > limit {
            return Err(lost(PlaneError::TooLarge { limit }));
        }
        Ok(Answer {
            status,
            body: bytes,
            to,
        })
    }

    /// Text from outside that goes into an error.
    fn foreign(&self, text: &str) -> String {
        text::line(&self.key.hide(text), 300)
    }

    fn explain(&self, error: Error) -> PlaneError {
        let address = self.address.to_string();
        if let Error::Other(inner) = &error
            && inner.is::<net::Public>()
        {
            return PlaneError::Insecure(address);
        }
        if matches!(error, Error::Timeout(_)) {
            return PlaneError::Timeout { address };
        }
        let reason = match &error {
            Error::HostNotFound => "there is no server with this name".to_owned(),
            other => self.foreign(&other.to_string()),
        };
        if is_certificate(&error) {
            return PlaneError::Certificate { address, reason };
        }
        PlaneError::Unreachable { address, reason }
    }

    /// Turns an answer that is not a success into an error.
    pub fn good(&self, answer: Answer, what: &'static str) -> Result<Answer, PlaneError> {
        let reason = || match self.reason(&answer.body) {
            reason if reason.is_empty() => format!("status {}, without a reason", answer.status),
            reason => reason,
        };
        Err(match answer.status {
            200..=299 => return Ok(answer),
            300..=399 => PlaneError::Redirect {
                address: self.address.to_string(),
                to: answer.to.unwrap_or_else(|| "nowhere".into()),
            },
            401 => PlaneError::WrongKey,
            // Plane 1 answers 403 to a wrong key as well.
            403 if reason().contains("API token is not valid") => PlaneError::WrongKey,
            403 => PlaneError::Forbidden { reason: reason() },
            404 => PlaneError::NotFound(what),
            500..=599 => PlaneError::Server {
                status: answer.status,
            },
            _ => PlaneError::Rejected { reason: reason() },
        })
    }

    pub fn json<T: DeserializeOwned>(&self, answer: &Answer) -> Result<T, PlaneError> {
        serde_json::from_slice(&answer.body).map_err(|error| PlaneError::Broken {
            reason: self.foreign(&error.to_string()),
        })
    }

    /// What Plane says about a refused request. It has several forms: an object with
    /// `error` or `detail`, one with a list for each field, or only a list.
    fn reason(&self, body: &[u8]) -> String {
        fn collect(value: &Value, name: &str, depth: u8, out: &mut Vec<String>) {
            match value {
                Value::String(text) if name.is_empty() => out.push(text.clone()),
                Value::String(text) => out.push(format!("{name}: {text}")),
                Value::Array(all) if depth > 0 => {
                    all.iter()
                        .for_each(|one| collect(one, name, depth - 1, out));
                }
                Value::Object(all) if depth > 0 => {
                    for (key, one) in all {
                        let plain = ["error", "detail", "message", "non_field_errors"];
                        let name = if plain.contains(&key.as_str()) {
                            ""
                        } else {
                            key
                        };
                        collect(one, name, depth - 1, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        if let Ok(value) = serde_json::from_slice(body) {
            collect(&value, "", 4, &mut out);
        }
        self.foreign(&out.join("; "))
    }
}

fn is_limit(error: &PlaneError) -> bool {
    matches!(error, PlaneError::RateLimit { .. })
}

fn number(headers: &HeaderMap, name: &str) -> Option<u64> {
    headers.get(name)?.to_str().ok()?.trim().parse().ok()
}

fn is_certificate(error: &Error) -> bool {
    let tls = match error {
        Error::Rustls(error) => Some(error),
        Error::Io(error) => error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<rustls::Error>()),
        Error::Tls(_) => return true,
        _ => None,
    };
    matches!(
        tls,
        Some(rustls::Error::InvalidCertificate(_) | rustls::Error::NoCertificatesPresented)
    )
}

/// Only what fails before the connection stands has surely not arrived.
fn may_have_arrived(error: &Error) -> bool {
    use std::io::ErrorKind::{
        AddrNotAvailable, ConnectionRefused, HostUnreachable, NetworkUnreachable,
    };
    let unsent = match error {
        Error::HostNotFound
        | Error::ConnectionFailed
        | Error::BadUri(_)
        | Error::Http(_)
        | Error::Other(_)
        | Error::ConnectProxyFailed(_)
        | Error::Timeout(Timeout::Resolve | Timeout::Connect) => true,
        Error::Io(error) => matches!(
            error.kind(),
            ConnectionRefused | HostUnreachable | NetworkUnreachable | AddrNotAvailable
        ),
        _ => false,
    };
    !unsent && !is_certificate(error)
}
