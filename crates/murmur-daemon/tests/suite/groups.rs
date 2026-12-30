//! Groups with agents of several Humans.

use murmur_proto::{Request, Sender, Status};

use super::humans::{office, send};

/// From joining with an agent to a message for all, and out again.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_to_all_reaches_agents_of_other_humans_who_decide_themselves() {
    let (a, b, c) = office().await;
    a.enable("sa", "one").await;
    b.enable("sb", "two").await;
    c.enable("sc", "three").await;
    let knows = |count: usize| {
        move |status: &Status| {
            let agents = status.machines.iter().map(|machine| machine.agents.len());
            agents.sum::<usize>() == count
        }
    };
    for machine in [&a, &b, &c] {
        machine.until("all three", knows(3)).await;
    }
    let from = Sender::Agent("one".parse().unwrap());
    a.ask(send(from, "@all", "frozen until Monday"))
        .await
        .unwrap();
    // Each Human is asked about their own agent only.
    let waiting = c.until("Bo", |status| status.approvals.len() == 1).await;
    assert!(c.receive("sc").await.is_empty());
    a.until("Ann", |status| status.approvals.len() == 1).await;
    let decide = Request::Decide {
        message: waiting.approvals[0].id,
        allow: true,
        note: String::new(),
    };
    c.ask(decide).await.unwrap();
    assert_eq!(c.receive("sc").await.len(), 1);

    let leave = Request::DisableAgent {
        claude_session: "sc".into(),
    };
    c.ask(leave).await.unwrap();
    for machine in [&a, &b, &c] {
        machine.until("three is out", knows(2)).await;
    }
}
