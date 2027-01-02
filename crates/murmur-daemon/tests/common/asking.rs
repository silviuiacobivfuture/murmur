//! Requests of the Human to a machine.

use murmur_client::{Client, ClientError};
use murmur_proto::{LoginAsk, LoginReply, Reply, Request, Secret};
use tokio::time::timeout;

use super::{GUESTS, Machine, PASSWORD, PATIENCE, password, show_stacks};

/// The password that is on this machine from now on, if it had none.
fn brought(request: &Request) -> Option<&str> {
    match request {
        Request::CreateRoom { password, .. } => password.as_ref(),
        Request::Join { password, .. }
        | Request::ChangePassword { password, .. }
        | Request::Login(LoginAsk::Join { password, .. }) => Some(password),
        _ => None,
    }
    .map(|password| password.0.as_str())
}

impl Machine {
    /// As the Human, who types the password for what needs it each time, and chooses one
    /// once somebody invited them.
    pub async fn ask(&self, request: Request) -> Result<Reply, ClientError> {
        let mut reply = self.ask_once(&[&request]).await;
        let code = |reply: &Result<Reply, ClientError>| match reply {
            Err(ClientError::Refused(failure)) => failure.code.clone(),
            _ => String::new(),
        };
        if code(&reply) == "login.password" {
            let log_in = Request::Login(LoginAsk::In {
                password: Secret(PASSWORD.into()),
                once: false,
            });
            reply = self.ask_once(&[&log_in, &request]).await;
        }
        if reply.is_ok() && matches!(request, Request::AcceptInvitation { .. }) {
            let first = Request::ChangePassword {
                password: Secret(GUESTS.into()),
                current: None,
            };
            let first = self.ask_once(&[&first]).await;
            // A machine of the owner that was invited has the one of the owner.
            assert!(
                first.is_ok() || code(&first) == "password.old_needed",
                "{first:?}"
            );
            self.log_in(GUESTS).await;
        }
        if let (true, Some(password)) = (reply.is_ok(), brought(&request)) {
            self.log_in(password).await;
        }
        reply
    }

    /// To choose or bring a password logs nobody in, so the Human does it afterwards.
    async fn log_in(&self, password: &str) {
        let mut client = self.client().await;
        let show = client.request(&Request::Login(LoginAsk::Show)).await;
        if let Ok(Reply::Login(LoginReply::State(info))) = show
            && info.has_password
            && !info.logged_in
        {
            let password = Secret(password.into());
            let log_in = LoginAsk::In {
                password,
                once: false,
            };
            // It can also be the one of a room.
            let _ = client.request(&Request::Login(log_in)).await;
        }
    }

    /// Several requests on one connection, of which the last one is answered.
    pub async fn ask_once(&self, requests: &[&Request]) -> Result<Reply, ClientError> {
        let mut client = self.client().await;
        let mut last = Ok(Reply::Done);
        for request in requests {
            let Ok(reply) = timeout(PATIENCE, client.request(request)).await else {
                show_stacks();
                panic!("no reply to {request:?}");
            };
            last = reply;
        }
        last
    }

    /// A client that showed the PIN.
    pub async fn unlocked(&self, pin: &str) -> Client {
        let mut client = self.client().await;
        let pin = Secret(pin.into());
        client.request(&Request::Unlock { pin }).await.unwrap();
        client
    }

    pub async fn set_pin(&self, current: Option<&str>, new: Option<&str>) {
        let secret = |pin: &str| Secret(pin.into());
        let request = Request::SetPin {
            current: current.map(secret),
            new: new.map(secret),
            password: password(),
        };
        let set = self.ask(request.clone()).await;
        if set.is_err_and(|error| error.failure().code == "pair.rejected") {
            // Somebody else's machine.
            let Request::SetPin { current, new, .. } = request else {
                return;
            };
            let password = Some(Secret(GUESTS.into()));
            let request = Request::SetPin {
                current,
                new,
                password,
            };
            self.ask(request).await.unwrap();
        }
    }

    /// Makes changes that let more pass, which needs a PIN. Afterwards there is none
    /// again, here and on the `others`. For the machine that made the room, since
    /// another one may not know its password yet.
    pub async fn loosen(&self, others: &[&Self], changes: &[Request]) {
        const PIN: &str = "8642";
        self.set_pin(None, Some(PIN)).await;
        for other in others {
            other.until("the PIN", |status| status.pin_set).await;
        }
        let mut client = self.unlocked(PIN).await;
        for change in changes {
            client.request(change).await.unwrap();
        }
        self.set_pin(Some(PIN), None).await;
        for other in others {
            other.until("no PIN", |status| !status.pin_set).await;
        }
    }

    /// Fails with the daemon's error code.
    pub async fn code(&self, request: Request) -> String {
        self.ask(request).await.unwrap_err().failure().code
    }
}

/// As the hooks of a Claude that begins or ends to work.
pub fn turn(session: &str, working: bool) -> Request {
    Request::Turn {
        claude_session: session.into(),
        working,
        by_user: false,
        activity: Some("x".into()),
        title: None,
        answer: None,
        end: None,
    }
}
