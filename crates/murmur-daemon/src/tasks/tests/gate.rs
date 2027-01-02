//! One check of one task, from any machine of the Human, and never by an agent.

use murmur_proto::{Check, GateSet};

use super::{flow::code, *};

fn ask(task: Option<&str>, check: Check, set: Option<GateSet>) -> Request {
    Request::Task(TaskAsk::Gate {
        task: task.map(Into::into),
        project: task.is_none().then(|| "SHOP".into()),
        check,
        set,
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_passes_a_check_once_and_its_agent_hears_it() {
    let (a, b, _plane) = shop(timing()).await;
    let key = begun(&a, &b).await;
    let once = Some(GateSet::Once);
    let order = a.ask(ask(Some(&key), Check::Order, once)).await;
    assert_eq!(code(order), "task.gate", "it is past this one");
    a.ask(ask(None, Check::Review, once)).await.unwrap();
    b.until("the check", |status| {
        status.tasks.iter().any(|one| !one.place.gates.is_empty())
    })
    .await;
    b.works("s-api", false).await;
    let told = b.woken("s-api").await;
    assert!(
        told.contains("pass \"Review by another agent\" once"),
        "{told}"
    );
    b.act(agent("api"), finish(&key)).await.unwrap();
    a.until("it is done without a review", |status| {
        status
            .tasks
            .iter()
            .all(|one| one.key != key || one.state == TaskState::Done)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn to_check_less_needs_the_human_and_their_pin() {
    let (a, b, _plane) = shop(timing()).await;
    let key = begun(&a, &b).await;
    let off = || ask(Some(&key), Check::Review, Some(GateSet::Off));
    let on = || ask(Some(&key), Check::YouFinish, Some(GateSet::On));
    let as_act = TaskAct::Gate {
        task: key.clone(),
        check: Check::Review,
        set: Some(GateSet::Off),
    };
    // There is no way around the PIN.
    for from in [agent("one"), Sender::User] {
        assert!(a.act(from, as_act.clone()).await.is_err());
    }
    let here = a.place.lock().unwrap().clone();
    for place in [
        Place::Agent,
        Place::Terminal("another".into()),
        Place::Nowhere,
    ] {
        *a.place.lock().unwrap() = place;
        assert!(code(a.ask(off()).await).starts_with("login."));
        assert!(code(a.ask(on()).await).starts_with("login."));
    }
    *a.place.lock().unwrap() = here;
    let pin = || Secret("482915".into());
    let set = Request::SetPin {
        current: None,
        new: Some(pin()),
        password: Some(Secret(PASSWORD.into())),
    };
    a.ask(set).await.unwrap();
    assert_eq!(code(a.ask(off()).await), "control.locked");
    let mut human = Client::connect(&socket(&a.folder)).await.unwrap();
    human
        .request(&Request::Unlock { pin: pin() })
        .await
        .unwrap();
    human.request(&off()).await.unwrap();
    b.until("it is off", |status| {
        let mut tasks = status.tasks.iter();
        tasks.any(|one| !status.settings.rules_at(one).has(Check::Review))
    })
    .await;
}
