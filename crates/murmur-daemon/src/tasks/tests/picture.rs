//! The way of work of a project, from every machine of the Human.

use murmur_proto::{Failure, Stage, StuckWhy, TaskFlows, Turn, Wanted};

use super::{shop::room, *};

async fn flows(machine: &Machine, project: Option<&str>) -> TaskFlows {
    let ask = TaskAsk::Flow {
        project: project.map(Into::into),
    };
    match machine.ask(Request::Task(ask)).await.unwrap() {
        Reply::Flows(flows) => flows,
        other => panic!("{other:?}"),
    }
}

/// The one task that there is: its stage and whose turn it is.
fn place(flows: &TaskFlows) -> Option<(Stage, Option<Turn>)> {
    let stages = &flows.projects.first()?.stages;
    let mut tasks = stages
        .iter()
        .flat_map(|stage| stage.tasks.iter().map(move |task| (stage.stage, task)));
    tasks.next().map(|(stage, task)| (stage, task.turn.clone()))
}

async fn until(machine: &Machine, stage: Stage, turn: Option<Turn>) -> TaskFlows {
    let search = async {
        loop {
            let flows = flows(machine, None).await;
            if place(&flows) == Some((stage, turn.clone())) {
                return flows;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    match timeout(PATIENCE, search).await {
        Ok(flows) => flows,
        Err(_) => panic!(
            "never {stage:?}, {turn:?}: {:#?}",
            flows(machine, None).await
        ),
    }
}

fn of(name: &str) -> Option<Turn> {
    let agent = name.parse().unwrap();
    Some(Turn::Agent { agent })
}

#[tokio::test(flavor = "multi_thread")]
async fn both_machines_show_a_task_on_its_way() {
    let (a, b, plane) = shop(timing()).await;
    let empty = flows(&b, Some("shop")).await;
    assert_eq!(empty.projects.len(), 1);
    assert_eq!(empty.lead.as_ref().unwrap().to_string(), "one@alpha");
    assert!(
        empty.projects[0]
            .stages
            .iter()
            .all(|stage| stage.count == 0)
    );
    assert!(flows(&b, Some("OTHER")).await.projects.is_empty());

    let key = begun(&a, &b).await;
    for machine in [&a, &b] {
        let flows = until(machine, Stage::InWork, of("api@beta")).await;
        let people = &flows.projects[0].people;
        let doing = people.iter().find(|one| one.agent.agent.as_str() == "api");
        assert_eq!(doing.unwrap().doing, [key.as_str()]);
        assert!(people.iter().all(|one| !one.away));
        assert!(flows.at.is_some() && flows.problem.is_none(), "{flows:?}");
    }
    b.act(agent("api"), finish(&key)).await.unwrap();
    for machine in [&a, &b] {
        until(machine, Stage::Review, of("eye@beta")).await;
    }
    plane.change(&key, |task| task.info.state = TaskState::Done);
    until(&a, Stage::Done, None).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_waits_for_the_human_and_who_is_away_is_in_it() {
    let timing = Timing {
        missing: Duration::ZERO,
        ..timing()
    };
    let (a, b, _plane) = shop(timing).await;
    change(
        &a,
        Change::RoomFinisher {
            finisher: murmur_proto::Finisher::Human,
        },
    );
    let key = begun(&a, &b).await;
    b.ends("s-api").await;
    let search = async {
        loop {
            let flows = flows(&a, None).await;
            let flow = &flows.projects[0];
            // A look at the moment in which it goes can have only one of them.
            let is_stuck = flow.stuck.iter().any(|one| one.why == StuckWhy::Away);
            if is_stuck && flow.people.iter().any(|one| one.away) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(PATIENCE, search).await.expect("away");
    let result = TaskAct::Finish {
        task: key.clone(),
        result: "Cards work.".into(),
        checked: "Paid with one.".into(),
    };
    a.act(Sender::User, result).await.unwrap();
    until(&b, Stage::Review, of("eye@beta")).await;
    b.act(agent("eye"), proof(&key)).await.unwrap();
    let flows = until(&b, Stage::You, Some(Turn::You)).await;
    let yours = &flows.projects[0].for_you;
    assert_eq!(
        (yours[0].key.as_str(), yours[0].what),
        (key.as_str(), Wanted::Finish)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_tasks_it_says_why_and_without_plane_it_keeps_what_it_knew() {
    let (a, _b) = room(&Addresses::default(), timing()).await;
    let off = flows(&a, None).await;
    assert!(off.projects.is_empty());
    assert_eq!(off.problem.unwrap().code, "task.off");

    let (a, b, plane) = shop(timing()).await;
    begun(&a, &b).await;
    let before = until(&a, Stage::InWork, of("api@beta")).await;
    plane.fail(Failure {
        code: "plane.unreachable".into(),
        message: "Plane does not answer".into(),
        why: String::new(),
        fix: String::new(),
    });
    let search = async {
        loop {
            let flows = flows(&a, None).await;
            if flows.problem.is_some() {
                return flows;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let old = timeout(PATIENCE, search).await.expect("the problem");
    assert_eq!(place(&old), place(&before));
    assert!(old.at.is_some());
}
