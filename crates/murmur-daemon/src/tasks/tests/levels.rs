//! How strictly a project is checked, asked for and set from any machine.

use murmur_proto::{Check, ControlAsk, Level, Preset, ProjectLevel, Work};

use super::{flow::code, *};

async fn levels(machine: &Machine, set: Option<Level>) -> Result<Vec<ProjectLevel>, ClientError> {
    let project = Some("shop".to_owned());
    let ask = Request::Task(TaskAsk::Levels {
        project,
        set,
        program: None,
    });
    match machine.ask(ask).await? {
        Reply::Levels(levels) => Ok(levels.projects),
        other => panic!("{other:?}"),
    }
}

async fn until(machine: &Machine, preset: Preset) {
    let is_it = |status: &Status| status.settings.projects[0].level.preset == preset;
    machine.until("the level", is_it).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn to_check_more_needs_nothing_and_to_check_less_the_pin() {
    let (a, b, _plane) = shop(timing()).await;
    let known = levels(&b, None).await.unwrap();
    assert_eq!(known[0].level, Level::of(Preset::Normal));
    assert!(known[0].rules.has(Check::Review));
    levels(&b, Some(Level::of(Preset::Strict))).await.unwrap();
    until(&a, Preset::Strict).await;
    // Without a PIN a login is enough. See `levels_login` for who has none.
    let off = Level::of(Preset::Off);
    let ask = |refused: Result<_, ClientError>| code(refused.map(|_| Reply::Done));
    levels(&a, Some(off.clone())).await.unwrap();
    until(&b, Preset::Off).await;
    levels(&a, Some(Level::of(Preset::Strict))).await.unwrap();
    until(&b, Preset::Strict).await;
    let pin = || Secret("482915".into());
    let set = Request::SetPin {
        current: None,
        new: Some(pin()),
        password: Some(Secret(PASSWORD.into())),
    };
    a.ask(set).await.unwrap();
    assert_eq!(ask(levels(&a, Some(off.clone())).await), "control.locked");
    let mut human = Client::connect(&socket(&a.folder)).await.unwrap();
    human
        .request(&Request::Unlock { pin: pin() })
        .await
        .unwrap();
    let project = Some("SHOP".to_owned());
    let set = Some(off);
    let ask = Request::Task(TaskAsk::Levels {
        project,
        set,
        program: None,
    });
    human.request(&ask).await.unwrap();
    until(&b, Preset::Off).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn where_checks_are_off_nobody_hears_of_tasks_and_an_agent_can_still_use_them() {
    let timing = Timing {
        silent: Duration::ZERO,
        ..timing()
    };
    let (a, b, plane) = shop(timing).await;
    let key = begun(&a, &b).await;
    let off = |engine: &Engine| Change::Level {
        project: project(),
        key: engine.room_settings().projects[0].key.clone(),
        level: Level::of(Preset::Off),
        first: false,
    };
    let change_it = a
        .hub
        .with(|active| Ok::<_, DaemonError>(off(&active.engine)));
    change(&a, change_it.unwrap());
    until(&b, Preset::Off).await;
    let foreign = plane.add("Somebody wrote this in Plane", "Kim");
    a.until("both tasks", |status| status.tasks.len() == 2)
        .await;
    // It ends its turns without a word, and that is all right.
    for _ in 0..3 {
        b.turn("s-api").await;
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    for (machine, session) in [(&a, "s-one"), (&b, "s-api"), (&b, "s-eye")] {
        assert_eq!(machine.turn(session).await, "");
    }
    assert!(flow::wishes(&a).await.is_empty());
    let status = a.until("the tasks", |status| status.tasks.len() == 2).await;
    let state = |key: &str| {
        let mut tasks = status.tasks.iter();
        tasks.find(|task| task.key == key).unwrap().state
    };
    assert_eq!(state(&key), TaskState::InWork);
    assert_eq!(state(&foreign), TaskState::ToDo);
    let is_free = |work: &Work| work.project.as_deref() == Some("SHOP");
    assert_eq!(
        status
            .settings
            .agents
            .iter()
            .filter(|one| is_free(one))
            .count(),
        2
    );
    // Not its worker, and not the lead.
    b.act(agent("eye"), finish(&foreign)).await.unwrap();
    b.until("one task less", |status| status.tasks.len() == 1)
        .await;
    let made = TaskAct::New {
        team: None,
        project: None,
        draft: TaskDraft {
            title: "Receipts".into(),
            why: String::new(),
            done_when: String::new(),
            not: String::new(),
        },
        module: None,
        later: false,
    };
    let Reply::Task(task) = b.act(agent("api"), made).await.unwrap() else {
        panic!("only a wish")
    };
    assert_eq!(task.info.state, TaskState::ToDo);
}

fn asks(level: Option<Preset>, program: Option<&str>) -> Request {
    Request::Task(TaskAsk::Levels {
        project: Some("SHOP".into()),
        set: level.map(Level::of),
        program: program.map(Into::into),
    })
}

/// In a room without a PIN only the login shows that it is the Human.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_and_a_place_without_a_login_loosen_nothing() {
    let (a, b, _plane) = shop(timing()).await;
    a.ask(asks(None, Some("scripts/check.sh"))).await.unwrap();
    let before = levels(&a, None).await.unwrap();
    assert_eq!(before[0].program.as_deref(), Some("scripts/check.sh"));
    let home = a.place.lock().unwrap().clone();
    let elsewhere = Place::Terminal("another".into());
    for place in [Place::Agent, elsewhere, Place::Nowhere] {
        *a.place.lock().unwrap() = place.clone();
        for ask in [
            asks(Some(Preset::Off), None),
            asks(Some(Preset::Light), None),
            asks(None, Some("true")),
            asks(None, Some("")),
        ] {
            let refused = code(a.ask(ask.clone()).await);
            let why = match place {
                Place::Agent => "login.agent",
                _ => "login.needed",
            };
            assert_eq!(refused, why, "{place:?}: {ask:?}");
            // Nor does it get through by way of another machine.
            let far = Request::Control(ControlAsk::Do {
                machine: "beta".parse().unwrap(),
                room: None,
                change: Box::new(ask.clone()),
                sure: true,
                password: None,
            });
            let refused = code(a.ask(far).await);
            assert!(refused.starts_with("login."), "{place:?}: {refused}");
        }
        assert_eq!(levels(&a, None).await.unwrap(), before);
        assert_eq!(levels(&b, None).await.unwrap()[0].level, before[0].level);
    }
    // For the Human too, that is no way: it is set for the whole room at once.
    *a.place.lock().unwrap() = home;
    let far = Request::Control(ControlAsk::Do {
        machine: "beta".parse().unwrap(),
        room: None,
        change: Box::new(asks(Some(Preset::Off), None)),
        sure: true,
        password: None,
    });
    assert_eq!(code(a.ask(far).await), "control.not_offered");
    assert_eq!(levels(&b, None).await.unwrap()[0].level, before[0].level);
    a.ask(asks(Some(Preset::Off), Some(""))).await.unwrap();
    until(&b, Preset::Off).await;
}
