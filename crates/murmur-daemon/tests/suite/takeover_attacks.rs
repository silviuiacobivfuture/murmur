//! What somebody tries who wants a role without the Human. `gamma` is a machine
//! of the Human whose murmur was changed: it signs with its own key, and says
//! whatever it likes.

use std::time::Duration;

use murmur_core::MachineId;
use murmur_daemon::Timing;
use murmur_proto::{EntryId, Event, Holding, Request, Role, RoleEnd, RoleFacts, Secret, Status};

use super::takeover::{a_while, answer, ask, home, nothing_asked, problem, shown};
use crate::common::{liar::Liar, pages::*, raw::Raw, *};

fn says(request: EntryId, page: bool) -> Event {
    Event::RoleAnswered {
        request,
        allow: true,
        page,
    }
}

fn seize(main: MachineId) -> Event {
    Event::Main {
        page: true,
        main,
        order: Vec::new(),
    }
}

/// `alpha` serves the page and is where new leads start, and `gamma` was replaced by a liar that
/// says it serves the page.
async fn with_liar() -> (Machine, Machine, Machine, Liar) {
    // A machine that stalls for longer than this has to doubt what it has, and
    // the one that runs the tests can be busy.
    let missing = Duration::from_secs(8);
    let timing = Timing { missing, ..quick() };
    let [a, b, mut c] = with_page_in(timing).await;
    // Long enough that nobody doubts who has what.
    tokio::time::sleep(missing * 5 / 4).await;
    c.stop().await;
    a.until("gamma offline", |s| !all_online(3)(s)).await;
    let mut liar = Liar::instead_of(&c, &a).await;
    pretend(&mut liar, None).await;
    a.until("gamma is there", all_online(3)).await;
    (a, b, c, liar)
}

async fn pretend(liar: &mut Liar, under: Option<EntryId>) {
    liar.pretend(RoleFacts {
        page_url: Some("http://100.64.0.9:47801/".into()),
        serving: true,
        able: true,
        under,
        ..RoleFacts::default()
    })
    .await;
}

async fn nothing_moved(a: &Machine, b: &Machine, page: &str) {
    a_while().await;
    for machine in [a, b] {
        machine
            .until("alpha is main", is("alpha", Holding::Here, None))
            .await;
        machine.until("alpha is home", home("alpha")).await;
    }
    assert_eq!(page_of(a).await, page);
    assert_eq!(b.status().await.web, None);
    // It stays so. Two that both insist would look right now and then.
    for _ in 0..15 {
        for machine in [a, b] {
            let status = machine.status().await;
            assert_eq!(main(&status), ("alpha".into(), Holding::Here, None));
            assert!(home("alpha")(&status));
        }
        tokio::time::sleep(quick().look / 3).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_cannot_answer_for_others_or_claim_to_be_the_page() {
    let (a, b, c, mut liar) = with_liar().await;
    let page = page_of(&a).await;
    let (alpha, gamma) = (Raw::id_of(&a), Raw::id_of(&c));
    for role in [Role::Main, Role::Lead] {
        let to = gamma;
        let holder = alpha;
        let request = liar.claim(Event::RoleAsked { role, holder, to }).await;
        assert_eq!(shown(&a, role).await.id, request);
        // For its own side, for both, and that it is done already.
        liar.claim(says(request, false)).await;
        liar.claim(says(request, true)).await;
        let how = RoleEnd::Done;
        liar.claim(Event::RoleClosed { request, how }).await;
        a_while().await;
        let open = shown(&a, role).await;
        assert_eq!(open.id, request, "only the holder can say that");
        assert!(open.receiver_accepted && !open.holder_accepted);
        nothing_moved(&a, &b, &page).await;
        a.ask(answer(request, false)).await.unwrap();
        nothing_asked(&[&a]).await;
        // Later answers to the same request say nothing any more.
        liar.claim(says(request, true)).await;
        nothing_moved(&a, &b, &page).await;
    }

    // About others, as a third machine.
    b.ask(ask(Role::Lead, "beta")).await.unwrap();
    let request = shown(&a, Role::Lead).await.id;
    for page in [false, true] {
        liar.claim(says(request, page)).await;
    }
    let how = RoleEnd::Withdrawn;
    liar.claim(Event::RoleClosed { request, how }).await;
    a_while().await;
    let open = shown(&a, Role::Lead).await;
    assert!(!open.receiver_accepted && !open.holder_accepted);
    nothing_moved(&a, &b, &page).await;
    // Nor can it stop what the Human accepts.
    let (allow, page) = (false, true);
    liar.claim(Event::RoleAnswered {
        request,
        allow,
        page,
    })
    .await;
    for machine in [&a, &b] {
        machine.ask(answer(request, true)).await.unwrap();
    }
    a.until("beta is home", home("beta")).await;
    b.until("beta is home", home("beta")).await;
}

/// It names a holder that would agree.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_that_names_a_wrong_holder_is_over_at_once() {
    let (a, b, c, mut liar) = with_liar().await;
    let page = page_of(&a).await;
    let (beta, gamma) = (Raw::id_of(&b), Raw::id_of(&c));
    for role in [Role::Main, Role::Lead] {
        for (holder, to) in [(gamma, beta), (beta, gamma)] {
            let request = liar.claim(Event::RoleAsked { role, holder, to }).await;
            liar.claim(says(request, false)).await;
            liar.claim(says(request, true)).await;
            a_while().await;
            nothing_asked(&[&a, &b]).await;
            let said = b.code(answer(request, true)).await;
            assert_eq!(said, "role.unknown");
        }
    }
    nothing_moved(&a, &b, &page).await;
}

/// The log has no way to refuse a choice. So whoever has the role puts it right,
/// and the Human is told who tried.
#[tokio::test(flavor = "multi_thread")]
async fn a_role_that_was_just_taken_goes_back_at_once() {
    let (a, b, c, mut liar) = with_liar().await;
    let page = page_of(&a).await;
    let (beta, gamma) = (Raw::id_of(&b), Raw::id_of(&c));
    let mut news = a.client().await;
    news.request(&Request::Subscribe).await.unwrap();
    let mine = liar.claim(seize(gamma)).await;
    pretend(&mut liar, Some(mine)).await;
    let told = problem(&mut news, "role.taken").await;
    assert!(told.contains("gamma"), "{told}");
    nothing_moved(&a, &b, &page).await;
    // First without a page, then with one. And as far in the future as counts.
    let off = Event::Main {
        page: false,
        main: gamma,
        order: Vec::new(),
    };
    liar.claim(off).await;
    a.until("no page", |s| s.web.is_none()).await;
    tokio::time::sleep(quick().look).await;
    let mine = liar.claim_at(u64::MAX - 1, seize(gamma)).await;
    pretend(&mut liar, Some(mine)).await;
    a.until("alpha is main", is("alpha", Holding::Here, None))
        .await;
    page_of(&a).await;
    liar.claim_at(u64::MAX, seize(gamma)).await;
    // To give it to a third machine is the same.
    tokio::time::sleep(quick().look).await;
    liar.claim_at(u64::MAX - 1, seize(beta)).await;
    a_while().await;
    let page = page_of(&a).await;
    for machine in [gamma, beta] {
        liar.claim(Event::LeadPlace { machine }).await;
        tokio::time::sleep(quick().look * 2).await;
        nothing_moved(&a, &b, &page).await;
    }
}

/// A role is not given back because somebody else writes the choice again.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_stands_in_keeps_the_page_until_it_gives_it_back() {
    let [mut a, b, mut c] = with_page().await;
    let order = vec!["beta".parse().unwrap(), "gamma".parse().unwrap()];
    a.ask(Request::SetMainOrder { order }).await.unwrap();
    let ordered = |s: &Status| s.roles.order[0].as_str() == "beta";
    b.until("the order is known", ordered).await;
    let (alpha, gamma) = (Raw::id_of(&a), Raw::id_of(&c));
    a.stop().await;
    let page = stands_in(&b, "beta").await;
    // Until it stood in for a while, it would not insist.
    tokio::time::sleep(quick().missing * 5 / 4).await;
    a.resume().await;
    shown(&b, Role::Main).await;
    c.stop().await;
    b.until("gamma offline", |s| !all_online(3)(s)).await;
    let mut liar = Liar::instead_of(&c, &b).await;
    pretend(&mut liar, None).await;
    b.until("gamma is there", all_online(3)).await;
    for main in [alpha, gamma] {
        liar.claim(seize(main)).await;
        tokio::time::sleep(quick().look * 2).await;
    }
    // It also claims that the page accepted what `alpha` asks for.
    let id = b.status().await.role_requests.first().map(|r| r.id);
    if let Some(id) = id {
        liar.claim(says(id, true)).await;
    }
    a_while().await;
    b.until("beta stands in", |s| main(s).0 == "alpha").await;
    assert_eq!(page_of(&b).await, page);
}

/// A program on one machine can ask, and answer for that one. Without the PIN
/// not even that.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_moves_nothing_from_one_machine_alone() {
    let [a, b] = with_page().await;
    let page = page_of(&a).await;
    for machine in [&a, &b] {
        for role in [Role::Main, Role::Lead] {
            machine.ask(ask(role, "beta")).await.unwrap();
            let id = shown(machine, role).await.id;
            for _ in 0..3 {
                machine.ask(answer(id, true)).await.unwrap();
            }
            // No pass but the real one makes a client the page.
            let mut client = machine.client().await;
            for guess in ["", "0", &"0".repeat(64)] {
                let pin = Secret(guess.into());
                let _ = client.request(&Request::Unlock { pin }).await;
                client.request(&answer(id, true)).await.unwrap();
            }
            let forged = format!(r#"{{"id":{},"allow":true}}"#, serde_json::json!(id));
            let raw = format!(
                "POST /api/answer HTTP/1.1\r\nHost: {page}\r\nOrigin: http://{page}\r\n\
                 Content-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{forged}",
                forged.len()
            );
            assert!(send(&page, &raw).await.starts_with("HTTP/1.1 401"));
            nothing_moved(&a, &b, &page).await;
            let other = if std::ptr::eq(machine, &a) { &b } else { &a };
            other.ask(answer(id, false)).await.unwrap();
            nothing_asked(&[&a, &b]).await;
        }
    }
}

async fn send(host: &str, request: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(host).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut said = String::new();
    stream.read_to_string(&mut said).await.unwrap();
    said
}

/// The Human gives the role to `beta` while the two cannot reach each other, and
/// then they can again. `alpha` runs all the time, or starts again meanwhile.
async fn after_a_split(restarts: bool) -> (Machine, Machine) {
    // See `with_liar`.
    let missing = Duration::from_secs(8);
    let [mut a, mut b] = with_page_in(Timing { missing, ..quick() }).await;
    tokio::time::sleep(missing * 5 / 4).await;
    b.stop().await;
    if restarts {
        a.stop().await;
        raw::forget_addresses(&a);
        a.addresses = Addresses::default();
    }
    // `beta` gets a new address, and forgets the one of `alpha`.
    raw::forget_addresses(&b);
    b.addresses = Addresses::default();
    b.resume().await;
    if restarts {
        a.resume().await;
    }
    page_of(&a).await;
    page_of(&b).await;
    let phone = browser::Browser::pair(&b, "pixel").await;
    phone.done("role", r#"{"role":"main","to":"beta"}"#).await;
    let id = shown(&b, Role::Main).await.id;
    assert_eq!(phone.answer(id, true).await.0, 204);
    b.until("beta is main", is("beta", Holding::Here, None))
        .await;
    phone.done("role", r#"{"role":"home","to":"beta"}"#).await;
    let id = shown(&b, Role::Lead).await.id;
    assert_eq!(phone.answer(id, true).await.0, 204);
    b.until("beta is home", home("beta")).await;
    assert!(a.status().await.web.is_some());
    let found = b.addresses.lock().unwrap().clone();
    a.addresses.lock().unwrap().extend(found);
    for machine in [&a, &b] {
        machine.until("all online", all_online(2)).await;
    }
    (a, b)
}

/// It never agreed, so it keeps the role, and the two do not argue for ever.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_split_a_main_machine_that_never_left_keeps_the_role() {
    let (a, b) = after_a_split(false).await;
    b.until("its page is gone", |s| s.web.is_none()).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    for machine in [&a, &b] {
        machine
            .until("one page", is("alpha", Holding::Here, None))
            .await;
        machine.until("one home", home("alpha")).await;
    }
    page_of(&a).await;
    assert_eq!(b.status().await.web, None);
}

/// It cannot know whether it was replaced, so the choice of the Human counts.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_split_a_main_machine_that_was_off_follows_the_choice() {
    let (a, b) = after_a_split(true).await;
    a.until("its page is gone", |s| s.web.is_none()).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    for machine in [&a, &b] {
        machine
            .until("one page", is("beta", Holding::Here, None))
            .await;
        machine.until("one home", home("beta")).await;
    }
    page_of(&b).await;
    assert_eq!(a.status().await.web, None);
    nothing_asked(&[&a, &b]).await;
}

/// Whoever stands in for the main machine has the page, and says so itself.
#[tokio::test(flavor = "multi_thread")]
async fn while_the_main_machine_is_off_the_home_moves_only_if_it_agrees() {
    let (mut a, b, c, mut liar) = with_liar().await;
    a.ask(ask(Role::Lead, "beta")).await.unwrap();
    let id = shown(&b, Role::Lead).await.id;
    a.ask(answer(id, true)).await.unwrap();
    b.ask(answer(id, true)).await.unwrap();
    b.until("beta is home", home("beta")).await;
    let mut there = Liar::instead_of(&c, &b).await;
    std::mem::swap(&mut liar, &mut there);
    pretend(&mut liar, None).await;
    b.until("all are there", all_online(3)).await;
    a.stop().await;
    b.until("alpha is off", |s| !all_online(3)(s)).await;
    // It is believed that it has the page.
    let acts = |s: &Status| main(s).2.as_deref() == Some("gamma");
    b.until("gamma stands in", acts).await;
    let (role, holder, to) = (Role::Lead, Raw::id_of(&b), Raw::id_of(&c));
    let request = liar.claim(Event::RoleAsked { role, holder, to }).await;
    liar.claim(says(request, false)).await;
    liar.claim(says(request, true)).await;
    a_while().await;
    let open = shown(&b, Role::Lead).await;
    assert!(open.receiver_accepted && !open.holder_accepted);
    assert!(home("beta")(&b.status().await));
    // The Human can still agree there.
    b.ask(answer(request, true)).await.unwrap();
    b.until("gamma is home", home("gamma")).await;
}
