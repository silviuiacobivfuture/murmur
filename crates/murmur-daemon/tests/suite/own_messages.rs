//! The Human takes back what they wrote, writes it again, and stops files on their way.

use murmur_proto::{
    Activity, Attachment, Delivery, EntryId, Event, Item, MessageAsk, Reply, Request, Sender, Sent,
    TransferAsk,
};

use crate::common::{Machine, items, pair, thief::Thief};

const PIN: &str = "2468";

fn write(text: &str) -> Request {
    Request::Send {
        from: Sender::User,
        to: "one@beta".parse().unwrap(),
        text: text.into(),
        files: Vec::new(),
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: true,
    }
}

fn sent(reply: Reply) -> Sent {
    match reply {
        Reply::Sent { messages } => messages.into_iter().next().unwrap(),
        other => panic!("unexpected {other:?}"),
    }
}

fn take_back(id: EntryId) -> Request {
    Request::Messages(MessageAsk::TakeBack { messages: vec![id] })
}

fn again(id: EntryId, text: Option<&str>) -> Request {
    Request::Messages(MessageAsk::Again {
        messages: vec![id],
        text: text.map(Into::into),
    })
}

async fn shown(machine: &Machine, id: EntryId) -> Item {
    let history = Request::History {
        before: None,
        limit: 50,
        with: None,
    };
    let all = items(machine.ask(history).await.unwrap());
    all.into_iter().find(|item| item.id == id).unwrap()
}

fn texts(items: &[Item]) -> Vec<&str> {
    let words = items.iter().filter_map(|item| match &item.event {
        Event::Message(message) => Some(message.text.as_str()),
        _ => None,
    });
    words.collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_waits_is_taken_back_and_written_again() {
    let (a, mut b) = pair().await;
    b.enable("s1", "One").await;
    a.until("the agent", |status| {
        status
            .machines
            .iter()
            .any(|m| !m.agents.is_empty() && m.name.as_str() == "beta")
    })
    .await;
    // It waits, because its machine is away.
    b.stop().await;
    a.until("beta away", |status| {
        status.machines.iter().any(|m| !m.online)
    })
    .await;
    let first = sent(a.ask(write("first")).await.unwrap());
    let second = sent(a.ask(write("second")).await.unwrap());
    let third = sent(a.ask(write("third")).await.unwrap());

    assert_eq!(a.ask(take_back(first.id)).await.unwrap(), Reply::Done);
    let taken = shown(&a, first.id).await;
    assert!(taken.taken_back, "{taken:?}");
    assert_eq!(a.code(take_back(first.id)).await, "message.arrived");
    let changed = sent(a.ask(again(second.id, Some("better"))).await.unwrap());
    assert!(shown(&a, second.id).await.taken_back);

    // Whoever has no PIN reads, but takes nothing back.
    a.set_pin(None, Some(PIN)).await;
    assert_eq!(a.code(take_back(third.id)).await, "control.locked");
    assert_eq!(a.code(again(first.id, None)).await, "control.locked");
    let mut human = a.unlocked(PIN).await;
    let last = sent(human.request(&again(first.id, None)).await.unwrap());

    b.resume().await;
    let mut got = Vec::new();
    for _ in 0..500 {
        got.extend(b.receive("s1").await);
        if got.len() >= 3 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(texts(&got), ["third", "better", "first"]);
    for id in [third.id, changed.id, last.id] {
        for _ in 0..500 {
            if shown(&a, id).await.state == Some(Delivery::Delivered) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(shown(&a, id).await.state, Some(Delivery::Delivered));
    }
    let late = human.request(&take_back(third.id)).await.unwrap_err();
    assert!(late.to_string().contains("already"), "{late}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_hangs_is_stopped_and_can_be_fetched_again() {
    let (mut a, b) = pair().await;
    let mut thief = Thief::takes(&mut a, &b).await;
    let file = Attachment {
        hash: [9; 32],
        name: "large.bin".into(),
        size: 5_000_000,
        media_type: "application/octet-stream".into(),
    };
    thief.writes(&a, &b, &[Event::ClipFiles(vec![file])]).await;
    let _open = thief.hangs_with_file().await;
    let status = b
        .until("the transfer", |status| !status.transfers.is_empty())
        .await;
    let id = status.transfers[0].id;
    let mut news = b.client().await;
    news.request(&Request::Subscribe).await.unwrap();
    let stop = Request::Transfers(TransferAsk::Cancel { id });
    assert_eq!(b.ask(stop.clone()).await.unwrap(), Reply::Done);
    b.until("the end", |status| status.transfers.is_empty())
        .await;
    assert_eq!(b.code(stop).await, "file.transfer_over");

    let again = Request::Transfers(TransferAsk::Again { id });
    assert_eq!(b.ask(again).await.unwrap(), Reply::Done);
    let more = thief.hangs_with_file().await;
    b.until("a new transfer", |status| {
        status
            .transfers
            .iter()
            .any(|one| one.id != id && !one.failed)
    })
    .await;

    // The Human stopped the first one. The second one is cut, and says why.
    drop(more);
    let mut ends = Vec::new();
    while ends.len() < 2 {
        if let Reply::Activity(Activity::Moved(one)) = news.next().await.unwrap()
            && one.failed
        {
            ends.push(one);
        }
    }
    assert!(ends[0].cancelled && ends[0].why.is_none());
    assert!(!ends[1].cancelled && ends[1].done > 0);
    assert_eq!(ends[1].why.as_ref().unwrap().code, "net.lost");
}
