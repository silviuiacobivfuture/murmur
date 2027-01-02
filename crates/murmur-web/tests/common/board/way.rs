//! The way of work of the projects: goals, risky tasks, levels, and what is in which
//! stage. For the tests and pictures of the page and the window.

use murmur_core::Address;
use murmur_proto::{
    Check, EntryId, FLOW_DAYS, FlowAgent, FlowGoal, FlowRules, FlowStage, FlowTask, ForYou, Level,
    Mark, Preset, ProjectFlow, ProjectInfo, ProjectLevel, ProjectLevels, Reply, Risk, Stage,
    Status, Stuck, StuckWhy, TaskFlows, TaskInfo, TaskPlace, TaskState, Trend, Turn, Wanted,
};

use super::{agent, info, project, tasks};

const HOUR: u64 = 60 * 60_000;

/// Shop has a goal and every check, Website few of them, and in Experiments agents are free.
pub fn way(status: &mut Status) {
    tasks(status);
    let count: usize = status.machines.iter().map(|one| one.agents.len()).sum();
    let who = |n| Some(agent(status, n));
    let part = |place: TaskPlace, info: TaskInfo| TaskInfo {
        place: TaskPlace {
            part_of: Some("SHOP-40".into()),
            ..place
        },
        ..info
    };
    let goal = TaskInfo {
        place: TaskPlace {
            goal: true,
            parts: Some((2, 5)),
            ..TaskPlace::default()
        },
        ..info(
            "SHOP-40",
            "Customers get their money back without our help",
            TaskState::InWork,
            2_900,
        )
    };
    let risky = part(
        TaskPlace {
            careful: Some(Risk::Money),
            asks_first: true,
            ..TaskPlace::default()
        },
        info(
            "SHOP-43",
            "The bank sends the money back on the same day",
            TaskState::ToDo,
            50,
        ),
    );
    let next = part(
        TaskPlace {
            after: vec!["SHOP-43".into()],
            not_ready: Some("SHOP-43 is not done yet".into()),
            ..TaskPlace::default()
        },
        TaskInfo {
            worker: who(1),
            ..info(
                "SHOP-44",
                "Customers get a letter once the money is on its way",
                TaskState::ToDo,
                50,
            )
        },
    );
    let asked = TaskInfo {
        place: TaskPlace {
            questions: vec![EntryId {
                author: murmur_core::MachineId([7; 32]),
                sequence: 3,
            }],
            not_ready: Some("you have not answered a question about it".into()),
            ..TaskPlace::default()
        },
        ..info(
            "SHOP-45",
            "Customers can change their address themselves",
            TaskState::ToDo,
            35,
        )
    };
    let free = TaskInfo {
        worker: who(count - 1),
        ..info(
            "LAB-2",
            "Try out a shop that one can talk to",
            TaskState::InWork,
            400,
        )
    };
    let nine = &mut status.tasks[0];
    nine.place.part_of = Some("SHOP-40".into());
    nine.place.careful = Some(Risk::Money);
    status.tasks.extend([goal, risky, next, asked, free]);

    super::pace::of_shop(status);
    let settings = &mut status.settings;
    settings.projects[0].level = Level::of(Preset::Normal);
    settings.projects[0].program = Some("scripts/check.sh".into());
    settings.projects.push(ProjectInfo {
        missing: Vec::new(),
        off: Vec::new(),
        level: Level::of(Preset::Off),
        ..project("p3", "LAB", "Experiments", 1)
    });
    if let Some(work) = settings.agents.last_mut() {
        work.project = Some("LAB".into());
    }
}

/// Every task of the shop is done, or none was ever written.
pub fn quiet(status: &mut Status) {
    way(status);
    status.tasks.clear();
}

pub fn levels(status: &Status) -> ProjectLevels {
    let settings = &status.settings;
    let of = |one: &ProjectInfo| ProjectLevel {
        id: one.id.clone(),
        project: one.key.clone(),
        name: one.name.clone(),
        level: one.level.clone(),
        rules: FlowRules::new(&one.level, settings.finisher, settings.lead_begins),
        program: one.program.clone(),
    };
    ProjectLevels {
        projects: settings.projects.iter().map(of).collect(),
    }
}

/// As the daemon does it, for the Human.
pub fn set(
    status: &mut Status,
    key: Option<&String>,
    level: Option<&Level>,
    program: Option<&String>,
) -> Reply {
    let mut projects = status.settings.projects.iter_mut();
    if let Some(found) = projects.find(|one| Some(&one.key) == key) {
        if let Some(level) = level {
            found.level = level.clone().tidy();
        }
        if let Some(program) = program {
            found.program = Some(program.clone()).filter(|text| !text.is_empty());
        }
    }
    Reply::Levels(levels(status))
}

fn stage_of(task: &TaskInfo, rules: &FlowRules) -> Stage {
    match task.state {
        TaskState::Later => Stage::Later,
        TaskState::ToDo => Stage::ToDo,
        TaskState::InWork => Stage::InWork,
        TaskState::Review
            if rules.has(Check::YouFinish) || task.marks.contains(&Mark::NeedsFinish) =>
        {
            Stage::You
        }
        TaskState::Review => Stage::Review,
        TaskState::Done | TaskState::Cancelled => Stage::Done,
    }
}

fn turn_of(task: &TaskInfo, stage: Stage) -> Option<Turn> {
    let agent = |who: &Option<Address>| {
        who.clone()
            .map_or(Turn::Lead, |agent| Turn::Agent { agent })
    };
    let is_yours = matches!(
        task.marks.first(),
        Some(Mark::NeedsFinish | Mark::Foreign | Mark::AsksYou)
    );
    Some(match stage {
        Stage::Later | Stage::Done => return None,
        _ if is_yours || task.place.asks_first || !task.place.questions.is_empty() => Turn::You,
        _ if matches!(task.marks.first(), Some(Mark::Waits { .. })) => Turn::Outside,
        Stage::Review => agent(&task.reviewer),
        _ => agent(&task.worker),
    })
}

fn wanted(task: &TaskInfo) -> Option<ForYou> {
    let what = match task.marks.first() {
        Some(Mark::NeedsFinish) => Wanted::Finish,
        Some(Mark::Foreign) => Wanted::Allow,
        Some(Mark::AsksYou) => Wanted::Answer,
        _ if task.place.asks_first => Wanted::Allow,
        _ if !task.place.questions.is_empty() => Wanted::Answer,
        _ => return None,
    };
    Some(ForYou {
        key: task.key.clone(),
        what,
        since: task.since,
    })
}

fn stuck(task: &TaskInfo) -> Option<Stuck> {
    let why = match task.marks.first() {
        Some(Mark::Waits { what }) => StuckWhy::Outside { what: what.clone() },
        Some(Mark::Silent) => StuckWhy::Silent,
        _ if task.key == "SHOP-14" => StuckWhy::Rounds { times: 2 },
        _ => return None,
    };
    Some(Stuck {
        key: task.key.clone(),
        why,
        since: task.since,
    })
}

/// What was done lately is only here, as in the real one.
fn done(status: &Status, key: &str) -> Vec<TaskInfo> {
    let named = |n: usize, title: &str, hours: u64| TaskInfo {
        worker: Some(agent(status, 1)),
        place: TaskPlace {
            part_of: (n > 40).then(|| "SHOP-40".into()),
            ..TaskPlace::default()
        },
        ..info(&format!("SHOP-{n}"), title, TaskState::Done, hours * 60)
    };
    match key {
        "SHOP" => vec![
            named(42, "Customers see which orders they can send back", 3),
            named(41, "The shop knows what each order was paid with", 27),
            named(19, "The search finds a product by its number", 52),
        ],
        "WEB" => vec![info(
            "WEB-2",
            "The website says who runs the shop",
            TaskState::Done,
            2_000,
        )],
        _ => Vec::new(),
    }
}

pub fn flows(status: &Status, only: Option<&String>) -> TaskFlows {
    let projects = status.settings.projects.iter();
    let of = projects.filter(|one| only.is_none_or(|key| *key == one.key));
    TaskFlows {
        projects: of.map(|one| flow(status, one)).collect(),
        lead: status.lead.clone(),
        at: status.plane.as_ref().and_then(|plane| plane.at),
        problem: status
            .plane
            .as_ref()
            .and_then(|plane| plane.problem.clone()),
    }
}

fn flow(status: &Status, one: &ProjectInfo) -> ProjectFlow {
    let rules = FlowRules::new(&one.level, status.settings.finisher, false);
    let all: Vec<_> = {
        let open = status.tasks.iter().filter(|task| task.project == one.key);
        let is_new = !status.tasks.is_empty();
        open.cloned()
            .chain(done(status, &one.key).into_iter().filter(|_| is_new))
            .collect()
    };
    let (goals, tasks): (Vec<_>, Vec<_>) = all.into_iter().partition(|task| task.place.goal);
    let mut kinds = vec![Stage::Later, Stage::ToDo, Stage::InWork];
    if rules.has(Check::Review) {
        kinds.push(Stage::Review);
    }
    if !rules.is_off()
        && tasks
            .iter()
            .any(|task| stage_of(task, &rules) == Stage::You)
        || rules.has(Check::YouFinish)
    {
        kinds.push(Stage::You);
    }
    kinds.push(Stage::Done);
    let stages = kinds.into_iter().map(|stage| {
        let inside = tasks.iter().filter(|task| stage_of(task, &rules) == stage);
        let mut tasks: Vec<_> = inside
            .map(|task| FlowTask {
                entered: task.since,
                turn: turn_of(task, stage).filter(|_| !rules.is_off()),
                rounds: if task.key == "SHOP-14" { 2 } else { 0 },
                info: task.clone(),
            })
            .collect();
        tasks.sort_by_key(|task| task.entered);
        if stage == Stage::Done {
            tasks.reverse();
        }
        let is_usual = one.key == "SHOP" && !tasks.is_empty();
        FlowStage {
            stage,
            count: tasks.len(),
            tasks,
            usual_ms: match stage {
                Stage::ToDo if is_usual => Some(5 * HOUR),
                Stage::InWork if is_usual => Some(3 * HOUR),
                Stage::Review if is_usual => Some(40 * 60_000),
                Stage::You if is_usual => Some(2 * HOUR),
                _ => None,
            },
        }
    });
    let work = status.settings.agents.iter();
    let people = work.filter(|work| work.project.as_ref() == Some(&one.key));
    let mut for_you: Vec<_> = tasks.iter().filter_map(wanted).collect();
    for_you.sort_by_key(|one| one.since);
    let mut slow: Vec<_> = tasks.iter().filter_map(stuck).collect();
    slow.sort_by_key(|one| one.since);
    let keys = |agent: &Address, state, part: fn(&TaskInfo) -> &Option<Address>| {
        let its = tasks.iter().filter(|task| task.state == state);
        let its = its.filter(|task| part(task).as_ref() == Some(agent));
        its.map(|task| task.key.clone()).collect()
    };
    ProjectFlow {
        project: one.key.clone(),
        name: one.name.clone(),
        stages: stages.collect(),
        goals: goals
            .into_iter()
            .map(|info| FlowGoal {
                stage: Stage::InWork,
                tasks: ["SHOP-41", "SHOP-42", "SHOP-9", "SHOP-43", "SHOP-44"]
                    .map(String::from)
                    .into(),
                info,
            })
            .collect(),
        people: people
            .map(|work| FlowAgent {
                agent: work.agent.clone(),
                roles: work.roles.clone(),
                doing: keys(&work.agent, TaskState::InWork, |task| &task.worker),
                reviewing: keys(&work.agent, TaskState::Review, |task| &task.reviewer),
                away: !is_online(status, &work.agent),
            })
            .collect(),
        for_you: if rules.is_off() { Vec::new() } else { for_you },
        stuck: if rules.is_off() { Vec::new() } else { slow },
        trend: (one.key == "SHOP" && !status.tasks.is_empty()).then(|| Trend {
            done: [0, 1, 0, 2, 1, 0, 0, 1, 3, 0, 1, 2, 1, 1][..FLOW_DAYS].to_vec(),
            median_ms: Some(9 * HOUR),
            you_ms: Some(2 * HOUR),
            first_try_percent: Some(77),
            came_back: 1,
        }),
        time: (one.key == "SHOP" && !status.tasks.is_empty())
            .then(super::pace::time)
            .flatten(),
        rules,
    }
}

fn is_online(status: &Status, agent: &Address) -> bool {
    let mut machines = status.machines.iter();
    machines.any(|one| one.name == agent.machine && one.online)
}
