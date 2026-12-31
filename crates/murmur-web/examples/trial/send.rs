//! Hands notifications to the push services.

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig},
};

use crate::{
    Fallible,
    push::{Subscription, authorization, encrypt, is_push_service},
    record::{Record, printable},
};

const TEXT: &str = "murmur trial: it works";
const PATIENCE: Duration = Duration::from_secs(15);

/// Says for each phone how it went.
pub fn to_all(record: &Record) {
    let all = record.subscriptions();
    if all.is_empty() {
        println!("No phone has turned on notifications yet.");
        return;
    }
    let agent = agent(RootCerts::PlatformVerifier);
    for (who, subscription) in all {
        let who = record.name(&who);
        if !is_push_service(&subscription.endpoint) {
            println!("{who}: not sent, because its address is not that of a push service");
            continue;
        }
        match to_one(&agent, record, &subscription) {
            Ok((id, status)) => println!("{who}: notification {id} was accepted ({status})"),
            Err(error) => println!("{who}: not sent: {error}"),
        }
    }
}

pub fn agent(roots: RootCerts) -> Agent {
    let tls = TlsConfig::builder()
        .root_certs(roots)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .user_agent("murmur-trial")
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_global(Some(PATIENCE))
        .build()
        .new_agent()
}

/// Returns the number of the notification, and what the service answered.
pub fn to_one(agent: &Agent, record: &Record, to: &Subscription) -> Fallible<(u64, u16)> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
    let id = u64::try_from(now.as_millis())?;
    let key = STANDARD.decode(&record.trial.push_key)?;
    let text = json!({"title": "murmur", "body": TEXT, "id": id}).to_string();
    let mut answer = agent
        .post(&to.endpoint)
        .header(
            "Authorization",
            authorization(&key, &to.endpoint, now.as_secs())?,
        )
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .header("TTL", "3600")
        .header("Urgency", "high")
        .send(&encrypt(&to.keys, text.as_bytes())?)?;
    let status = answer.status();
    if status.is_success() {
        return Ok((id, status.as_u16()));
    }
    let said = answer.body_mut().with_config().limit(2000).read_to_string();
    let said = printable(&said.unwrap_or_default(), 300);
    Err(format!("the push service answered {status} {said}").into())
}
