//! Downloads with size limits, over HTTPS. A folder or a server on this
//! machine is accepted too, which is what the tests use.

use std::{
    fs::File,
    io::{self, Read, Write},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use aws_lc_rs::digest;
use ureq::{
    Agent,
    http::{Uri, header::LOCATION},
    tls::{RootCerts, TlsConfig},
};

use crate::{UpdateError, error::clean};

/// GitHub uses one or two.
const REDIRECTS: usize = 5;

enum Address {
    Web { uri: Uri, secure: bool },
    File(PathBuf),
}

fn parse(address: &str) -> Result<Address, UpdateError> {
    let refuse = || UpdateError::InsecureAddress(clean(address));
    if let Some(path) = address.strip_prefix("file://") {
        let path = if cfg!(windows) {
            path.trim_start_matches('/')
        } else {
            path
        };
        return Ok(Address::File(path.into()));
    }
    let uri: Uri = address.parse().map_err(|_| refuse())?;
    let host = uri.host().unwrap_or_default();
    // The Human name in an address only serves to disguise the real host.
    if host.is_empty() || uri.authority().is_some_and(|a| a.as_str().contains('@')) {
        return Err(refuse());
    }
    let secure = match uri.scheme_str() {
        Some("https") => true,
        Some("http") if matches!(host, "127.0.0.1" | "[::1]" | "localhost") => false,
        _ => return Err(refuse()),
    };
    Ok(Address::Web { uri, secure })
}

/// Where a redirect leads. It may never leave HTTPS or reach a local file.
fn follow(from: &Uri, secure: bool, location: &str) -> Result<Address, UpdateError> {
    let full = match (location.starts_with('/'), from.authority()) {
        (true, Some(host)) if !location.starts_with("//") => {
            format!(
                "{}://{host}{location}",
                if secure { "https" } else { "http" }
            )
        }
        _ => location.to_owned(),
    };
    match parse(&full)? {
        Address::Web { uri, secure: next } if next || !secure => {
            Ok(Address::Web { uri, secure: next })
        }
        _ => Err(UpdateError::InsecureAddress(clean(&full))),
    }
}

fn agent(secure: bool) -> Agent {
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    let mut config = Agent::config_builder()
        .tls_config(tls)
        .user_agent("murmur-update")
        .http_status_as_error(false)
        // They are followed here, where each address is checked.
        .max_redirects(0)
        .timeout_resolve(Some(Duration::from_secs(15)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(15 * 60)));
    if !secure {
        config = config.proxy(None);
    }
    config.build().new_agent()
}

struct Body {
    reader: Box<dyn Read>,
    length: Option<u64>,
}

/// `None` when the server says that there is no such file.
fn open(address: &str, file: &str) -> Result<Option<Body>, UpdateError> {
    let failed = |reason: String| UpdateError::Download {
        file: file.to_owned(),
        reason,
    };
    let mut address = parse(address)?;
    for _ in 0..=REDIRECTS {
        let (uri, secure) = match address {
            Address::File(path) => {
                return match File::open(&path) {
                    Ok(source) => Ok(Some(Body {
                        length: source.metadata().ok().map(|data| data.len()),
                        reader: Box::new(source),
                    })),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                    Err(error) => Err(failed(error.to_string())),
                };
            }
            Address::Web { uri, secure } => (uri, secure),
        };
        let response = agent(secure)
            .get(uri.clone())
            .call()
            .map_err(|error| failed(error.to_string()))?;
        let status = response.status();
        if status.is_redirection() {
            let location = response
                .headers()
                .get(LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| failed("the server redirected to nowhere".into()))?;
            address = follow(&uri, secure, location)?;
            continue;
        }
        return match status.as_u16() {
            200 => {
                let body = response.into_body();
                Ok(Some(Body {
                    length: body.content_length(),
                    reader: Box::new(body.into_reader()),
                }))
            }
            404 => Ok(None),
            code => Err(failed(format!("the server answered with status {code}"))),
        };
    }
    Err(failed("the server redirected too many times".into()))
}

/// Copies at most `limit` bytes to `sink` and returns their SHA-256 checksum.
/// `progress` receives the bytes so far and, if known, the total.
fn copy(
    address: &str,
    file: &str,
    limit: u64,
    mut sink: impl FnMut(&[u8]) -> Result<(), UpdateError>,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<Option<digest::Digest>, UpdateError> {
    let Some(mut body) = open(address, file)? else {
        return Ok(None);
    };
    let too_large = || UpdateError::TooLarge {
        file: file.to_owned(),
        limit,
    };
    // Servers can leave out the length or lie, so the bytes are counted too.
    if body.length.is_some_and(|length| length > limit) {
        return Err(too_large());
    }
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut buffer = vec![0; 64 * 1024];
    let mut done = 0;
    loop {
        let count = match body.reader.read(&mut buffer) {
            Ok(0) => return Ok(Some(hash.finish())),
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return Err(UpdateError::Download {
                    file: file.to_owned(),
                    reason: error.to_string(),
                });
            }
        };
        done += count as u64;
        if done > limit {
            return Err(too_large());
        }
        let part = buffer.get(..count).unwrap_or_default();
        hash.update(part);
        sink(part)?;
        progress(done, body.length);
    }
}

pub(crate) fn text(address: &str, file: &str, limit: u64) -> Result<Option<Vec<u8>>, UpdateError> {
    let mut bytes = Vec::new();
    let sink = |part: &[u8]| {
        bytes.extend_from_slice(part);
        Ok(())
    };
    Ok(copy(address, file, limit, sink, |_, _| ())?.map(|_| bytes))
}

pub(crate) fn save(
    address: &str,
    file: &str,
    limit: u64,
    to: &std::path::Path,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<Option<digest::Digest>, UpdateError> {
    let mut output = File::create_new(to).map_err(|error| UpdateError::file(to, &error))?;
    let sink = |part: &[u8]| {
        output
            .write_all(part)
            .map_err(|error| UpdateError::file(to, &error))
    };
    copy(address, file, limit, sink, progress)
}

/// Fails early when the base address could never be used.
pub(crate) fn check_address(address: &str) -> Result<(), UpdateError> {
    parse(address).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_and_this_machine_are_accepted() {
        for good in [
            "https://github.com/a/murmur/releases",
            "http://127.0.0.1:80/x",
            "http://[::1]:80/x",
            "file:///tmp/x",
        ] {
            assert!(parse(good).is_ok(), "{good}");
        }
        for bad in [
            "http://github.com/x",
            "http://127.0.0.1.example.com/",
            "http://127.0.0.1@example.com/",
            "https://github.com@example.com/",
            "ftp://github.com/x",
            "github.com/x",
            "",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn redirects_never_lose_https() {
        let from: Uri = "https://github.com/a".parse().unwrap();
        assert!(follow(&from, true, "https://objects.example/x").is_ok());
        assert!(follow(&from, true, "/other").is_ok());
        for bad in [
            "http://localhost/x",
            "http://a.b/x",
            "file:///etc/passwd",
            "//a.b/x",
        ] {
            assert!(follow(&from, true, bad).is_err(), "{bad}");
        }
        let local: Uri = "http://127.0.0.1/a".parse().unwrap();
        assert!(follow(&local, false, "file:///etc/passwd").is_err());
        assert!(follow(&local, false, "http://a.b/x").is_err());
    }

    /// Fetches a small crate, to try the system's certificates for real.
    #[test]
    #[ignore = "needs the internet"]
    fn https_works() {
        let address = "https://static.crates.io/crates/semver/semver-1.0.28.crate";
        let bytes = text(address, "semver", 1024 * 1024).unwrap().unwrap();
        assert!(bytes.starts_with(&[0x1f, 0x8b]));
    }
}
