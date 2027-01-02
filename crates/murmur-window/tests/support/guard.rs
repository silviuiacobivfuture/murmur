//! What needs the PIN, as with the real daemon.

use murmur_core::Policy;
use murmur_proto::{
    ChangeAsk, ControlAsk, LimitAsk, LoginAsk, LoginInfo, LoginReply, PlaneAsk, Reply, Request,
    RoomAsk, RouteAsk, Secret, Sender, SoundAsk, SshAsk, StartAsk, TaskAsk, UpdateAsk,
};

/// The murmur password. Without one nobody has to log in.
#[derive(Default)]
pub struct Login {
    pub password: Option<&'static str>,
    pub is_in: bool,
    /// For the next request that wants it each time.
    typed: bool,
}

/// What a window holds that is logged in.
pub const KEY: &str = "the key of a window";

impl Login {
    /// `None` if it does not stand in the way.
    pub fn answer(&mut self, request: &Request) -> Option<Reply> {
        let password = self.password?;
        let refuse = |code, message| Some(super::failure(code, message, "it is yours", "log in"));
        match request {
            Request::Login(LoginAsk::In {
                password: typed, ..
            }) if typed.0 == password => {
                (self.is_in, self.typed) = (true, true);
            }
            Request::Login(LoginAsk::In { .. }) => {
                return refuse("pair.rejected", "the password was not accepted");
            }
            Request::Login(LoginAsk::Key) => {
                let key = Secret(KEY.into());
                return Some(Reply::Login(LoginReply::Key { key }));
            }
            Request::Login(LoginAsk::Use { key }) => self.is_in |= key.0 == KEY,
            Request::RemoveMachine { .. } if !std::mem::take(&mut self.typed) => {
                return refuse("login.password", "this needs your murmur password");
            }
            request
                if (protected(request) || matches!(request, Request::Machine(_)))
                    && !self.is_in =>
            {
                return refuse("login.needed", "you are not logged in here");
            }
            _ => return None,
        }
        Some(Reply::Login(LoginReply::State(LoginInfo::default())))
    }
}

/// What a room without a PIN refuses.
pub fn frees(request: &Request) -> bool {
    matches!(
        request,
        Request::SetPolicy {
            policy: Some(Policy::Auto),
            ..
        } | Request::Change(ChangeAsk::Answer { allow: true, .. })
    )
}

/// What changes nothing, so that nobody is told.
pub fn only_reads(request: &Request) -> bool {
    match request {
        Request::Share(ask) => super::shares::reads(ask),
        request => matches!(
            request,
            Request::Status
                | Request::History { .. }
                | Request::Inbox
                | Request::People(murmur_proto::PeopleAsk::Talk { .. })
                | Request::Select { .. }
                | Request::Work(_)
                | Request::Block(_)
                | Request::Machine(_)
                | Request::Log(_)
                | Request::Ssh(SshAsk::Look { .. })
                | Request::Task(TaskAsk::List { .. } | TaskAsk::Show { .. })
        ),
    }
}

pub fn protected(request: &Request) -> bool {
    // The yes has its own proof, and everybody can wish.
    if let Request::Start(ask) = request {
        return !matches!(ask, StartAsk::Allow { .. } | StartAsk::Wish { .. });
    }
    if let Request::Context(ask) = request {
        return !super::starts::texts::is_open(ask);
    }
    matches!(
        request,
        Request::Send {
            from: Sender::User,
            ..
        } | Request::Decide { allow: true, .. }
            | Request::SetPolicy { .. }
            | Request::RemoveMachine { .. }
            | Request::ChangePassword { .. }
            | Request::SetWeb { .. }
            | Request::Page(_)
            | Request::RevokePhone { .. }
            | Request::SetPin { .. }
            | Request::Messages(_)
            | Request::Subagents(_)
            | Request::Drive(_)
            | Request::Work(_)
            | Request::Block(_)
            | Request::Ssh(SshAsk::Allow { .. } | SshAsk::Window { .. })
            | Request::Change(ChangeAsk::Answer { allow: true, .. })
            | Request::CreateRoom { .. }
            | Request::Leave
            | Request::Sounds(
                SoundAsk::Set { .. } | SoundAsk::Volume { .. } | SoundAsk::Test { .. }
            )
            | Request::Room(
                RoomAsk::Change { .. } | RoomAsk::UseTemplate { .. } | RoomAsk::BeginWith { .. }
            )
            | Request::Limits(LimitAsk::Set { .. } | LimitAsk::GoOn { .. } | LimitAsk::Seen { .. },)
            | Request::Update { .. }
            | Request::Plane(
                PlaneAsk::Check { .. }
                    | PlaneAsk::Connect { .. }
                    | PlaneAsk::Disconnect { .. }
                    | PlaneAsk::Projects { .. }
                    | PlaneAsk::Rename { .. }
                    | PlaneAsk::Use { .. }
            )
            | Request::Control(ControlAsk::Permit { allowed: true, .. } | ControlAsk::Do { .. },)
            | Request::Route(RouteAsk::Set { .. })
            | Request::Task(TaskAsk::Act { .. })
            | Request::Updates(UpdateAsk::Answer { .. } | UpdateAsk::Look { .. })
    ) || super::cards::protected(request)
}
