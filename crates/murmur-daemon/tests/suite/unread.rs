//! Messages that were handed out but never read. A client that ends in the middle is made by
//! hand here, on a socket that Windows does not have.
#![cfg(unix)]

use std::time::Duration;

use murmur_proto::{Event, Request, Sender};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    time::timeout,
};

use crate::common::{Addresses, Machine};
use crate::daemons::message;

/// The hook that asked for messages was killed before it read them.
#[tokio::test(flavor = "multi_thread")]
async fn messages_nobody_read_are_handed_out_again() {
    let a = Machine::start(&Addresses::default()).await;
    a.create("alpha").await;
    a.enable("sa", "One").await;
    let text = "do not lose this";
    let send = message(Sender::User, "one@alpha", text);
    a.ask(send).await.unwrap();
    for ask in [
        Request::Receive {
            claude_session: "sa".into(),
        },
        Request::Wait {
            claude_session: "sa".into(),
        },
    ] {
        let mut client = tokio::net::UnixStream::connect(a.socket()).await.unwrap();
        let line = serde_json::to_string(&ask).unwrap() + "\n";
        client.write_all(line.as_bytes()).await.unwrap();
        // The reply is there, but the client ends without confirming it.
        let reply = timeout(Duration::from_secs(5), client.readable()).await;
        reply.expect("the message was not handed out").unwrap();
        if matches!(ask, Request::Wait { .. }) {
            client
                .read_buf(&mut Vec::with_capacity(65536))
                .await
                .unwrap();
        }
        // On a busy machine it can stand still in between for any time.
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let received = async {
        loop {
            let items = a.receive("sa").await;
            if !items.is_empty() {
                return items;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let items = timeout(Duration::from_secs(5), received).await.unwrap();
    assert!(matches!(&items[0].event, Event::Message(m) if m.text == text));
    // This time they were read.
    assert!(a.receive("sa").await.is_empty());
}
