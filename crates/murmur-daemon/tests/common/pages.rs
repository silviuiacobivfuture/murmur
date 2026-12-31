//! Machines of one Human that share one page.

use std::time::Duration;

use murmur_daemon::Timing;
use murmur_proto::{Holding, Request, RoleFacts, Status};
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
        calm: Duration::from_secs(2),
        ..Timing::default()
    }
}

/// Machines of one Human, named `alpha`, `beta` and `gamma`.
pub async fn machines<const N: usize>() -> [Machine; N] {
    machines_in(quick()).await
}

/// As a version left them that turned on no page by itself.
pub async fn old_machines<const N: usize>() -> [Machine; N] {
    machines_with(quick(), false).await
}

/// Creates a room as an older version did, which turned on no page: as if the
/// Human wanted none, which is forgotten again.
pub async fn as_before(machine: &Machine, create: impl Future<Output = ()>) {
    let file = machine.folder.path().join("data").join("page_off.json");
    std::fs::write(&file, "true").unwrap();
    create.await;
    std::fs::remove_file(file).unwrap();
}

pub async fn machines_in<const N: usize>(timing: Timing) -> [Machine; N] {
    machines_with(timing, true).await
}

async fn machines_with<const N: usize>(timing: Timing, page: bool) -> [Machine; N] {
    let addresses = Addresses::default();
    let mut all = Vec::new();
    for name in ["alpha", "beta", "gamma"].into_iter().take(N) {
        let machine = Machine::start_timed(&addresses, timing).await;
        match all.is_empty() {
            true if page => machine.create(name).await,
            true => as_before(&machine, machine.create(name)).await,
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

/// What a machine says about its main one: name, state, and who stands in.
pub fn main(status: &Status) -> (String, Holding, Option<String>) {
    let main = status.roles.main.clone().unwrap();
    let standing_in = main.standing_in.map(|name| name.to_string());
    (main.machine.to_string(), main.state, standing_in)
}

pub fn is(name: &str, state: Holding, other: Option<&str>) -> impl Fn(&Status) -> bool {
    let wanted = (name.to_owned(), state, other.map(ToOwned::to_owned));
    move |status| status.roles.main.is_some() && main(status) == wanted
}

/// The part of a machine in the roles, as `seen_by` knows it.
pub async fn facts(seen_by: &Machine, name: &str) -> RoleFacts {
    let status = seen_by.status().await;
    let mut machines = status.machines.into_iter();
    let found = machines.find(|machine| machine.name.as_str() == name);
    found.unwrap().facts.unwrap().roles.unwrap_or_default()
}

/// The page of a machine that stands in, once it says so. A main machine that
/// comes back a moment before that finds nobody, and keeps its page.
pub async fn stands_in(machine: &Machine, name: &str) -> String {
    let page = page_of(machine).await;
    until_serving(machine, name).await;
    page
}

/// Waits until a machine says that it serves the page, as `seen_by` knows it.
/// That a page is on or a main machine is there can be known a moment before.
pub async fn until_serving(seen_by: &Machine, name: &str) {
    let says_so = |status: &Status| {
        let mut machines = status.machines.iter();
        let found = machines.find(|machine| machine.name.as_str() == name);
        let facts = found.and_then(|machine| machine.facts.as_ref());
        facts.is_some_and(|facts| facts.roles.as_ref().is_some_and(|roles| roles.serving))
    };
    seen_by
        .until(&format!("{name} says that it serves"), says_so)
        .await;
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
                && page.contains(&format!("The page is on {to} now"))
            {
                return page;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let found = tokio::time::timeout(PATIENCE, search).await;
    found.unwrap_or_else(|_| panic!("no signpost to {to}"))
}

/// The page is on in `alpha`, and everybody knows.
pub async fn with_page<const N: usize>() -> [Machine; N] {
    with_page_in(quick()).await
}

pub async fn with_page_in<const N: usize>(timing: Timing) -> [Machine; N] {
    let all = machines_in::<N>(timing).await;
    turn(&all[0], true).await;
    for machine in &all {
        let known = |s: &Status| s.roles.page_url.is_some();
        machine.until("the page is known", known).await;
        machine
            .until("alpha is main", is("alpha", Holding::Here, None))
            .await;
        // It says so only once it is sure that nobody stands in for it.
        until_serving(machine, "alpha").await;
    }
    // The others look at that at their next turn.
    tokio::time::sleep(quick().look * 2).await;
    all
}

pub fn role_facts(status: &Status, name: &str) -> Option<RoleFacts> {
    let is_it = |machine: &&murmur_proto::MachineInfo| machine.name.as_str() == name;
    let machine = status.machines.iter().find(is_it)?;
    machine.facts.clone()?.roles
}
