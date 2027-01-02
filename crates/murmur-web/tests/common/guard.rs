//! Asks for the PIN as the real daemon does.

use murmur_proto::{
    DefaultsAsk, DriveAsk, Failure, LimitAsk, LoginAsk, PeopleAsk, Reply, Request, RouteAsk,
    Secret, ShareAsk, SshAsk, StartAsk, TaskAsk,
};

use super::{
    World, answer, board, nets, persons, share,
    starts::{self, sounds},
};

/// What the real daemon gives its own page instead of the PIN.
pub const PASS: &str = "pass-of-the-page";

fn refused(code: &str, message: &str) -> Reply {
    Reply::Failed(Failure {
        code: code.into(),
        message: message.into(),
        why: "the room has a PIN".into(),
        fix: "enter it".into(),
    })
}

/// Asks for the PIN as the real daemon does.
pub fn guard(request: &Request, world: &mut World, is_first: bool, unlocked: &mut bool) -> Reply {
    let is_pin = |given: &Option<Secret>| given.as_ref().map(|pin| &pin.0) == world.pin.as_ref();
    match request {
        // Pairing a phone needed the PIN of the first room only.
        Request::Unlock { pin } if pin.0 == PASS => {
            *unlocked = is_first;
            Reply::Done
        }
        // It only says that this is the page.
        Request::Unlock { pin } if pin.0.strip_prefix(murmur_web::CLOSED) == Some(PASS) => {
            *unlocked = false;
            Reply::Done
        }
        Request::Unlock { pin } => {
            *unlocked = is_pin(&Some(pin.clone()));
            match *unlocked {
                true => Reply::Done,
                false => refused("control.wrong_pin", "that is not the PIN"),
            }
        }
        Request::SetPin { current, .. } if !is_pin(current) => {
            refused("control.wrong_pin", "that is not the PIN")
        }
        Request::Login(LoginAsk::In { password, .. }) => {
            if password.0 != nets::PASSWORD {
                return refused("pair.rejected", "that is not the password");
            }
            answer(request, world)
        }
        Request::Login(
            LoginAsk::Find
            | LoginAsk::Rooms
            | LoginAsk::Stop
            | LoginAsk::Nets
            | LoginAsk::NetPreview { .. },
        ) => answer(request, world),
        // It counts for the next request, and there the PIN is no question any more.
        Request::RemoveMachine { .. } | Request::RemoveHuman { .. } => match world.asked.last() {
            Some(Request::Login(LoginAsk::In { .. })) => answer(request, world),
            _ => refused("login.password", "this needs the password each time"),
        },
        // Giving access needs the password each time. Looking and ending need nothing.
        Request::Share(ask) => {
            let is_typed = matches!(
                world.asked.last(),
                Some(Request::Login(LoginAsk::In { once: true, .. }))
            );
            if !matches!(ask, ShareAsk::Show | ShareAsk::Done { .. }) {
                world.asked.push(request.clone());
            }
            match ask {
                ShareAsk::Give { .. } if !is_typed => {
                    refused("login.password", "this needs the password each time")
                }
                ShareAsk::Guest { .. } if world.pin.is_some() && !*unlocked => {
                    refused("control.locked", "this needs the PIN")
                }
                _ => share::answer(ask, world),
            }
        }
        Request::People(ask) => {
            world.asked.push(request.clone());
            if let PeopleAsk::Write { files, .. } = ask
                && let Some(reply) = super::take(world, files)
            {
                return reply;
            }
            persons::answer(&mut world.persons, &mut world.status, ask)
        }
        // A limit needs the PIN, also where it becomes stricter.
        Request::Limits(ask) if *ask == LimitAsk::Used || world.pin.is_none() || *unlocked => {
            world.asked.push(request.clone());
            board::bounds::answer(&mut world.status, ask)
        }
        Request::Status
        | Request::History { .. }
        | Request::Storage
        | Request::Nets
        | Request::MarkRead { .. }
        | Request::Ssh(SshAsk::Look { .. })
        | Request::Room(_)
        | Request::Defaults(DefaultsAsk::Show)
        | Request::Route(RouteAsk::Find { .. } | RouteAsk::Show)
        | Request::Task(TaskAsk::List { .. } | TaskAsk::Show { .. } | TaskAsk::Refresh)
        | Request::Start(StartAsk::Allow { .. } | StartAsk::Wish { .. })
        | Request::SaveFile { .. } => answer(request, world),
        Request::Context(ask) if super::starts::texts::is_open(ask) => answer(request, world),
        Request::Sounds(ask) if sounds::is_open(ask) => {
            starts::answer(&mut world.starting, &mut world.status, request)
        }
        // The daemon asks for the murmur password instead.
        Request::ResetPin { password, .. } if password.0 != nets::PASSWORD => {
            refused("pair.rejected", "that is not the password")
        }
        Request::ResetPin { .. } => answer(request, world),
        Request::ChangeNets { password, .. } if password.0 != nets::PASSWORD => {
            refused("pair.rejected", "that is not the password")
        }
        Request::ChangeNets { .. } => answer(request, world),
        _ if world.pin.is_some() && !*unlocked => refused("control.locked", "this needs the PIN"),
        Request::Sounds(_) => {
            world.asked.push(request.clone());
            starts::answer(&mut world.starting, &mut world.status, request)
        }
        _ => super::map::answer(request, world).unwrap_or_else(|| answer(request, world)),
    }
}

/// Whether pages have to load the state again afterwards.
pub fn changes(request: &Request) -> bool {
    if let Request::Sounds(ask) = request {
        return !sounds::is_open(ask);
    }
    !matches!(
        request,
        Request::Status
            | Request::History { .. }
            | Request::SaveFile { .. }
            | Request::Storage
            | Request::Nets
            | Request::Limits(LimitAsk::Used)
            | Request::Unlock { .. }
            | Request::Select { .. }
            | Request::Work(_)
            | Request::Block(_)
            | Request::People(PeopleAsk::Talk { .. })
            | Request::Share(ShareAsk::Show | ShareAsk::Done { .. })
            | Request::Machine(_)
            | Request::Ssh(SshAsk::Look { .. } | SshAsk::Terminal { .. })
            | Request::Defaults(DefaultsAsk::Show)
            | Request::Route(RouteAsk::Find { .. } | RouteAsk::Show)
            | Request::Drive(
                DriveAsk::Look { .. }
                    | DriveAsk::Parts { .. }
                    | DriveAsk::Memory { .. }
                    | DriveAsk::Room
            )
            | Request::Start(StartAsk::Look { .. } | StartAsk::Browse { .. })
    )
}
