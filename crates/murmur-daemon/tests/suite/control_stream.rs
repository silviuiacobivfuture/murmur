//! A key of murmur that arrived at alpha while Moonlight showed beta there. Who must not use
//! this: a machine of another Human, an agent, and a program that asks beta itself.

use std::sync::{Arc, Mutex};

use murmur_proto::*;

use super::{
    control::{beta, code, control},
    humans::office,
    login::at,
    ssh::with_pin,
};
use crate::common::{thief::Thief, *};

fn of(name: &str) -> StreamOf {
    StreamOf {
        names: vec![name.into()],
        addresses: Vec::new(),
    }
}

fn key(of: StreamOf) -> Request {
    let act = KeyAct::Paste;
    Request::Control(ControlAsk::Press { act, of })
}

fn pressed(asked: &Mutex<Vec<LocalAsk>>) -> usize {
    let is_key = |ask: &&LocalAsk| matches!(ask, LocalAsk::InStream { act: Some(_) });
    asked.lock().unwrap().iter().filter(is_key).count()
}

/// Stands in for the program of beta, which sees a stream as long as `seen` is there.
fn streamed(seen: &Arc<Mutex<bool>>) -> (murmur_daemon::Program, Arc<Mutex<Vec<LocalAsk>>>) {
    let asked = Arc::<Mutex<Vec<LocalAsk>>>::default();
    let (notes, seen) = (asked.clone(), seen.clone());
    let program = move |ask: LocalAsk| {
        let answer = match &ask {
            LocalAsk::InStream { .. } if !*seen.lock().unwrap() => Err(Failure {
                code: "stream.none".into(),
                message: "m".into(),
                why: "w".into(),
                fix: "f".into(),
            }),
            LocalAsk::InStream { act } => Ok(LocalReply {
                pressed: act.map(|_| Pressed {
                    found: "1 file".into(),
                    ..Pressed::default()
                }),
                ..LocalReply::default()
            }),
            _ => Ok(LocalReply::default()),
        };
        notes.lock().unwrap().push(ask);
        let answer: std::pin::Pin<Box<dyn Future<Output = _> + Send>> =
            Box::pin(async move { answer });
        answer
    };
    (Arc::new(program), asked)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_machine_in_the_stream_does_what_the_key_does() {
    // It needs no yes and no PIN, as the key itself.
    let (a, mut b) = with_pin().await;
    let seen = Arc::new(Mutex::new(true));
    let (stand_in, asked) = streamed(&seen);
    b.stop().await;
    b.program = Some(stand_in);
    b.resume().await;
    a.until("beta is back", all_online(2)).await;
    let mut client = a.client().await;
    let reply = control(&mut client, key(of("BETA.local"))).await;
    let done = Pressed {
        found: "1 file".into(),
        ..Pressed::default()
    };
    let machine = beta();
    assert_eq!(reply, ControlReply::Pressed { machine, done });
    assert_eq!(pressed(&asked), 1);

    // Another computer, and an address that every computer has.
    for other in ["shop", "beta2", "localhost"] {
        assert_eq!(code(&mut client, key(of(other))).await, "stream.not_found");
    }
    let everywhere = StreamOf {
        names: Vec::new(),
        addresses: vec!["127.0.0.1".parse().unwrap(), "::1".parse().unwrap()],
    };
    assert_eq!(code(&mut client, key(everywhere)).await, "stream.not_found");
    let nothing = code(&mut client, key(StreamOf::default())).await;
    assert_eq!(nothing, "control.not_offered");
    // Nobody looks at beta any more.
    *seen.lock().unwrap() = false;
    assert_eq!(code(&mut client, key(of("beta"))).await, "stream.none");
    assert_eq!(pressed(&asked), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_cannot_press_without_a_stream_or_without_end() {
    let (mut a, mut b) = with_pin().await;
    let seen = Arc::new(Mutex::new(false));
    let (stand_in, asked) = streamed(&seen);
    b.stop().await;
    b.program = Some(stand_in);
    b.resume().await;
    a.until("beta is back", all_online(2)).await;
    let thief = Thief::takes(&mut a, &b).await;
    let press = |name: &str| {
        let act = KeyAct::Paste;
        PeerAsked::Control(PeerControl::Press { act, of: of(name) })
    };
    let failed = |answer: PeerAnswer| match answer {
        PeerAnswer::Failed(failure) => failure.code,
        other => format!("{other:?}"),
    };
    // It skips the question whether beta is the one, and that does not help.
    assert_eq!(failed(thief.ask(&press("beta"), None).await), "stream.none");
    assert_eq!(
        failed(thief.ask(&press("alpha"), None).await),
        "stream.not_found"
    );
    // The form for the program is refused, with any proof.
    let act = Some(KeyAct::Paste);
    let errand = Errand {
        change: Request::Local(LocalAsk::InStream { act }),
        room: None,
        sure: true,
        sealed: Sealed::default(),
    };
    let errand = PeerAsked::Control(PeerControl::Do(Box::new(errand)));
    assert_eq!(
        failed(thief.ask(&errand, None).await),
        "control.not_offered"
    );
    *seen.lock().unwrap() = true;
    let mut last = String::new();
    for _ in 0..40 {
        last = failed(thief.ask(&press("beta"), None).await);
    }
    assert_eq!(last, "control.busy");
    assert!(pressed(&asked) <= 30);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_of_another_human_presses_nothing() {
    let (_a, b, mut c) = office().await;
    let guest = Thief::takes(&mut c, &b).await;
    let act = KeyAct::Copy;
    for ask in [
        PeerControl::Streams(of("beta")),
        PeerControl::Press {
            act,
            of: of("beta"),
        },
    ] {
        let answer = guest.ask(&PeerAsked::Control(ask), None).await;
        let PeerAnswer::Failed(failure) = answer else {
            panic!("unexpected {answer:?}");
        };
        assert_eq!(failure.code, "start.not_yours");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn no_client_asks_for_the_part_of_the_program_and_no_agent_presses() {
    let (a, mut b) = with_pin().await;
    let (stand_in, asked) = streamed(&Arc::new(Mutex::new(true)));
    b.stop().await;
    b.program = Some(stand_in);
    b.resume().await;
    a.until("beta is back", all_online(2)).await;
    let mut human = b.client().await;
    let act = Some(KeyAct::Paste);
    let request = Request::Local(LocalAsk::InStream { act });
    human.request(&request).await.unwrap_err();
    let mut agent = at(&a, murmur_client::place::Place::Agent).await;
    agent.request(&key(of("beta"))).await.unwrap_err();
    assert_eq!(pressed(&asked), 0);
}
