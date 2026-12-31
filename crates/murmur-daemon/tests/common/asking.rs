//! Requests of the Human to a machine.

use murmur_client::{Client, ClientError};
use murmur_proto::{LoginAsk, Reply, Request, Secret};
use tokio::time::timeout;

use super::{GUESTS, Machine, PASSWORD, PATIENCE, password, show_stacks};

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
        }
        reply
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
