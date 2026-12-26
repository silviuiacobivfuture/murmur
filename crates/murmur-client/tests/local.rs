#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::panic)]

use std::{fs, os::unix::fs::PermissionsExt};

use murmur_client::{Client, ClientError, Lines, Listener};
use murmur_proto::{Failure, Reply, Request};
use tokio::io::AsyncWriteExt;

#[tokio::test]
async fn requests_get_replies_and_failures_become_errors() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("run/daemon.sock");
    let mut listener = Listener::bind(&path).await.unwrap();
    let failure = Failure {
        code: "x.y".into(),
        message: "it failed".into(),
        why: "a\nb".into(),
        fix: "c".into(),
    };
    let refusal = failure.clone();
    let server = async {
        let mut lines = Lines::new(listener.accept().await.unwrap());
        assert_eq!(lines.read().await.unwrap(), Some(Request::Status));
        lines.write(&Reply::Done).await.unwrap();
        lines.read::<Request>().await.unwrap();
        lines.write(&Reply::Failed(refusal)).await.unwrap();
        assert_eq!(lines.read::<Request>().await.unwrap(), None);
    };
    let client = async {
        let mut client = Client::connect(&path).await.unwrap();
        assert_eq!(client.request(&Request::Status).await, Ok(Reply::Done));
        let refused = client.request(&Request::Leave).await.unwrap_err();
        assert_eq!(refused.failure(), failure);
    };
    tokio::join!(server, client);
}

#[tokio::test]
async fn the_socket_is_private_and_recovers_from_a_crash() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("daemon.sock");
    let missing = Client::connect(&path).await.err();
    assert_eq!(missing, Some(ClientError::NotRunning));

    // A socket file nobody listens on, as left by a crash.
    drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
    let stale = Client::connect(&path).await.err();
    assert_eq!(stale, Some(ClientError::NotRunning));
    let _running = Listener::bind(&path).await.unwrap();
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(Listener::bind(&path).await.is_err());
    assert!(Client::connect(&path).await.is_ok());
}

#[tokio::test]
async fn garbage_and_cut_off_lines_are_errors() {
    for bytes in [&b"not json\n"[..], b"{\"request\":\"status\"}"] {
        let (mut a, b) = tokio::io::duplex(64);
        a.write_all(bytes).await.unwrap();
        drop(a);
        let result = Lines::new(b).read::<Request>().await;
        assert_eq!(result, Err(ClientError::Malformed));
    }
}

#[tokio::test]
async fn a_connection_that_ends_at_once_is_no_strange_error() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("daemon.sock");
    let mut listener = Listener::bind(&path).await.unwrap();
    let server = tokio::spawn(async move {
        loop {
            drop(listener.accept().await.unwrap());
        }
    });
    for _ in 0..200 {
        let result = murmur_client::connect(&path).await.map(drop);
        let is_fine = matches!(result, Ok(()) | Err(ClientError::Disconnected));
        assert!(is_fine, "{result:?}");
    }
    server.abort();
}
