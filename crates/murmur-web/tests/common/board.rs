//! Tasks, a Plane, machines with different versions, and a new version. For the
//! tests of the page and, by its path, for those of the window.
#![allow(dead_code)]

#[path = "board/replies.rs"]
mod replies;

use std::time::{SystemTime, UNIX_EPOCH};

use murmur_core::{Address, Label};
use murmur_proto::{
    Failure, Finisher, MachineVersion, Mark, MemberInfo, PlaneId, PlaneInfo, PlanePerson,
    ProjectInfo, Release, Status, TaskInfo, TaskState, TaskWish, TeamInfo, TeamRole, TeamSettings,
    Update, UpdateNotice, Versions, Waiting,
};

pub use replies::answer;

pub const ADDRESS: &str = "https://plane.example.com";
/// The only one that opens anything.
pub const KEY: &str = "plane_api_made-up";
/// The same, of the Human's own account.
pub const OWN_KEY: &str = "plane_api_my-own";
const MINUTE: u64 = 60_000;

fn ago(minutes: u64) -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_millis() as u64 - minutes * MINUTE
}

pub fn failure(code: &str, message: &str, why: &str, fix: &str) -> Failure {
    Failure {
        code: code.into(),
        message: message.into(),
        why: why.into(),
        fix: fix.into(),
    }
}

fn label(text: &str) -> Label {
    text.parse().unwrap()
}

fn person(id: &str, name: &str) -> PlanePerson {
    PlanePerson {
        id: PlaneId(id.into()),
        name: name.into(),
    }
}

/// The agents of all machines, wrapped around.
fn agent(status: &Status, n: usize) -> Address {
    let all: Vec<_> = status
        .machines
        .iter()
        .flat_map(|machine| {
            machine.agents.iter().map(|agent| Address {
                agent: agent.name.clone(),
                machine: machine.name.clone(),
            })
        })
        .collect();
    all[n % all.len()].clone()
}

fn info(key: &str, title: &str, team: &str, state: TaskState, minutes: u64) -> TaskInfo {
    TaskInfo {
        key: key.into(),
        title: title.into(),
        team: label(team),
        state,
        marks: Vec::new(),
        worker: None,
        reviewer: None,
        since: ago(minutes),
        sent: true,
        seen: String::new(),
    }
}

fn team(status: &Status, name: &str, first: usize, project: Option<ProjectInfo>) -> TeamInfo {
    let members: Vec<_> = (first..first + 3).map(|n| agent(status, n)).collect();
    let roles = [TeamRole::Worker, TeamRole::Worker, TeamRole::Reviewer];
    let infos = members.iter().zip(roles).map(|(agent, role)| MemberInfo {
        agent: agent.clone(),
        roles: vec![role],
        approval: None,
        // One of them, to show how that looks.
        counts: role == TeamRole::Worker,
    });
    TeamInfo {
        name: label(name),
        settings: Some(TeamSettings {
            members: infos.collect(),
            tasks: project.is_some(),
            projects: project.into_iter().collect(),
            finisher: Finisher::Reviewer,
            ..TeamSettings::default()
        }),
        members,
    }
}

fn project(id: &str, key: &str, name: &str, open: usize) -> ProjectInfo {
    ProjectInfo {
        id: PlaneId(id.into()),
        key: key.into(),
        name: name.into(),
        review: Some("In Review".into()),
        open,
    }
}

pub fn connect(status: &mut Status) {
    let own = status.machines[0].name.to_string();
    let other = status.machines[1].name.to_string();
    status.plane = Some(PlaneInfo {
        address: ADDRESS.into(),
        workspace: "shop".into(),
        account: person("u1", "murmur"),
        you: Some(person("u2", "Ann")),
        asker: Some(own.clone()),
        keepers: vec![own, other],
        at: Some(ago(0)),
        unsent: 0,
        problem: None,
    });
}

/// Two teams with tasks in every state and with every mark.
pub fn tasks(status: &mut Status) {
    use TaskState::{InWork, Later, Review, ToDo};
    connect(status);
    let shop = team(status, "shop", 0, Some(project("p1", "SHOP", "Shop", 8)));
    let web = team(status, "web", 2, Some(project("p2", "WEB", "Website", 3)));
    status.teams = vec![shop, web];
    let who = |n| Some(agent(status, n));
    let marked = |mark, info: TaskInfo| TaskInfo {
        marks: vec![mark],
        ..info
    };
    let waits = "the texts for the price list".to_owned();
    let mut all = vec![
        marked(
            Mark::NeedsFinish,
            info(
                "SHOP-9",
                "Customers get their money back without writing to us",
                "shop",
                Review,
                5,
            ),
        ),
        marked(
            Mark::Foreign,
            info(
                "SHOP-21",
                "The shop shows prices in Swiss francs",
                "shop",
                ToDo,
                64,
            ),
        ),
        marked(
            Mark::AsksYou,
            info(
                "SHOP-12",
                "Customers can pay with their card",
                "shop",
                InWork,
                12,
            ),
        ),
        marked(
            Mark::Waits { what: waits },
            info(
                "SHOP-17",
                "Every page says what the delivery costs",
                "shop",
                InWork,
                180,
            ),
        ),
        marked(
            Mark::Silent,
            info(
                "WEB-3",
                "The home page opens quickly on a phone",
                "web",
                InWork,
                45,
            ),
        ),
        info(
            "WEB-4",
            "Visitors find the opening hours without scrolling",
            "web",
            Review,
            30,
        ),
        info(
            "SHOP-14",
            "The basket is still full tomorrow",
            "shop",
            InWork,
            20,
        ),
        info(
            "SHOP-22",
            "Customers see when their parcel arrives",
            "shop",
            ToDo,
            200,
        ),
        info(
            "WEB-7",
            "People can read the website with a screen reader",
            "web",
            ToDo,
            1_500,
        ),
        info(
            "SHOP-30",
            "Regular customers get a voucher once a year",
            "shop",
            Later,
            9_000,
        ),
    ];
    for (n, worker) in [(0, 0), (2, 0), (3, 1), (4, 2), (5, 3), (6, 1)] {
        all[n].worker = who(worker);
    }
    all[0].reviewer = who(2);
    all[5].reviewer = who(4);
    all[6].sent = false;
    status.tasks = all;
}

/// The newest on the first machine, one behind, one that is away, and Ann's.
pub fn versions(status: &mut Status) {
    let machines = status.machines.iter().enumerate();
    let row = |(n, machine): (usize, &murmur_proto::MachineInfo)| MachineVersion {
        machine: machine.name.clone(),
        version: Some(if n == 0 { "0.4.1" } else { "0.4.0" }.into()),
        is_newest: n == 0,
        online: machine.online,
        since: if machine.online { 0 } else { ago(300) },
        waiting: [0, 3, 1, 0][n % 4],
        human: machine.human.clone().filter(|_| machine.is_foreign),
        update: None,
        went_back: false,
    };
    status.versions = Some(Versions {
        target: "0.4.1".into(),
        machines: machines.map(row).collect(),
        later: false,
        running: false,
    });
}

pub fn notice(status: &mut Status) {
    let own = status.machines.iter().filter(|machine| !machine.is_foreign);
    status.update = Some(UpdateNotice {
        release: Release {
            version: "0.4.1".into(),
            notes: "Tasks open faster.\nA phone keeps its place in long conversations.\nFixed: a message could be shown twice after a machine woke up.".into(),
        },
        machines: own.map(|machine| machine.name.clone()).collect(),
        answer: None,
    });
}

/// What the Human is asked because of these, with since when.
pub fn waiting(status: &Status) -> Vec<(u64, Waiting)> {
    let mut all = Vec::new();
    if let Some(versions) = status.versions.clone() {
        let since = if versions.later { u64::MAX } else { 0 };
        all.push((since, Waiting::Versions { versions }));
    }
    let open = status
        .update
        .clone()
        .filter(|notice| notice.answer.is_none());
    if let Some(notice) = open.filter(|_| status.versions.is_none()) {
        all.push((u64::MAX, Waiting::Update { notice }));
    }
    for task in &status.tasks {
        let wish = match task.marks.first() {
            Some(Mark::Refused { yours: true, .. }) => TaskWish::Refused,
            Some(Mark::NeedsFinish) => TaskWish::Finish,
            Some(Mark::Foreign) => TaskWish::Allow,
            _ => continue,
        };
        let task = task.clone();
        all.push((task.since, Waiting::Task { task, wish }));
    }
    all
}

/// Changes the state by the name of a scene. Whether there is one.
pub fn play(scene: &str, status: &mut Status) -> bool {
    let broken = || {
        failure(
            "plane.unreachable",
            "plane.example.com did not answer",
            "the server is off, or this machine has no network",
            "open it in a browser on this machine",
        )
    };
    match scene {
        "tasks" => tasks(status),
        "plane" => connect(status),
        "plane-broken" => {
            if let Some(plane) = &mut status.plane {
                (plane.problem, plane.at, plane.unsent) = (Some(broken()), Some(ago(40)), 2);
            }
        }
        "human-finishes" => {
            for settings in status.teams.iter_mut().filter_map(|t| t.settings.as_mut()) {
                settings.finisher = Finisher::Human;
            }
        }
        "versions" => versions(status),
        "versions-later" => {
            if let Some(versions) = &mut status.versions {
                versions.later = true;
            }
        }
        "versions-failed" => {
            if let Some(versions) = &mut status.versions {
                (versions.running, versions.machines[1].update) = (
                    false,
                    Some(Update::Failed(failure(
                        "update.disk_full",
                        "there is no room for the new version",
                        "it needs 60 MB, and 12 MB are free",
                        "free some space there, and try again",
                    ))),
                );
            }
        }
        "notice" => notice(status),
        _ => return false,
    }
    true
}
