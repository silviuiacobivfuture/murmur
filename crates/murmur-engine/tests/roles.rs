//! Who has the main machine and the home, and requests to move them.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{forged::*, office::*, *};
use murmur_core::MachineId;
use murmur_engine::{Asked, Engine, EngineError, MainChoice};
use murmur_proto::{EntryId, Event, Role, RoleEnd};

const FAR: u64 = 4_000_000_000_000;

fn id(seed: u8) -> MachineId {
    key(seed).id()
}

fn main_on(seed: u8, order: &[u8]) -> MainChoice {
    MainChoice {
        page: true,
        main: id(seed),
        order: order.iter().map(|seed| id(*seed)).collect(),
    }
}

fn event(choice: MainChoice) -> Event {
    let MainChoice { page, main, order } = choice;
    Event::Main { page, main, order }
}

fn answer(request: EntryId, allow: bool, page: bool) -> Event {
    Event::RoleAnswered {
        request,
        allow,
        page,
    }
}

fn close(request: EntryId, how: RoleEnd) -> Event {
    Event::RoleClosed { request, how }
}

fn only(engine: &Engine) -> Asked {
    let mut asked = engine.roles_asked();
    assert_eq!(asked.len(), 1);
    asked.remove(0)
}

/// What must be the same on all machines of a Human. When something arrived is
/// not.
fn view(engine: &Engine) -> String {
    let mut asked = engine.roles_asked();
    asked.iter_mut().for_each(|asked| asked.since = 0);
    format!(
        "{:?} {:?} {asked:?} {:?} {:?}",
        engine.main_choice(),
        engine.home_choice(),
        engine.lead(),
        engine.waits_since().is_some()
    )
}

#[test]
fn the_latest_choice_counts_whatever_the_clocks_say() {
    let (mut a, _, mut c) = trio();
    assert_eq!(a.engine.main_choice(), None);
    assert_eq!(a.engine.home_choice(), None);
    a.engine.choose_main(main_on(1, &[3, 2]), FAR).unwrap();
    a.engine.choose_home(id(1), FAR).unwrap();
    sync(&mut a.engine, &mut c.engine);
    let own_order = main_on(3, &[3, 2, 2, 1]);
    c.engine.choose_main(own_order, 2_000).unwrap();
    c.engine.choose_home(id(2), 2_000).unwrap();
    sync(&mut a.engine, &mut c.engine);
    let c = c.restart();
    for engine in [&a.engine, &c.engine] {
        assert_eq!(engine.main_choice(), Some(main_on(3, &[2, 1])));
        assert_eq!(engine.home_choice(), Some(id(2)));
    }
    // The same again writes nothing.
    let before = a.engine.versions().clone();
    a.engine.choose_main(main_on(3, &[2, 1]), 3_000).unwrap();
    a.engine.choose_home(id(2), 3_000).unwrap();
    assert_eq!(*a.engine.versions(), before);
}

#[test]
fn a_machine_that_left_neither_stands_in_nor_is_home() {
    let (mut a, _, _) = trio();
    a.engine.choose_main(main_on(2, &[3, 1]), 1_000).unwrap();
    a.engine.choose_home(id(2), 1_000).unwrap();
    a.engine.ask_role(Role::Main, id(2), id(1), 1_000).unwrap();
    a.engine.ask_role(Role::Home, id(1), id(3), 1_000).unwrap();
    assert_eq!(a.engine.roles_asked().len(), 2);
    a.engine.remove(&"gamma".parse().unwrap(), 2_000).unwrap();
    assert_eq!(a.engine.main_choice(), Some(main_on(2, &[1])));
    assert_eq!(only(&a.engine).role, Role::Main);
    a.engine.remove(&"beta".parse().unwrap(), 2_000).unwrap();
    // The Human has to choose again, so it stays named.
    assert_eq!(a.engine.main_choice(), Some(main_on(2, &[1])));
    assert_eq!(a.engine.home_choice(), None);
    assert!(a.engine.roles_asked().is_empty());
    let gone = a.engine.choose_main(main_on(3, &[]), 2_000);
    let gamma = "gamma".parse().unwrap();
    assert_eq!(gone, Err(EngineError::UnknownMachine(gamma)));
}

#[test]
fn a_request_collects_the_answers_of_both_sides_until_it_is_closed() {
    let (mut a, mut b, mut c) = trio();
    let request = a.engine.ask_role(Role::Main, id(2), id(3), 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    sync(&mut a.engine, &mut c.engine);
    let elsewhere = a.engine.answer_role(request, true, false, 1_000);
    assert_eq!(elsewhere, Err(EngineError::NotInRequest));
    b.engine.answer_role(request, true, false, 1_000).unwrap();
    c.engine.answer_role(request, true, false, 1_000).unwrap();
    a.engine.answer_role(request, true, true, 1_000).unwrap();
    // Saying it twice writes nothing.
    let before = b.engine.versions().clone();
    b.engine.answer_role(request, true, false, 1_000).unwrap();
    assert_eq!(*b.engine.versions(), before);
    sync(&mut a.engine, &mut c.engine);
    sync(&mut a.engine, &mut b.engine);
    let mut b = b.restart();
    for engine in [&a.engine, &b.engine] {
        let asked = only(engine);
        assert_eq!((asked.holder, asked.to), (id(2), id(3)));
        let sides = (asked.by_holder, asked.by_receiver);
        assert_eq!(sides, (Some(true), Some(true)));
        assert_eq!(asked.by_page, [(id(1), true)]);
        assert_eq!(asked.moved, None);
    }
    let not_holder = c.engine.close_role(request, RoleEnd::Done, 1_000);
    assert_eq!(not_holder, Err(EngineError::NotInRequest));
    b.engine.choose_main(main_on(3, &[]), 1_000).unwrap();
    assert_eq!(only(&b.engine).moved, Some(id(3)));
    b.engine.close_role(request, RoleEnd::Done, 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert!(a.engine.roles_asked().is_empty());
    for late in [
        a.engine.answer_role(request, true, true, 1_000),
        a.engine.close_role(request, RoleEnd::Withdrawn, 1_000),
    ] {
        assert_eq!(late, Err(EngineError::RequestEnded));
    }
}

/// Between the two answers, somebody may think better of it.
#[test]
fn a_refusal_stays_one() {
    let (mut a, _) = pair();
    let request = a.engine.ask_role(Role::Home, id(1), id(2), 1_000).unwrap();
    for allow in [true, false, true] {
        a.engine.answer_role(request, allow, false, 1_000).unwrap();
    }
    assert_eq!(only(&a.engine).by_holder, Some(false));
    // Beta's own word is read the same way.
    claim(&mut a.engine, 2, 1_000, &answer(request, false, false));
    claim(&mut a.engine, 2, 1_000, &answer(request, true, false));
    assert_eq!(only(&a.engine).by_receiver, Some(false));
}

/// Desk was away and laptop stands in. The choice is still desk, so giving the
/// role back changes nothing about it, and has to be seen all the same.
#[test]
fn giving_a_role_back_to_the_chosen_machine_can_be_seen() {
    let (mut a, mut b) = pair();
    a.engine.choose_main(main_on(1, &[2]), 1_000).unwrap();
    // Its clock is ahead by more than murmur believes.
    a.engine.ask_role(Role::Main, id(2), id(1), FAR).unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(only(&b.engine).moved, None);
    b.engine.choose_main(main_on(1, &[2]), 1_000).unwrap();
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(only(engine).moved, Some(id(1)));
    }
    // Another order moves nothing.
    let (mut a, _) = pair();
    a.engine.choose_main(main_on(1, &[]), 1_000).unwrap();
    a.engine.ask_role(Role::Main, id(1), id(2), 1_000).unwrap();
    a.engine.choose_main(main_on(1, &[2]), 1_000).unwrap();
    assert_eq!(only(&a.engine).moved, None);
}

#[test]
fn a_requester_cannot_answer_or_decide_for_the_others() {
    let (mut a, _, _) = trio();
    // Gamma's murmur was changed. It wants beta's role to go to alpha.
    let ask = Event::RoleAsked {
        role: Role::Main,
        holder: id(2),
        to: id(1),
    };
    let request = claim(&mut a.engine, 3, 1_000, &ask);
    claim(&mut a.engine, 3, 1_000, &answer(request, true, false));
    claim(&mut a.engine, 3, 1_000, &close(request, RoleEnd::Done));
    let asked = only(&a.engine);
    assert_eq!((asked.by_holder, asked.by_receiver), (None, None));
    assert!(asked.by_page.is_empty());
    // An answer of its page is told with its name, for the holder to judge.
    claim(&mut a.engine, 3, 1_000, &answer(request, true, true));
    let asked = only(&a.engine);
    assert_eq!(asked.by_page, [(id(3), true)]);
    assert_eq!((asked.by_holder, asked.by_receiver), (None, None));
    // It may only take back what it asked.
    claim(&mut a.engine, 3, 1_000, &close(request, RoleEnd::Withdrawn));
    assert!(a.engine.roles_asked().is_empty());

    // Nor may it withdraw what somebody else asked.
    let own = a.engine.ask_role(Role::Main, id(1), id(2), 1_000).unwrap();
    claim(&mut a.engine, 3, 1_000, &close(own, RoleEnd::Withdrawn));
    assert_eq!(only(&a.engine).id, own);
}

#[test]
fn a_guest_has_no_say_about_the_roles_of_others() {
    let (mut a, mut b, _) = office();
    a.engine.choose_main(main_on(1, &[3]), 1_000).unwrap();
    a.engine.choose_home(id(1), 1_000).unwrap();
    let request = a.engine.ask_role(Role::Main, id(1), id(3), 1_000).unwrap();
    let before = view(&a.engine);
    let chosen = a.engine.lead().unwrap().chosen;
    let ask = |role| Event::RoleAsked {
        role,
        holder: id(1),
        to: id(2),
    };
    for event in [
        event(main_on(2, &[])),
        Event::SessionHome { machine: id(2) },
        ask(Role::Main),
        ask(Role::Home),
        answer(request, true, false),
        answer(request, true, true),
        close(request, RoleEnd::Withdrawn),
        Event::OrchestratorWait { chosen },
    ] {
        claim(&mut a.engine, 2, 2_000, &event);
    }
    assert_eq!(view(&a.engine), before);
    let a = a.restart();
    assert_eq!(view(&a.engine), before);

    // Nor does this murmur let them try, or anybody give them a role.
    let alpha = "alpha".parse().unwrap();
    let not_yours = b.engine.choose_main(main_on(1, &[]), 1_000);
    assert_eq!(not_yours, Err(EngineError::NotYours(alpha)));
    let owner = Err(EngineError::OwnerOnly);
    assert_eq!(b.engine.choose_home(id(2), 1_000), owner);
    assert_eq!(b.engine.wait_for_orchestrator(1_000), owner);
    let mut a = a;
    let beta: murmur_core::Label = "beta".parse().unwrap();
    let to_guest = Err(EngineError::NotYours(beta));
    assert_eq!(a.engine.choose_home(id(2), 1_000), to_guest);
    let asked = a.engine.ask_role(Role::Main, id(1), id(2), 1_000);
    assert_eq!(asked.map(drop), to_guest);

    // They have a main machine of their own, and hear nothing of the other.
    b.engine.choose_main(main_on(2, &[1]), 1_000).unwrap();
    talk(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.main_choice(), Some(main_on(2, &[])));
    assert_eq!(b.engine.home_choice(), None);
    assert!(b.engine.roles_asked().is_empty());
    assert_eq!(a.engine.main_choice(), Some(main_on(1, &[3])));
}

#[test]
fn a_removed_machine_has_no_say_any_more() {
    let (mut a, mut b, mut c) = trio();
    a.engine.choose_main(main_on(1, &[]), 1_000).unwrap();
    let request = a.engine.ask_role(Role::Main, id(1), id(2), 1_000).unwrap();
    claim(&mut a.engine, 3, 1_000, &answer(request, true, true));
    // As if it were chosen for all time.
    c.engine.choose_home(id(3), FAR).unwrap();
    sync(&mut a.engine, &mut b.engine);
    a.engine.remove(&"gamma".parse().unwrap(), 2_000).unwrap();
    assert!(only(&a.engine).by_page.is_empty());

    // Beta hears of what it wrote afterwards before it hears of the removal.
    let seize = event(main_on(3, &[]));
    claim(&mut b.engine, 3, FAR, &seize);
    claim(&mut b.engine, 3, FAR, &close(request, RoleEnd::Withdrawn));
    assert_eq!(b.engine.main_choice(), Some(main_on(3, &[])));
    sync_at(&mut a.engine, &mut b.engine, 2_000);
    for engine in [&mut a.engine, &mut b.engine] {
        assert_eq!(engine.main_choice(), Some(main_on(1, &[])));
        assert_eq!(only(engine).id, request);
        engine.choose_home(id(2), 3_000).unwrap();
        assert_eq!(engine.home_choice(), Some(id(2)));
    }
}

#[test]
fn waiting_ends_with_the_choice_it_is_about() {
    let (mut a, mut b) = pair();
    let mut nobody = machine(1);
    nobody.engine.found("alpha".parse().unwrap(), 1).unwrap();
    nobody.engine.wait_for_orchestrator(1_000).unwrap();
    assert_eq!(nobody.engine.waits_since(), None);

    sync(&mut a.engine, &mut b.engine);
    b.engine.wait_for_orchestrator(5_000).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 6_000);
    let mut a = a.restart();
    assert_eq!(a.engine.waits_since(), Some(5_000));
    // It came back and left again, and the Human waits again.
    a.engine.wait_for_orchestrator(9_000).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 9_000);
    assert_eq!(b.engine.waits_since(), Some(9_000));
    let two = "two@beta".parse().unwrap();
    b.engine.set_orchestrator(&two, 9_500).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 9_500);
    assert_eq!(a.engine.waits_since(), None);

    // A clock that is ahead must not make the wait seem to begin later.
    let (mut a, _) = pair();
    let chosen = a.engine.lead().unwrap().chosen;
    claim(&mut a.engine, 2, FAR, &Event::OrchestratorWait { chosen });
    assert_eq!(a.engine.waits_since(), Some(1_000));
}

/// What 0.2.1 leaves on the disk: it stores what it cannot read.
#[test]
fn what_an_older_version_could_not_read_counts_after_the_update() {
    let (mut a, mut b, _) = trio();
    a.engine.choose_main(main_on(1, &[2]), 1_000).unwrap();
    a.engine.choose_home(id(2), 1_000).unwrap();
    let request = a.engine.ask_role(Role::Main, id(1), id(2), 1_000).unwrap();
    a.engine.answer_role(request, true, false, 1_000).unwrap();
    a.engine.wait_for_orchestrator(1_000).unwrap();
    let entries = a.engine.missing_from(b.engine.versions(), 100).unwrap();
    assert!(entries.len() >= 5);
    let Machine { engine, folder, .. } = b;
    drop(engine);
    store(&folder, 2).append(&entries).unwrap();
    b = Machine {
        engine: open(&folder, 2),
        folder,
        seed: 2,
    };
    assert_eq!(only(&b.engine).by_holder, Some(true));
    assert_eq!(view(&b.engine), view(&a.engine));
    assert!(b.engine.waits_since().is_some());
}

/// Random entries, by machines that keep to no rule, by a guest, and by one that
/// is removed at some point.
fn write_anything(engine: &mut Engine, dice: &mut Dice) {
    let removal = 40 + dice.roll(80);
    let chosen = engine.lead().unwrap().chosen;
    let mut requests = vec![chosen];
    for step in 0..80 {
        // The guest writes less, since nothing of theirs counts.
        let author = [2, 3, 4, 3, 4][dice.roll(5) as usize];
        // Some have the same time, and some are far too early or late.
        let millis = [1_000, 1_000 + step, 1, FAR][dice.roll(4) as usize];
        // Mostly those of the owner, but also a guest's and one nobody knows.
        let mut machine = || id([3, 4, 3, 4, 3, 1, 3, 1, 2, 5][dice.roll(10) as usize]);
        let (one, other) = (machine(), machine());
        // Mostly a recent one, or hardly any would get both answers.
        let newest = requests.len() - 1;
        let known = requests[newest - dice.roll(3).min(newest as u64) as usize];
        // One that nobody has written yet, but may.
        let ahead = EntryId {
            author: id(author),
            sequence: engine.versions().seen(id(author)) + 1 + dice.roll(4),
        };
        let request = [known, known, known, ahead][dice.roll(4) as usize];
        let role = [Role::Main, Role::Home][dice.roll(2) as usize];
        let ends = [RoleEnd::Withdrawn, RoleEnd::Done];
        let how = ends[dice.roll(2) as usize];
        let is = |dice: &mut Dice| dice.roll(2) == 0;
        let event = match dice.roll(12) {
            0 => Event::Main {
                page: is(dice),
                main: one,
                order: vec![one, other, one],
            },
            1 => Event::SessionHome { machine: one },
            2..=4 => Event::RoleAsked {
                role,
                holder: one,
                to: other,
            },
            5..=9 => answer(request, is(dice), is(dice)),
            10 if dice.roll(4) == 0 => close(request, how),
            10 => Event::OrchestratorWait { chosen },
            _ => Event::Orchestrator {
                machine: one,
                agent: "one".parse().unwrap(),
            },
        };
        let entry = claim(engine, author, millis, &event);
        if matches!(event, Event::RoleAsked { .. }) {
            requests.push(entry);
        }
        if step == removal {
            engine.remove(&"delta".parse().unwrap(), 1_000).unwrap();
        }
    }
}

#[test]
fn any_order_of_delivery_leads_to_the_same_roles() {
    let (mut open, mut answered) = (0, 0);
    for seed in 1..=10 {
        let mut dice = Dice::new(seed);
        let (mut a, _, _) = office();
        let delta = "delta".parse().unwrap();
        a.engine.admit(id(4), delta, 1_000).unwrap();
        write_anything(&mut a.engine, &mut dice);
        let expected = view(&a.engine);
        for asked in a.engine.roles_asked() {
            open += 1;
            let sides = asked.by_holder.is_some() || asked.by_receiver.is_some();
            answered += usize::from(sides);
        }
        for own in [1, 3, 1, 3] {
            let (disk, engine) = shuffled(&a.engine, own, &mut dice);
            assert_eq!(view(&engine), expected, "seed {seed}, machine {own}");
            drop(engine);
            let engine = disk.engine(own);
            assert_eq!(view(&engine), expected, "seed {seed}, after a restart");
        }
    }
    // The test is of no use if nothing ever happens.
    assert!(open >= 10 && answered >= 4, "{open} {answered}");
}
