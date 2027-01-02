//! Whether the Human is behind it: a stolen machine of theirs, and programs on their
//! machines, try to open another machine by SSH and to start agents there.

use murmur_proto::*;

use super::{
    rooms::with,
    ssh::{allow, allow_with, code, with_pin},
};
use crate::common::{claude::*, sshd::make_key, thief::Thief, *};

const THEIRS: &str = "9999";
const THEIR_WORDS: &str = "words of the thief";

fn beta() -> murmur_core::Label {
    "beta".parse().unwrap()
}

fn secret(text: &str) -> Secret {
    Secret(text.into())
}

fn yes(area: Area, mark: &PinMark) -> PeerAsked {
    PeerAsked::Allow {
        area,
        pin: Some(mark.clone()),
        port: None,
        folders: None,
    }
}

pub fn new() -> StartAsk {
    StartAsk::New {
        machine: beta(),
        agent: NewAgent {
            window: Some(false),
            ..NewAgent::default()
        },
    }
}

fn connect(machine: &Machine) -> PeerAsked {
    let folder = tempfile::tempdir_in(machine.folder.path()).unwrap();
    let key = make_key(&folder.path().join("one"));
    PeerAsked::Ssh(PeerSsh::Connect { key })
}

/// The code of what went wrong, or nothing.
fn problem(answer: &PeerAnswer) -> String {
    use murmur_core::Diagnostic;
    match answer {
        PeerAnswer::Unproven(problem) => problem.code().into(),
        PeerAnswer::Ssh(PeerSshReply::Failed(problem)) => problem.code().into(),
        PeerAnswer::Failed(failure) => failure.code.clone(),
        _ => String::new(),
    }
}

/// Problem 1: a member can change the PIN and the password for all others.
#[tokio::test(flavor = "multi_thread")]
async fn a_forged_pin_and_password_give_no_first_yes() {
    let (mut a, mut b) = with_pin().await;
    let claude = Claude::install(&mut b, quick()).await;
    a.until("beta is back", all_online(2)).await;
    let mut thief = Thief::takes(&mut a, &b).await;
    let mark = thief.forge(&b, THEIRS, THEIR_WORDS).await;
    for area in [Area::Ssh, Area::Starts, Area::Control] {
        let yes = yes(area, &mark);
        for (typed, refused) in [
            (None, "proof.password"),
            (Some((Knows::Pin, THEIRS)), "proof.password"),
            (Some((Knows::PinBefore, THEIRS)), "proof.password"),
            (Some((Knows::Password, THEIR_WORDS)), "proof.wrong_password"),
        ] {
            // All areas share the count for the password, so that is not guessed forever.
            if area == Area::Control && refused == "proof.wrong_password" {
                continue;
            }
            let answer = thief.ask(&yes, typed).await;
            assert_eq!(problem(&answer), refused, "{area:?} {typed:?}");
        }
    }
    let typed = Some((Knows::Pin, THEIRS));
    let answer = thief.ask(&connect(&b), typed).await;
    assert_eq!(problem(&answer), "ssh.not_allowed");
    let answer = thief.ask(&PeerAsked::Start(new()), typed).await;
    assert_eq!(problem(&answer), "start.not_allowed");
    assert!(claude.calls("--bg").is_empty());
    // The password that was proven on beta opens it from any machine.
    let typed = Some((Knows::Password, PASSWORD));
    for area in [Area::Ssh, Area::Starts, Area::Control] {
        let answer = thief.ask(&yes(area, &mark), typed).await;
        assert_eq!(answer, PeerAnswer::Done);
    }
}

/// The same in the group of the machines, which keeps the password.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_of_the_group_changes_no_password_and_opens_no_room() {
    let (mut a, mut b) = with_pin().await;
    let is_one = |status: &Status| status.login.as_ref().unwrap().machines.len() == 2;
    b.until("one group", is_one).await;
    a.until("one group", is_one).await;
    a.stop().await;
    let home = raw::room(&a);
    (a.as_own, b.as_own) = (true, true);
    let thief = Thief::connects(&a, &b).await;
    let verifier = murmur_pair::Verifier::create(THEIR_WORDS).unwrap();
    let theirs = PeerAsked::Own(PeerOwn::Changed {
        verifier: verifier.to_bytes().to_vec(),
        key: raw::Raw::id_of(&a),
    });
    let enter = PeerAsked::Own(PeerOwn::Enter { room: home });
    // One that its own key signed, and not the password.
    let ticket = Ticket {
        machine: raw::Raw::id_of(&a),
        key: raw::Raw::id_of(&a),
        rooms: vec![home],
        until: raw::now() + 1000,
        signature: vec![7; 64],
    };
    let later = PeerAsked::Own(PeerOwn::EnterLater { room: home, ticket });
    for ask in [&theirs, &enter, &later] {
        for typed in [None, Some((Knows::Password, THEIR_WORDS))] {
            let answer = thief.ask(ask, typed).await;
            assert!(problem(&answer).starts_with("proof."), "{answer:?}");
        }
    }
    // With the password it gets both, so the test asks for the right things.
    let typed = Some((Knows::Password, PASSWORD));
    let PeerAnswer::Own(PeerOwnAnswer::Come(_)) = thief.ask(&enter, typed).await else {
        panic!("no invitation");
    };
    let answer = thief.ask(&theirs, typed).await;
    assert_eq!(answer, PeerAnswer::Own(PeerOwnAnswer::Done));
}

/// Problems 1 and 6: the yes is there, and ends with the PIN that it was given with.
#[tokio::test(flavor = "multi_thread")]
async fn a_forged_pin_pauses_both_and_the_old_one_is_not_guessed() {
    let (mut a, b, claude) = leaderless().await;
    human(&b, allow(None)).await.unwrap();
    let mut thief = Thief::takes(&mut a, &b).await;
    let mark = thief.forge(&b, THEIRS, THEIR_WORDS).await;
    let typed = Some((Knows::Pin, THEIRS));
    for ask in [
        connect(&b),
        PeerAsked::Start(new()),
        yes(Area::Ssh, &mark),
        yes(Area::Starts, &mark),
    ] {
        let answer = thief.ask(&ask, typed).await;
        assert_eq!(problem(&answer), "proof.paused", "{ask:?}");
    }
    for area in [Area::Ssh, Area::Starts] {
        let mut last = String::new();
        for guess in 0..12 {
            // Their own PIN in between does not reset the count.
            thief.ask(&yes(area, &mark), typed).await;
            let (guess, yes) = (format!("{guess:04}"), yes(area, &mark));
            let answer = thief.ask(&yes, Some((Knows::PinBefore, &guess))).await;
            last = problem(&answer);
            if last != "proof.wrong_pin" {
                break;
            }
        }
        assert_eq!(last, "proof.wait", "{area:?}");
    }
    assert!(claude.calls("--bg").is_empty());
    // At beta itself, whoever knows the PIN of now can go on.
    let mut there = b.unlocked(THEIRS).await;
    there.request(&allow(None)).await.unwrap();
    let answer = thief.ask(&connect(&b), typed).await;
    assert_ne!(problem(&answer), "proof.paused");
}

/// Problem 2: beta may start agents, and whoever asks is a machine of the Human.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_starts_or_ends_without_a_proof_of_the_pin() {
    let (mut a, b, claude) = led().await;
    b.ask(offline(NEW)).await.unwrap();
    claude.is_running(false);
    let started = claude.calls("--").len();
    let thief = Thief::takes(&mut a, &b).await;
    let agent: murmur_core::Address = "lead@beta".parse().unwrap();
    let asks = [
        PeerAsked::Start(new()),
        PeerAsked::Start(StartAsk::Again {
            agent: agent.clone(),
            window: Some(false),
        }),
        PeerAsked::Start(StartAsk::Show {
            agent: agent.clone(),
        }),
        PeerAsked::Start(StartAsk::Stop {
            agent: agent.clone(),
        }),
        PeerAsked::Start(StartAsk::Answer {
            machine: beta(),
            id: "1".into(),
            agent: Some(NewAgent::default()),
        }),
        PeerAsked::Start(StartAsk::Browse {
            machine: beta(),
            folder: None,
        }),
        PeerAsked::Wake {
            agent: agent.agent.clone(),
        },
    ];
    for ask in &asks {
        let answer = thief.ask(ask, None).await;
        assert_eq!(problem(&answer), "proof.missing", "{ask:?}");
    }
    // Nobody chooses a lead, with a proof or without one.
    let lead = PeerAsked::Lead {
        folder: None,
        replaces: None,
    };
    assert_eq!(problem(&thief.ask(&lead, None).await), "lead.always");
    let guess = Some((Knows::Pin, "0000"));
    assert_eq!(
        problem(&thief.ask(&asks[0], guess).await),
        "proof.wrong_pin"
    );
    // A proof is for one request only, also if somebody could take it from the Human.
    let (sent, proven) = (
        serde_json::to_string(&asks[0]).unwrap(),
        serde_json::to_string(&asks[5]).unwrap(),
    );
    let answer = thief.ask_with(sent, proven, Some((Knows::Pin, PIN))).await;
    assert_eq!(problem(&answer), "proof.wrong_pin");
    // What it says about itself has no folders in it.
    let look = PeerAsked::Start(StartAsk::Look { machine: beta() });
    let PeerAnswer::Start(StartReply::Place(place)) = thief.ask(&look, None).await else {
        panic!("no answer");
    };
    assert!(
        place.recent.is_empty() && place.home.is_empty(),
        "{place:?}"
    );
    assert_eq!(claude.calls("--").len(), started);

    let answer = thief.ask(&asks[0], Some((Knows::Pin, PIN))).await;
    assert!(
        matches!(answer, PeerAnswer::Start(StartReply::Begun { .. })),
        "{answer:?}"
    );
    claude.key().await;
}

/// Problem 2, by the way that 0.6 asked for a lead and woke an agent.
#[tokio::test(flavor = "multi_thread")]
async fn orders_in_the_log_start_nothing() {
    let (mut a, b, claude) = led().await;
    let history = Request::History {
        before: None,
        limit: 200,
        with: None,
    };
    let items = items(b.ask(history).await.unwrap()).into_iter();
    let choices = items.filter(|item| matches!(item.event, Event::Lead { .. }));
    let choices: Vec<_> = choices.map(|item| Some(item.id)).chain([None]).collect();
    b.ask(offline(NEW)).await.unwrap();
    claude.is_running(false);
    b.until("nobody leads", is_away).await;
    let started = claude.calls("--").len();
    let mut thief = Thief::takes(&mut a, &b).await;
    let machine = raw::Raw::id_of(&b);
    let starts = choices.into_iter().map(|replaces| Order::Start {
        folder: None,
        replaces,
    });
    let orders = starts.chain([Order::Restart("lead".parse().unwrap())]);
    let orders: Vec<_> = orders
        .map(|order| Event::Order { machine, order })
        .collect();
    thief.writes(&a, &b, &orders).await;
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    assert_eq!(claude.calls("--").len(), started);
}

/// Problem 3: every program can send this, and nothing would show who did.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_pin_nobody_allows_starts() {
    let (_a, mut b) = pair().await;
    let _claude = Claude::install(&mut b, quick()).await;
    let allow = |allowed| Request::AllowStart { allowed };
    assert_eq!(b.code(allow(true)).await, "start.pin_needed");
    let facts = role_facts(&b.status().await, "beta").unwrap();
    assert!(!facts.start_allowed);
    b.ask(allow(false)).await.unwrap();
}

/// Problem 4: a program on beta makes a room there, and knows its password and PIN.
#[tokio::test(flavor = "multi_thread")]
async fn a_room_of_a_program_inherits_no_yes_and_gives_none() {
    let (_a, b, claude) = leaderless().await;
    let create = Request::CreateRoom {
        room: "own".parse().unwrap(),
        machine: beta(),
        password: password(),
        another: true,
        pin: FirstPin::None,
    };
    b.client().await.request(&create).await.unwrap();
    let mut own = with(&b, "own").await;
    let pin = Request::SetPin {
        current: None,
        new: Some(secret(THEIRS)),
        password: password(),
    };
    own.request(&pin).await.unwrap();
    let pin = secret(THEIRS);
    own.request(&Request::Unlock { pin }).await.unwrap();
    // Starts are allowed on beta, in the room of the Human.
    let start = Request::Start(new());
    assert_eq!(code(&mut own, start.clone()).await, "start.not_allowed");
    assert_eq!(code(&mut own, allow(None)).await, "ssh.other_room");
    let look = Request::Ssh(SshAsk::Look { machine: beta() });
    let told = own.request(&look).await.unwrap();
    assert!(matches!(told, Reply::Ssh(info) if !info.allowed));
    assert!(claude.calls("--bg").is_empty());
    // The Human's own room can still start some.
    human(&b, start).await.unwrap();
    // For SSH, the Human's yes counts for both rooms after both agreed.
    human(&b, allow(None)).await.unwrap();
    let told = own.request(&look).await.unwrap();
    assert!(matches!(told, Reply::Ssh(info) if info.allowed));
}

/// Problem 5: beta was taken, and the Human wants to do something there.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_is_asked_never_learns_the_pin() {
    const LONG: &str = "4071-0815";
    let (a, mut b) = pair().await;
    a.set_pin(None, Some(LONG)).await;
    b.until("the PIN", |status| status.pin_set).await;
    b.stop().await;
    let thief = raw::Raw::instead_of(&b);
    let peer = thief.find(&a).await;
    let _streams = raw::hello(&peer).await;
    a.until("beta seems online", all_online(2)).await;
    let mut client = a.unlocked(LONG).await;
    let key = make_key(&a.folder.path().join("one"));
    let requests = [
        Request::Ssh(SshAsk::Connect {
            machine: beta(),
            key,
        }),
        allow_with(None, None, None),
        allow(None),
        Request::Start(new()),
        Request::Start(StartAsk::Allow {
            machine: beta(),
            allowed: true,
            folders: None,
            pin: secret(LONG),
            before: None,
            password: Some(secret(PASSWORD)),
        }),
    ];
    let guessed = murmur_pair::Verifier::of_pin("0000-0000").unwrap();
    for request in requests {
        let listen = async {
            loop {
                let (mut send, mut receive) = peer.connection.accept_bi().await.unwrap();
                let ask = raw::hear::<PeerAsk>(&mut receive).await.unwrap();
                let PeerAsk::Proven(opening) = ask else {
                    continue;
                };
                let mut all = encode(&opening).unwrap();
                // It tries to get more out of the other side with a PIN that it knows.
                let context = murmur_pair::Asking {
                    room: [0; 16],
                    asker: raw::Raw::id_of(&a),
                    asked: raw::Raw::id_of(&b),
                    channel: peer.channel_binding().unwrap(),
                    request: [0; 32],
                };
                let (_, first) = opening.proof.unwrap();
                let (_, response) = guessed.respond(&first, &context).unwrap();
                raw::say(&mut send, &ProofStep::Prove(response)).await;
                let mut rest = Vec::new();
                while let Ok(Some(chunk)) = receive.read_chunk(4096, true).await {
                    rest.extend_from_slice(&chunk.bytes);
                }
                all.extend(rest);
                break all;
            }
        };
        let (done, heard) = tokio::join!(client.request(&request), listen);
        let code = done.unwrap_err().failure().code;
        assert!(code.starts_with("proof.wrong_"), "{code}");
        for typed in [LONG, PASSWORD].map(str::as_bytes) {
            let mut parts = heard.windows(typed.len());
            assert!(!parts.any(|part| part == typed), "{request:?}");
        }
    }
}
