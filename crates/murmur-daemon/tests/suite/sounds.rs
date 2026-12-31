//! One sound, on one machine. Whole daemons with a player that writes down what it plays.

use std::{sync::atomic::Ordering::Relaxed, time::Duration};

use murmur_client::place::Place;
use murmur_core::{Policy, Sound};
use murmur_proto::{
    Activity, Reply, Request, Secret, Sender, SoundAsk, SoundChange, SoundKind, SoundWhy, Status,
    TurnEnd,
};
use tokio::time::{sleep, timeout};

use crate::{
    common::{
        PASSWORD, PATIENCE,
        ears::{APART, QUIET, asks, ends_turn, fleet, here, needs, set, state, touch, until_state},
    },
    humans::send,
    rooms::with,
};

fn waiting(count: usize) -> impl Fn(&Status) -> bool {
    move |status| status.approvals.len() == count
}

#[tokio::test(flavor = "multi_thread")]
async fn the_machine_that_the_human_used_last_plays_and_no_other() {
    let (_wire, fleet, ears) = fleet(3).await;
    // Both within seconds.
    touch(&fleet[1], 4).await;
    touch(&fleet[2], 1).await;
    needs(&fleet[0], "first").await;
    assert_eq!(ears.next(0).await, (2, Sound::Call, 60));
    // All of them know it.
    for machine in &fleet {
        let state = state(machine).await;
        assert_eq!(state.last.unwrap().machine.as_str(), "m2");
        let plays = state.plays.unwrap();
        assert_eq!(plays.machine.as_str(), "m2");
        assert_eq!(plays.why, SoundWhy::Used);
    }
    sleep(APART).await;
    touch(&fleet[1], 0).await;
    needs(&fleet[0], "second").await;
    assert_eq!(ears.next(1).await.0, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_there_means_the_main_machine_and_then_the_next_one() {
    let (_wire, mut fleet, ears) = fleet(3).await;
    let volume = SoundAsk::Volume { volume: 30 };
    fleet[0].ask(Request::Sounds(volume)).await.unwrap();
    needs(&fleet[0], "to the main machine").await;
    assert_eq!(ears.next(0).await, (0, Sound::Call, 30));
    sleep(APART).await;

    // It has no sound, the next one has no volume.
    ears.muted[0].store(true, Relaxed);
    let volume = SoundAsk::Volume { volume: 0 };
    fleet[1].ask(Request::Sounds(volume)).await.unwrap();
    needs(&fleet[0], "to the only one left").await;
    assert_eq!(ears.next(1).await.0, 2);
    sleep(APART).await;

    // That one is off.
    let volume = SoundAsk::Volume { volume: 60 };
    fleet[1].ask(Request::Sounds(volume)).await.unwrap();
    fleet[2].stop().await;
    needs(&fleet[0], "to the last one").await;
    assert_eq!(ears.next(2).await.0, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_player_that_fails_does_not_mean_silence() {
    let (_wire, fleet, ears) = fleet(2).await;
    touch(&fleet[1], 0).await;
    ears.broken[1].store(true, Relaxed);
    needs(&fleet[0], "hello").await;
    assert_eq!(ears.next(0).await.0, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_human_can_choose_a_machine_and_it_counts_everywhere() {
    let (_wire, mut fleet, ears) = fleet(3).await;
    let machine = Some("m1".parse().unwrap());
    set(&fleet[2], SoundChange::Machine { machine }).await;
    for machine in &fleet {
        until_state(machine, "it was chosen", |state| {
            state
                .chosen
                .as_ref()
                .is_some_and(|name| name.as_str() == "m1")
        })
        .await;
    }
    touch(&fleet[2], 0).await;
    needs(&fleet[0], "hello").await;
    assert_eq!(ears.next(0).await.0, 1);
    sleep(APART).await;
    fleet[1].stop().await;
    asks(&fleet[0], "Is it off?").await;
    assert_eq!(ears.next(1).await.0, 2);
}

/// In the room `m0` and `m1` hear nothing of each other, but both of `m2`. What `m0` says reaches
/// `m1` on that way.
#[tokio::test(flavor = "multi_thread")]
async fn two_machines_without_a_way_to_each_other_play_once() {
    let (wire, fleet, ears) = fleet(3).await;
    wire.cut(&fleet[0], &fleet[1]);
    let sees =
        |count| move |status: &Status| status.machines.iter().filter(|m| m.online).count() == count;
    fleet[0].until("m1 is away", sees(2)).await;
    fleet[1].until("m0 is away", sees(2)).await;
    touch(&fleet[2], 0).await;
    needs(&fleet[0], "over m2").await;
    assert_eq!(ears.next(0).await.0, 2);
    fleet[1].until("it knows of it", waiting(1)).await;
    ears.silence(1).await;
}

/// The room does not reach `m1`, where the Human is, but the own machines find each other.
/// So it plays what it has not heard of yet, and not again once it does.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_room_brings_later_does_not_sound_again() {
    let (wire, fleet, ears) = fleet(2).await;
    touch(&fleet[1], 0).await;
    wire.cut(&fleet[0], &fleet[1]);
    let sees =
        |count| move |status: &Status| status.machines.iter().filter(|m| m.online).count() == count;
    fleet[0].until("m1 is away", sees(1)).await;
    fleet[1].until("m0 is away", sees(1)).await;
    // A message would wait for `m1`, where its reader is.
    asks(&fleet[0], "Do you hear me?").await;
    assert_eq!(ears.next(0).await, (1, Sound::Call, 60));
    assert!(fleet[1].status().await.questions.is_empty());
    wire.heal();
    let is_there = |status: &Status| !status.questions.is_empty();
    fleet[1].until("the question", is_there).await;
    ears.silence(1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_was_off_is_silent_about_the_time_before() {
    let (_wire, mut fleet, ears) = fleet(2).await;
    ears.muted[0].store(true, Relaxed);
    // The machine looks at that every 10 seconds.
    sleep(APART).await;
    fleet[1].stop().await;
    for number in 0..50 {
        needs(&fleet[0], &format!("number {number}")).await;
    }
    ears.silence(0).await;
    fleet[1].resume().await;
    touch(&fleet[1], 0).await;
    fleet[1].until("all messages", waiting(50)).await;
    sleep(QUIET).await;
    // One for all that it was not told in time, and never a series.
    let heard = ears.all().len();
    assert!(heard <= 1, "{:?}", ears.all());
    sleep(APART).await;
    needs(&fleet[0], "something new").await;
    assert_eq!(ears.next(heard).await.0, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn many_things_together_are_one_sound() {
    let (_wire, fleet, ears) = fleet(3).await;
    for number in 0..50 {
        needs(&fleet[0], &format!("number {number}")).await;
    }
    ears.next(0).await;
    ears.silence(1).await;
}

/// The Human is at `m2`, which is not even in the room where the agent asks.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_in_a_room_that_is_not_shown_is_heard_too() {
    let (_wire, fleet, ears) = fleet(3).await;
    let office = Request::CreateRoom {
        room: "office".parse().unwrap(),
        machine: "m0".parse().unwrap(),
        password: Some(Secret(PASSWORD.into())),
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    fleet[0].ask(office).await.unwrap();
    let mut client = with(&fleet[0], "office").await;
    for (session, name) in [("s1", "Three"), ("s2", "Four")] {
        let enable = Request::EnableAgent {
            claude_session: session.into(),
            name: None,
            title: Some(name.into()),
            folder: "/work".into(),
            switch: false,
        };
        client.request(&enable).await.unwrap();
    }
    touch(&fleet[2], 0).await;
    // The first look at a new room makes no sound, so it has to be over.
    sleep(Duration::from_secs(2)).await;
    let before = ears.all().len();
    let three = Sender::Agent("three".parse().unwrap());
    let message = send(three, "four@m0", "in the office");
    client.request(&message).await.unwrap();
    assert_eq!(ears.next(before).await.0, 2);
    assert!(fleet[2].status().await.approvals.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn off_paused_and_quiet_hold_on_all_machines() {
    let (_wire, fleet, ears) = fleet(2).await;
    set(&fleet[1], SoundChange::On { on: false }).await;
    until_state(&fleet[0], "off", |state| !state.settings.on).await;
    needs(&fleet[0], "off").await;
    ears.silence(0).await;

    set(&fleet[0], SoundChange::On { on: true }).await;
    let until = u64::MAX;
    set(&fleet[0], SoundChange::Pause { until }).await;
    until_state(&fleet[1], "paused", |state| state.silence.is_some()).await;
    needs(&fleet[0], "paused").await;
    ears.silence(0).await;

    set(&fleet[1], SoundChange::Pause { until: 0 }).await;
    let sound = None;
    let kind = SoundKind::Needs;
    set(&fleet[1], SoundChange::Kind { kind, sound }).await;
    until_state(&fleet[0], "no sound for it", |state| {
        state.silence.is_none() && state.settings.of(kind).is_none()
    })
    .await;
    needs(&fleet[0], "not this kind").await;
    ears.silence(0).await;

    let sound = Some(Sound::Done);
    set(&fleet[1], SoundChange::Kind { kind, sound }).await;
    until_state(&fleet[0], "another sound", |state| {
        state.settings.of(kind) == sound
    })
    .await;
    sleep(APART).await;
    needs(&fleet[0], "now").await;
    assert_eq!(ears.next(0).await.1, Sound::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_in_front_of_the_human_plays_or_its_machine_does() {
    let (_wire, fleet, ears) = fleet(2).await;
    let mut page = fleet[1].client().await;
    page.request(&Request::Subscribe).await.unwrap();
    here(&fleet[1], "p1", true, 0).await;
    needs(&fleet[0], "on the phone").await;
    let told = async {
        loop {
            if let Reply::Activity(Activity::Sound {
                place, id, sound, ..
            }) = page.next().await.unwrap()
            {
                return (place, id, sound);
            }
        }
    };
    let (place, id, sound) = timeout(PATIENCE, told).await.unwrap();
    assert_eq!((place.as_str(), sound), ("p1", Sound::Call));
    let played = SoundAsk::Played { id, done: true };
    fleet[1].ask(Request::Sounds(played)).await.unwrap();
    ears.silence(0).await;
    let last = state(&fleet[0]).await.last.unwrap();
    assert_eq!(last.page.as_deref(), Some("phone"));

    // The next one gets no answer: the browser was closed that moment.
    sleep(APART).await;
    here(&fleet[1], "p1", true, 0).await;
    needs(&fleet[0], "nobody there").await;
    ears.next(0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_can_see_the_sounds_but_not_play_or_change_them() {
    let (_wire, fleet, ears) = fleet(2).await;
    *fleet[0].place.lock().unwrap() = Place::Agent;
    let asks = [
        SoundAsk::Test { sound: None },
        SoundAsk::Volume { volume: 0 },
        SoundAsk::Set {
            change: SoundChange::On { on: false },
        },
        SoundAsk::Here {
            place: String::new(),
            name: String::new(),
            front: true,
            ago: 0,
            ready: true,
        },
        SoundAsk::Played { id: 1, done: true },
        SoundAsk::Desk,
    ];
    for ask in asks {
        let code = fleet[0].code(Request::Sounds(ask.clone())).await;
        assert_eq!(code, "login.agent", "{ask:?}");
    }
    assert!(state(&fleet[0]).await.settings.on);
    ears.silence(0).await;

    *fleet[0].place.lock().unwrap() = Place::Terminal("tests".into());
    let test = SoundAsk::Test {
        sound: Some(Sound::Soft),
    };
    fleet[0].ask(Request::Sounds(test)).await.unwrap();
    assert_eq!(ears.all(), [(0, Sound::Soft, 60)]);
}

/// Work goes on by itself where the Human allowed it, and nothing needs them.
#[tokio::test(flavor = "multi_thread")]
async fn what_needs_nobody_makes_no_sound() {
    let (_wire, fleet, ears) = fleet(2).await;
    let policy = Request::SetPolicy {
        scope: murmur_proto::Scope::Machine("m1".parse().unwrap()),
        policy: Some(Policy::Auto),
    };
    fleet[0].loosen(&[&fleet[1]], &[policy]).await;
    let before = ears.all().len();
    needs(&fleet[0], "no yes needed").await;
    ears.silence(before).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_settings_are_there_after_a_restart() {
    let (_wire, mut fleet, ears) = fleet(2).await;
    let (kind, sound) = (SoundKind::Done, Some(Sound::Soft));
    for change in [
        SoundChange::Kind { kind, sound },
        SoundChange::Kind {
            kind: SoundKind::Needs,
            sound: None,
        },
        SoundChange::NotInFront { on: true },
        SoundChange::Machine {
            machine: Some("m1".parse().unwrap()),
        },
        SoundChange::On { on: false },
    ] {
        set(&fleet[0], change).await;
    }
    let volume = SoundAsk::Volume { volume: 30 };
    fleet[0].ask(Request::Sounds(volume)).await.unwrap();
    let before = state(&fleet[0]).await;
    fleet[0].stop().await;
    fleet[0].resume().await;
    let after = state(&fleet[0]).await;
    assert_eq!(after.settings, before.settings);
    assert_eq!(after.settings.of(kind), sound);
    assert_eq!(after.chosen, before.chosen);
    assert_eq!(after.machines[0].volume, Some(30));
    ears.silence(0).await;
}

/// Different kinds have different sounds, and each can be off by itself.
#[tokio::test(flavor = "multi_thread")]
async fn an_error_a_question_and_the_end_of_a_turn_sound_unless_they_are_off() {
    let (_wire, fleet, ears) = fleet(2).await;
    // The end of a turn makes no sound at first.
    ends_turn(&fleet[0], None).await;
    ears.silence(0).await;
    let (kind, sound) = (SoundKind::Done, Some(Sound::Done));
    set(&fleet[0], SoundChange::Kind { kind, sound }).await;
    ends_turn(&fleet[0], None).await;
    assert_eq!(ears.next(0).await.1, Sound::Done);
    sleep(APART).await;

    let kind = "rate_limit".to_owned();
    ends_turn(&fleet[0], Some(TurnEnd::Error { kind })).await;
    assert_eq!(ears.next(1).await.1, Sound::Problem);
    sleep(APART).await;
    let (kind, sound) = (SoundKind::Trouble, None);
    set(&fleet[1], SoundChange::Kind { kind, sound }).await;
    let is_off = |state: &murmur_proto::SoundState| state.settings.of(kind).is_none();
    until_state(&fleet[0], "no sound for errors", is_off).await;
    let kind = "overloaded".to_owned();
    ends_turn(&fleet[0], Some(TurnEnd::Error { kind })).await;
    ears.silence(2).await;

    asks(&fleet[0], "Which branch?").await;
    assert_eq!(ears.next(2).await.1, Sound::Call);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_went_away_is_heard_once() {
    let (_wire, mut fleet, ears) = fleet(2).await;
    let (kind, sound) = (SoundKind::Machines, Some(Sound::Soft));
    set(&fleet[0], SoundChange::Kind { kind, sound }).await;
    fleet[0].timing.missing = Duration::from_secs(2);
    fleet[0].stop().await;
    fleet[0].resume().await;
    let sees_both = |status: &Status| status.machines.iter().all(|machine| machine.online);
    fleet[0].until("m1", sees_both).await;
    let answers = |state: &murmur_proto::SoundState| state.machines[1].volume.is_some();
    until_state(&fleet[0], "m1 answers", answers).await;
    fleet[1].stop().await;
    assert_eq!(ears.next(0).await.0, 0);
    ears.silence(1).await;
}
