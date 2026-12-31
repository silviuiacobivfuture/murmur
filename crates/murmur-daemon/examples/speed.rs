//! Measures what a Human or an agent waits for, with daemons that are processes
//! of their own on this computer. Run it with `--release`.
//!
//! - `speed node <folder> <peers>` runs a daemon until its input closes. The
//!   daemons that share the folder `peers` find each other.
//! - `speed fill <folder> <machines> <agents> <messages>` makes a room of
//!   daemons that run in `<folder>/m1` and so on, with agents on each machine.
//! - `speed probe <folder> <rounds>` prints how long requests take.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    env, fs,
    future::Future,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use murmur_client::Client;
use murmur_core::Policy;
use murmur_daemon::{Config, Network, Timing, run};
use murmur_proto::{Activity, Reply, Request, Scope, Secret, Sender, Status};
use tokio::{io::AsyncReadExt, time::sleep};

const PASSWORD: &str = "correct horse battery";
const PAUSE: Duration = Duration::from_millis(20);
/// After this long, the others were found or are not there.
const SEARCH: Duration = Duration::from_secs(20);

#[tokio::main]
async fn main() {
    let arguments: Vec<_> = env::args().skip(1).collect();
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    let number = |text: &str| text.parse().expect("a number");
    match arguments.as_slice() {
        ["node", folder, peers] => node(Path::new(folder), Path::new(peers)).await,
        ["fill", folder, machines, agents, messages] => {
            let folder = Path::new(folder);
            fill(folder, number(machines), number(agents), number(messages)).await;
        }
        ["probe", folder, rounds] => probe(Path::new(folder), number(rounds)).await,
        _ => {
            eprintln!("usage: speed node <folder> <peers>");
            eprintln!("       speed fill <folder> <machines> <agents> <messages>");
            eprintln!("       speed probe <folder> <rounds>");
            std::process::exit(2);
        }
    }
}

async fn node(folder: &Path, peers: &Path) {
    let addresses: Arc<Mutex<Vec<SocketAddr>>> = Arc::default();
    let config = Config {
        find_place: Some(std::sync::Arc::new(|_| {
            murmur_client::place::Place::Terminal("tests".into())
        })),
        socket: folder.join("daemon.sock"),
        folder: folder.join("data"),
        network: Network::Fixed(addresses.clone()),
        updater: None,
        starter: None,
        terminal: None,
        find_claude: None,
        find_tools: None,
        timing: Timing::default(),
        version: murmur_daemon::VERSION.into(),
        news: None,
        program: None,
        speaker: None,
    };
    fs::create_dir_all(peers).unwrap();
    let own = peers.join(folder.file_name().unwrap());
    tokio::spawn(meet(addresses, own, peers.to_owned()));
    let input_closed = async {
        let mut byte = [0];
        while matches!(tokio::io::stdin().read(&mut byte).await, Ok(1)) {}
    };
    if let Err(error) = run(config, input_closed).await {
        eprintln!("{}", murmur_core::render(&error));
        std::process::exit(1);
    }
}

/// Tells the other daemons where this one is, and learns where they are.
async fn meet(addresses: Arc<Mutex<Vec<SocketAddr>>>, own: PathBuf, peers: PathBuf) {
    let started = Instant::now();
    while started.elapsed() < SEARCH {
        let first = addresses.lock().unwrap().first().copied();
        if let Some(address) = first {
            fs::write(&own, address.to_string()).unwrap();
            let all = fs::read_dir(&peers).unwrap();
            let all = all.filter_map(|file| fs::read_to_string(file.ok()?.path()).ok());
            let others = all.filter_map(|text| text.parse().ok());
            let others = others.filter(|other| *other != address);
            *addresses.lock().unwrap() = [address].into_iter().chain(others).collect();
        }
        sleep(PAUSE).await;
    }
}

fn socket(folder: &Path, machine: usize) -> PathBuf {
    folder.join(format!("m{machine}/daemon.sock"))
}

async fn connect(folder: &Path, machine: usize) -> Client {
    let socket = socket(folder, machine);
    loop {
        if let Ok(client) = Client::connect(&socket).await {
            return client;
        }
        sleep(PAUSE).await;
    }
}

async fn status(client: &mut Client) -> Status {
    match client.request(&Request::Status).await.unwrap() {
        Reply::Status(status) => status,
        other => panic!("unexpected {other:?}"),
    }
}

async fn until(client: &mut Client, done: impl Fn(&Status) -> bool) {
    while !done(&status(client).await) {
        sleep(PAUSE).await;
    }
}

fn claude(machine: usize, agent: usize) -> String {
    format!("00000000-0000-4000-8000-{machine:06}{agent:06}")
}

fn say(to: &str, text: String) -> Request {
    Request::Send {
        from: Sender::User,
        to: to.parse().unwrap(),
        text,
        files: vec![],
        reply_to: None,
        next: String::new(),
        together: false,
        why: String::new(),
    }
}

async fn fill(folder: &Path, machines: usize, agents: usize, messages: usize) {
    let mut clients = Vec::new();
    for machine in 1..=machines {
        clients.push(connect(folder, machine).await);
    }
    let name = |machine: usize| format!("m{machine}");
    let create = Request::CreateRoom {
        room: "home".parse().unwrap(),
        machine: name(1).parse().unwrap(),
        password: Some(Secret(PASSWORD.into())),
        another: false,
        pin: murmur_proto::FirstPin::None,
    };
    clients[0].request(&create).await.unwrap();
    for machine in 2..=machines {
        let through = fs::read_to_string(folder.join("peers/m1")).unwrap();
        let join = Request::Join {
            through: through.parse().unwrap(),
            machine: name(machine).parse().unwrap(),
            password: Secret(PASSWORD.into()),
            room: None,
            another: false,
        };
        clients[machine - 1].request(&join).await.unwrap();
    }
    for client in &mut clients {
        let all_online = |s: &Status| s.machines.iter().filter(|m| m.online).count() == machines;
        until(client, all_online).await;
    }
    // Only with a PIN can messages pass without asking.
    let pin = || Secret("4711".into());
    let set = Request::SetPin {
        current: None,
        new: Some(pin()),
        password: Some(Secret(PASSWORD.into())),
    };
    clients[0].request(&set).await.unwrap();
    for (index, client) in clients.iter_mut().enumerate() {
        let machine = index + 1;
        until(client, |status: &Status| status.pin_set).await;
        client
            .request(&Request::Unlock { pin: pin() })
            .await
            .unwrap();
        let policy = Request::SetPolicy {
            scope: Scope::Machine(name(machine).parse().unwrap()),
            policy: Some(Policy::Auto),
        };
        client.request(&policy).await.unwrap();
        for agent in 1..=agents {
            let enable = Request::EnableAgent {
                claude_session: claude(machine, agent),
                name: Some(format!("a{machine}-{agent}").parse().unwrap()),
                title: None,
                folder: "/tmp".into(),
                switch: false,
            };
            client.request(&enable).await.unwrap();
        }
    }
    let all = machines * agents;
    let everybody = |s: &Status| s.machines.iter().map(|m| m.agents.len()).sum::<usize>() == all;
    until(&mut clients[0], everybody).await;
    // Each message is received at the next turn, as it is by agents at work.
    for n in 0..messages {
        let (machine, agent) = (n % machines + 1, n / machines % agents + 1);
        let to = format!("a{machine}-{agent}@m{machine}");
        let text = format!("{n} {}", "Something that one says to another. ".repeat(8));
        let from = (n / 7) % machines;
        clients[from].request(&say(&to, text)).await.unwrap();
        let receive = Request::Receive {
            claude_session: claude(machine, agent),
        };
        clients[machine - 1].request(&receive).await.unwrap();
    }
    for machine in 1..=machines {
        for agent in 1..=agents {
            let claude_session = claude(machine, agent);
            let receive = Request::Receive { claude_session };
            clients[machine - 1].request(&receive).await.unwrap();
        }
    }
    println!("sent {messages}");
}

/// Prints the median and the slowest of a tenth of `rounds`.
async fn measure<T, F: Future<Output = T>>(
    what: &str,
    rounds: usize,
    mut action: impl FnMut(usize) -> F,
) {
    let mut samples = Vec::with_capacity(rounds);
    for round in 0..rounds {
        let started = Instant::now();
        action(round).await;
        samples.push(started.elapsed());
    }
    show(what, samples);
}

fn show(what: &str, mut samples: Vec<Duration>) {
    samples.sort_unstable();
    let at = |part: usize| samples[samples.len() * part / 100].as_micros();
    println!("{what}\t{}\t{}", at(50), at(90));
}

async fn probe(folder: &Path, rounds: usize) {
    let client = tokio::sync::Mutex::new(connect(folder, 1).await);
    until(&mut *client.lock().await, |s| {
        s.machines.iter().all(|m| m.online)
    })
    .await;
    // Whatever the machines had to tell each other first.
    sleep(Duration::from_secs(3)).await;
    println!("what\tp50 µs\tp90 µs");
    let ask = async |request: Request| client.lock().await.request(&request).await.unwrap();
    measure("connect", rounds, |_| connect(folder, 1)).await;
    let history = || Request::History {
        before: None,
        limit: 50,
        with: None,
    };
    let turn = |working| Request::Turn {
        claude_session: claude(1, 1),
        working,
        by_user: true,
        activity: Some("Working".into()),
        title: None,
        answer: None,
        end: None,
    };
    measure("status", rounds, |_| ask(Request::Status)).await;
    measure("inbox", rounds, |_| ask(Request::Inbox)).await;
    measure("history", rounds, |_| ask(history())).await;
    measure("turn", rounds, |round| ask(turn(round % 2 == 0))).await;
    measure("copy", rounds, |round| {
        let text = format!("clip {round}");
        ask(Request::CopyText { text })
    })
    .await;
    messages(folder, rounds).await;
}

/// From the request to send until the agent on another machine has the message,
/// and until a screen there is told of it.
async fn messages(folder: &Path, rounds: usize) {
    let (mut sender, mut receiver) = (connect(folder, 1).await, connect(folder, 2).await);
    let mut screen = connect(folder, 2).await;
    let (mut sent, mut received, mut shown) = (Vec::new(), Vec::new(), Vec::new());
    for round in 0..rounds {
        let mut next = screen.request(&Request::Subscribe).await.unwrap();
        // Alone it is measured at rest, as it usually is.
        sleep(Duration::from_millis(50)).await;
        let wait = Request::Wait {
            claude_session: claude(2, 1),
        };
        let to = "a2-1@m2";
        let request = say(to, format!("round {round}"));
        let wait = async {
            let reply = receiver.request(&wait).await.unwrap();
            assert!(matches!(reply, Reply::Items { items } if !items.is_empty()));
            Instant::now()
        };
        let send = async {
            sleep(Duration::from_millis(20)).await;
            let started = Instant::now();
            sender.request(&request).await.unwrap();
            (started, Instant::now())
        };
        let show = async {
            while !matches!(next, Reply::Activity(Activity::HistoryChanged)) {
                next = screen.next().await.unwrap();
            }
            Instant::now()
        };
        let ((started, done), arrived, seen) = tokio::join!(send, wait, show);
        sent.push(done - started);
        received.push(arrived - started);
        shown.push(seen - started);
        screen = connect(folder, 2).await;
    }
    show("send", sent);
    show("message to agent", received);
    show("message to screen", shown);
}
