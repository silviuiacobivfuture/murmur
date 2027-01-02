//! The settings of each machine, made up, and what a change from afar does to them. Also
//! used by the tests of the window.

use std::collections::HashMap;

use murmur_core::{Label, Popups};
use murmur_proto::*;

/// By the name of the machine.
#[derive(Default)]
pub struct Settings(HashMap<Label, MachineSettings>);

/// As a system without systemd answers.
fn no_service() -> Failure {
    Failure {
        code: "service.unsupported".into(),
        message: "murmur cannot run as a service here".into(),
        why: "the `systemctl` command was not found".into(),
        fix: "start `murmur daemon` from your own startup script".into(),
    }
}

fn fresh(name: &Label, open: impl Fn(Area) -> Allowed) -> MachineSettings {
    let is_server = name.as_str() == "build-box";
    let key = |action: &str, keys: &str| LocalKey {
        action: action.into(),
        keys: keys.into(),
    };
    let net = |name: &str| -> Label { name.parse().unwrap() };
    MachineSettings {
        control: open(Area::Control),
        starts: open(Area::Starts),
        ssh: open(Area::Ssh),
        popups: Popups::Simple,
        fast_sending: false,
        update_check: true,
        start_windows: Default::default(),
        always_ask: false,
        router: Default::default(),
        storage: Storage {
            kept: 2_310,
            bytes: 18_000_000,
            disk_free: 412_000_000_000,
            disk_total: 1_000_000_000_000,
            limits: Limits {
                messages: Some(10_000),
                clips: Some(200),
                bytes: None,
            },
            received: 1_400_000_000,
            files: FileLimits::default(),
        },
        default_password: true,
        default_pin: false,
        page: None,
        phones: vec![],
        rooms: vec![
            ControlRoom {
                id: "a1".into(),
                name: net("main"),
                machines: 3,
                is_shared: true,
            },
            ControlRoom {
                id: "b7".into(),
                name: net("side-project"),
                machines: 1,
                is_shared: false,
            },
        ],
        nets: Some(Nets::default()),
        local: Some(LocalPlace {
            cursor: "files".into(),
            terminal: (!is_server).then(|| "kitty".into()),
            keys: (!is_server).then(|| LocalKeys {
                desktop: "GNOME".into(),
                installed: true,
                loaded: Some(true),
                keys: vec![key("copy", "Super+C"), key("paste", "Super+V")],
                problem: None,
                stream: Some("In a Moonlight stream, the keys of murmur work there.".into()),
            }),
            screen: Some(LocalScreen {
                settings: ScreenSettings::default(),
                problem: is_server.then(no_service),
            }),
            at_login: Some(AtLogin {
                enabled: !is_server,
                problem: is_server.then(no_service),
            }),
        }),
        local_problem: None,
    }
}

impl Settings {
    /// What the machine says, with what is open there now.
    fn of(&mut self, name: &Label, open: impl Fn(Area) -> Allowed) -> &mut MachineSettings {
        let new = fresh(name, &open);
        let now = self.0.entry(name.clone()).or_insert(new);
        (now.control, now.starts, now.ssh) =
            (open(Area::Control), open(Area::Starts), open(Area::Ssh));
        now
    }
}

pub fn answer(
    all: &mut Settings,
    status: &mut Status,
    ask: &ControlAsk,
    open: impl Fn(&Label, Area) -> Allowed,
) -> ControlReply {
    let done = |answer: Reply| ControlReply::Done {
        answer: Box::new(answer),
    };
    match ask {
        ControlAsk::Look { machine, .. } => {
            let now = all.of(machine, |part| open(machine, part));
            ControlReply::Settings(Box::new(now.clone()))
        }
        ControlAsk::Do {
            machine,
            change,
            sure,
            room,
            ..
        } => {
            let at_login = Request::Local(LocalAsk::AtLogin { enabled: false });
            if **change == at_login && !sure {
                let lines = vec![
                    format!("murmur goes on now on {machine}. This does not stop it."),
                    format!(
                        "After the next login there, murmur does not start by itself. {machine} is \
                         away until somebody runs `murmur service start` on it."
                    ),
                ];
                return ControlReply::Warns { lines };
            }
            if change.control() == Some(ControlKind::Cuts) && !sure {
                let lines = vec![
                    format!("Terminals and copies that {machine} has open now end."),
                    "Its agents keep running.".into(),
                ];
                return ControlReply::Warns { lines };
            }
            let now = all.of(machine, |part| open(machine, part));
            match change.as_ref() {
                Request::SetPopups { popups } => now.popups = *popups,
                Request::SetFastSending { enabled } => now.fast_sending = *enabled,
                Request::Updates(UpdateAsk::Look { enabled }) => now.update_check = *enabled,
                Request::Route(RouteAsk::Set { always_ask }) => now.always_ask = *always_ask,
                Request::Route(RouteAsk::Tune { tune }) => now.router = tune.clone(),
                Request::SetLimits { limits } => now.storage.limits = *limits,
                Request::SetFileLimits { limits } => now.storage.files = *limits,
                Request::Defaults(DefaultsAsk::Windows { shown, .. }) => {
                    now.start_windows.own = *shown;
                }
                Request::Defaults(DefaultsAsk::Password { new, .. }) => {
                    now.default_password = new.is_some();
                }
                Request::Defaults(DefaultsAsk::Pin { new, .. }) => now.default_pin = new.is_some(),
                Request::AcceptInvitation { .. } => now.rooms.push(ControlRoom {
                    id: "c3".into(),
                    name: "office".parse().unwrap(),
                    machines: 2,
                    is_shared: false,
                }),
                Request::Leave => now.rooms.retain(|one| Some(&one.id) != room.as_ref()),
                Request::Local(ask) => {
                    let mut reply = LocalReply::default();
                    match (ask, &mut now.local) {
                        (LocalAsk::Cursor { shows }, Some(local)) => local.cursor.clone_from(shows),
                        (LocalAsk::Terminal { program }, Some(local)) => {
                            local.terminal.clone_from(program);
                        }
                        (LocalAsk::AtLogin { enabled }, Some(local)) => {
                            let problem = None;
                            let enabled = *enabled;
                            local.at_login = Some(AtLogin { enabled, problem });
                        }
                        (LocalAsk::Screen { change }, Some(local)) => {
                            if let Some(screen) = &mut local.screen {
                                screen.settings.change(*change);
                            }
                        }
                        (LocalAsk::Check, _) => {
                            reply.checks = vec![
                                check("The daemon", "ok", "it runs", None),
                                check(
                                    "The clock",
                                    "warning",
                                    "it is 40 seconds behind",
                                    Some("turn on the time service"),
                                ),
                            ];
                        }
                        (LocalAsk::Restart, _) => reply.begun = true,
                        _ => {}
                    }
                    return done(Reply::Local(reply));
                }
                _ => {}
            }
            done(Reply::Done)
        }
        ControlAsk::TakeBack { id } => {
            status.waiting.retain(|one| one.id != *id);
            done(Reply::Done)
        }
        ControlAsk::Waiting => ControlReply::Waiting {
            changes: status.waiting.clone(),
        },
        _ => done(Reply::Done),
    }
}

fn check(name: &str, level: &str, found: &str, fix: Option<&str>) -> LocalCheck {
    LocalCheck {
        name: name.into(),
        level: level.into(),
        found: found.into(),
        lost: None,
        fix: fix.map(Into::into),
        code: None,
        can_repair: false,
    }
}
