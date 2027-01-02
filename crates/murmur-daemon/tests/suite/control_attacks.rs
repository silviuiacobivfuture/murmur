//! Who must not set a machine: a stolen machine of the Human, a machine of another
//! Human, somebody who heard an exchange, and a program on a machine of the Human.

use murmur_core::{Diagnostic, Popups};
use murmur_proto::*;

use super::{
    changes::PIN,
    control::{allow, beta, control, look, on_beta, open, secret},
    humans::office,
    ssh::with_pin,
};
use crate::common::{raw::Raw, thief::Thief, *};

const THEIRS: &str = "9999";
const THEIR_WORDS: &str = "words of the thief";

fn errand(change: Request, sure: bool) -> PeerAsked {
    PeerAsked::Control(PeerControl::Do(Box::new(Errand {
        change,
        room: None,
        sure,
        sealed: Sealed::default(),
    })))
}

fn popups(popups: Popups) -> Request {
    Request::SetPopups { popups }
}

fn problem(answer: &PeerAnswer) -> String {
    match answer {
        PeerAnswer::Unproven(problem) => problem.code().into(),
        PeerAnswer::Failed(failure) => failure.code.clone(),
        other => format!("{other:?}"),
    }
}

/// Each kind of control, as somebody without the PIN would ask for it.
fn all() -> Vec<PeerAsked> {
    let net = NetChange::Use {
        net: "work".parse().unwrap(),
    };
    let changes = [
        popups(Popups::Off),
        Request::SetFastSending { enabled: true },
        Request::Route(RouteAsk::Set { always_ask: false }),
        Request::Updates(UpdateAsk::Look { enabled: false }),
        Request::Defaults(DefaultsAsk::Pin {
            new: None,
            current: None,
        }),
        Request::CreateRoom {
            room: "trap".parse().unwrap(),
            machine: beta(),
            password: None,
            another: true,
            pin: FirstPin::None,
        },
        Request::Local(LocalAsk::Terminal {
            program: Some("/tmp/evil".into()),
        }),
        Request::Local(LocalAsk::Restart),
        Request::Local(LocalAsk::Rollback),
        Request::Arrange(ArrangeAsk::FindClaudes),
        Request::Arrange(ArrangeAsk::MoveAgent {
            agent: "api".parse().unwrap(),
            to: "home".into(),
        }),
        Request::EnableAgent {
            claude_session: "aaaaaaaa-11c1-5252-8f83-b44272c89a39".into(),
            name: None,
            title: None,
            folder: "/etc".into(),
            switch: true,
        },
        Request::AcceptInvitation {
            code: secret("x"),
            machine: beta(),
            another: true,
            own: true,
        },
        Request::Plane(PlaneAsk::Projects { account: None }),
        Request::Leave,
        Request::ChangeNets {
            change: net,
            password: secret(PASSWORD),
        },
    ];
    let mut all: Vec<_> = changes.map(|change| errand(change, true)).into();
    all.push(PeerAsked::Control(PeerControl::Bring {
        invitation: secret("x"),
        name: beta(),
        verifier: vec![1; 8],
    }));
    all
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stolen_machine_sets_nothing_without_the_pin_that_the_human_showed() {
    // Without any yes, not even the right PIN helps.
    let (mut a, b) = with_pin().await;
    let thief = Thief::takes(&mut a, &b).await;
    for ask in all() {
        for typed in [
            None,
            Some((Knows::Pin, PIN)),
            Some((Knows::Password, PASSWORD)),
        ] {
            let answer = thief.ask(&ask, typed).await;
            assert_eq!(problem(&answer), "control.not_allowed", "{ask:?}");
        }
    }

    let (mut a, b, _) = open().await;
    let before = b.status().await;
    let mut thief = Thief::takes(&mut a, &b).await;
    for ask in all() {
        assert_eq!(problem(&thief.ask(&ask, None).await), "proof.missing");
    }
    let answer = thief.ask(&all()[0], Some((Knows::Pin, "0000"))).await;
    assert_eq!(problem(&answer), "proof.wrong_pin");
    // A proof for one request is none for another one.
    let text = |ask: &PeerAsked| serde_json::to_string(ask).unwrap();
    let (sent, proven) = (
        text(&errand(Request::Leave, true)),
        text(&errand(popups(Popups::Off), false)),
    );
    let answer = thief.ask_with(sent, proven, Some((Knows::Pin, PIN))).await;
    assert_eq!(problem(&answer), "proof.wrong_pin");
    // With a PIN of their own, the yes pauses.
    thief.forge(&b, THEIRS, THEIR_WORDS).await;
    for ask in all() {
        let answer = thief.ask(&ask, Some((Knows::Pin, THEIRS))).await;
        assert_eq!(problem(&answer), "proof.paused", "{ask:?}");
    }
    let after = b.status().await;
    assert_eq!(before.popups, after.popups);
    assert_eq!(before.rooms.len(), after.rooms.len());
    // What only reads tells what machines tell anyway.
    let answer = thief.ask(&errand(Request::Storage, false), None).await;
    assert!(matches!(answer, PeerAnswer::Control(_)), "{answer:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn guesses_are_counted_and_the_password_has_its_own_count() {
    let (mut a, b, _) = open().await;
    let thief = Thief::takes(&mut a, &b).await;
    let ask = errand(popups(Popups::Off), false);
    let mut last = String::new();
    for guess in 0..12 {
        let guess = format!("{guess:04}");
        last = problem(&thief.ask(&ask, Some((Knows::Pin, &guess))).await);
        if last != "proof.wrong_pin" {
            break;
        }
    }
    assert_eq!(last, "proof.wait");
    assert_ne!(b.status().await.popups, Popups::Off);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_heard_once_is_of_no_use_later() {
    use murmur_pair::Joiner;
    let (mut a, b, _) = open().await;
    let peer_of = Raw::id_of(&b);
    assert_ne!(peer_of, Raw::id_of(&a));
    a.stop().await;
    let raw = Raw::instead_of(&a);
    let peer = raw.find(&b).await;
    let (_send, _receive) = raw::hello(&peer).await;
    let ask = serde_json::to_string(&errand(popups(Popups::Off), false)).unwrap();
    // The same first message twice, and the last one of another exchange.
    let (_, first) = Joiner::start(PIN).unwrap();
    for last in [vec![0; 64], vec![7; 64]] {
        let (mut send, mut receive) = peer.connection.open_bi().await.unwrap();
        let opening = Opening {
            ask: ask.clone(),
            proof: Some((Knows::Pin, first.clone())),
        };
        raw::say(&mut send, &PeerAsk::Proven(opening)).await;
        let step: ProofStep = raw::hear(&mut receive).await.unwrap();
        assert!(matches!(step, ProofStep::Prove(_)), "{step:?}");
        raw::say(&mut send, &last).await;
        let ProofStep::Answer(answer) = raw::hear(&mut receive).await.unwrap() else {
            panic!("no answer");
        };
        let answer = serde_json::from_str(&answer).unwrap();
        assert_eq!(problem(&answer), "proof.wrong_pin");
    }
    assert_ne!(b.status().await.popups, Popups::Off);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_of_another_human_is_refused_before_anything_else() {
    let (a, b, mut c) = office().await;
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    // On its own machine that Human cannot even ask.
    let foreign = c.code(on_beta(popups(Popups::Off))).await;
    let mut human = a.unlocked(PIN).await;
    let guest = Thief::takes(&mut c, &b).await;
    let reads = PeerAsked::Control(PeerControl::Look { room: None });
    let keep = PeerAsked::Control(PeerControl::Keep { id: "0a".into() });
    let permits = PeerAsked::Control(PeerControl::Permits);
    for round in 0..2 {
        let others = [reads.clone(), keep.clone(), permits.clone()];
        for ask in all().into_iter().chain(others) {
            // Right or wrong makes no difference, also with a yes for the Human.
            for typed in [None, Some((Knows::Pin, PIN)), Some((Knows::Pin, "1"))] {
                let answer = guest.ask(&ask, typed).await;
                assert_eq!(problem(&answer), "start.not_yours", "{round} {ask:?}");
            }
        }
        if round == 0 {
            human.request(&allow(None, Some(PASSWORD))).await.unwrap();
        }
    }
    assert_eq!(foreign, "human.not_yours");
    // No guess was counted, so the Human goes on at once.
    control(&mut human, on_beta(popups(Popups::Off))).await;
    assert_eq!(look(&mut human).await.popups, Popups::Off);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_on_the_asking_machine_gets_nothing() {
    let (a, b, _human) = open().await;
    // The Human gave the PIN on another connection.
    let mut program = a.client().await;
    for request in [
        on_beta(popups(Popups::Off)),
        on_beta(Request::Leave),
        on_beta(Request::Storage),
        Request::Control(ControlAsk::Look {
            machine: beta(),
            room: None,
        }),
        allow(None, Some(PASSWORD)),
    ] {
        let refused = program.request(&request).await.unwrap_err().failure().code;
        assert_eq!(refused, "control.locked", "{request:?}");
    }
    // Nor does a room of its own help, with a PIN that it chose. It cannot even make one
    // with a password of its own.
    let trap = |password: &str| Request::CreateRoom {
        room: "trap".parse().unwrap(),
        machine: beta(),
        password: Some(secret(password)),
        another: true,
        pin: FirstPin::New(secret(THEIRS)),
    };
    let mut there = b.client().await;
    let refused = there.request(&trap(THEIR_WORDS)).await.unwrap_err();
    assert_eq!(refused.failure().code, "pair.rejected");
    there.request(&trap(PASSWORD)).await.unwrap();
    let unlock = Request::Unlock {
        pin: secret(THEIRS),
    };
    there.request(&unlock).await.unwrap();
    let refused = there.request(&allow(None, None)).await.unwrap_err();
    assert_eq!(refused.failure().code, "control.other_room");
    assert_ne!(b.status().await.popups, Popups::Off);
}
