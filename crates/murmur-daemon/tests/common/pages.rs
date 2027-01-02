//! Machines of one Human, which all answer for one page.

use std::time::Duration;

use murmur_daemon::Timing;
use murmur_proto::{PageAsk, Request, RoleFacts, Status};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

use super::{Addresses, Machine, PASSWORD, PATIENCE, all_online};

/// Everything in a test stands still at once if the computer that runs it does,
/// which took over 3 seconds in a release. Nobody replaced anybody meanwhile, so
/// that is no sleep. What a sleeping machine forgets has tests of its own.
pub fn quick() -> Timing {
    Timing {
        look: Duration::from_millis(300),
        missing: Duration::from_secs(3),
        asleep: Duration::from_secs(60),
        own_net: Duration::from_secs(1),
        page_gone: Duration::from_secs(1),
        page_steady: Duration::from_secs(2),
        ..Timing::default()
    }
}

/// Machines of one Human, named `alpha`, `beta` and `gamma`.
pub async fn machines<const N: usize>() -> [Machine; N] {
    machines_in(quick()).await
}

pub async fn machines_in<const N: usize>(timing: Timing) -> [Machine; N] {
    let addresses = Addresses::default();
    let mut all = Vec::new();
    for name in ["alpha", "beta", "gamma"].into_iter().take(N) {
        let machine = Machine::start_timed(&addresses, timing).await;
        match all.is_empty() {
            true => machine.create(name).await,
            false => _ = machine.join(name, PASSWORD).await.unwrap(),
        }
        all.push(machine);
    }
    for machine in &all {
        machine.until("all online", all_online(N)).await;
    }
    all.try_into().ok().unwrap()
}

pub async fn turn(machine: &Machine, enabled: bool) {
    machine.ask(Request::SetWeb { enabled }).await.unwrap();
}

pub async fn move_to(machine: &Machine, name: Option<&str>) {
    let to = name.map(|name| name.parse().unwrap());
    let request = Request::Page(PageAsk::Move { to });
    machine.ask(request).await.unwrap();
}

/// Which machine serves the page, as this one knows.
pub fn serves(status: &Status) -> Option<&str> {
    let machine = status.roles.page.as_ref()?.machine.as_ref();
    machine.map(|name| name.as_str())
}

pub fn is_served_by(name: &str) -> impl Fn(&Status) -> bool {
    move |status| serves(status) == Some(name)
}

/// Until all of these agree on who serves the page.
pub async fn until_served(machines: &[&Machine], name: &str) {
    for machine in machines {
        let what = format!("{name} serves the page");
        machine.until(&what, is_served_by(name)).await;
    }
}

/// The part of a machine in the roles, as `seen_by` knows it.
pub async fn facts(seen_by: &Machine, name: &str) -> RoleFacts {
    let status = seen_by.status().await;
    let mut machines = status.machines.into_iter();
    let found = machines.find(|machine| machine.name.as_str() == name);
    found.unwrap().facts.unwrap().roles.unwrap_or_default()
}

pub fn host(url: &str) -> String {
    url["http://".len()..].trim_end_matches('/').to_owned()
}

pub async fn page_of(machine: &Machine) -> String {
    let status = machine.until("page on", |s| s.web.is_some()).await;
    host(&status.web.unwrap())
}

/// What a browser gets there.
pub async fn open(host: &str, path: &str) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(host).await?;
    let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await?;
    Ok(answer)
}

pub async fn until_signpost(host: &str, to: &str) -> String {
    let search = async {
        loop {
            if let Ok(page) = open(host, "/").await
                && page.contains(&format!("{to} serves the page"))
            {
                return page;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let found = tokio::time::timeout(PATIENCE, search).await;
    found.unwrap_or_else(|_| panic!("no signpost to {to}"))
}

/// The group of the own machines comes together a moment after the room.
pub async fn until_one_group(all: &[&Machine]) {
    let knows_all = |status: &Status| {
        let page = status.roles.page.as_ref();
        page.is_some_and(|page| page.machines.iter().filter(|one| one.able).count() == all.len())
    };
    for machine in all {
        machine.until("all can serve the page", knows_all).await;
    }
}

/// The page is on in `alpha`, and everybody knows.
pub async fn with_page<const N: usize>() -> [Machine; N] {
    with_page_in(quick()).await
}

pub async fn with_page_in<const N: usize>(timing: Timing) -> [Machine; N] {
    let all = machines_in::<N>(timing).await;
    until_one_group(&all.iter().collect::<Vec<_>>()).await;
    // Whoever had it first keeps it, except that the group began anew.
    tokio::time::sleep(quick().look * 3).await;
    if serves(&all[0].status().await) != Some("alpha") {
        move_to(&all[0], Some("alpha")).await;
        until_served(&all.iter().collect::<Vec<_>>(), "alpha").await;
        move_to(&all[0], None).await;
    }
    until_served(&all.iter().collect::<Vec<_>>(), "alpha").await;
    // The others look at that at their next turn.
    tokio::time::sleep(quick().look * 2).await;
    all
}

pub fn role_facts(status: &Status, name: &str) -> Option<RoleFacts> {
    let is_it = |machine: &&murmur_proto::MachineInfo| machine.name.as_str() == name;
    let machine = status.machines.iter().find(is_it)?;
    machine.facts.clone()?.roles
}
