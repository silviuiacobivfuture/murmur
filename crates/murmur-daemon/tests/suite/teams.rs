//! Teams with agents of several Humans.

use murmur_proto::{Request, Sender, Status};

use super::humans::{office, send};

/// From joining with an agent to a message in a team, and out again.
#[tokio::test(flavor = "multi_thread")]
async fn the_owner_brings_agents_of_others_into_a_team() {
    let (a, b, c) = office().await;
    a.enable("sa", "one").await;
    b.enable("sb", "two").await;
    let team = |agent: &str, member| Request::SetTeam {
        team: "shop".parse().unwrap(),
        agent: agent.parse().unwrap(),
        member,
    };
    let size = |count: usize| {
        move |status: &Status| {
            let members = status.teams.iter().map(|team| team.members.len());
            members.sum::<usize>() == count
        }
    };
    let knows = |name: &'static str| {
        move |status: &Status| {
            let mut agents = status.machines.iter().flat_map(|m| &m.agents);
            agents.any(|agent| agent.name.as_str() == name)
        }
    };
    a.until("two is known", knows("two")).await;
    // Before Bo has let an agent join, there is none to add.
    assert_eq!(a.code(team("three@gamma", true)).await, "agent.unknown");
    for agent in ["one@alpha", "two@beta"] {
        a.ask(team(agent, true)).await.unwrap();
    }
    c.enable("sc", "three").await;
    a.until("three is known", knows("three")).await;
    // Joining the session puts nobody into a team.
    c.until("the team is known", size(2)).await;
    assert_eq!(c.code(team("three@gamma", true)).await, "team.shared");
    assert_eq!(c.code(team("one@alpha", false)).await, "human.not_yours");

    a.ask(team("three@gamma", true)).await.unwrap();
    for machine in [&a, &b, &c] {
        machine.until("all three", size(3)).await;
    }
    let from = Sender::Agent("one".parse().unwrap());
    a.ask(send(from, "@shop", "frozen until Monday"))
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
        machine.until("three is out", size(2)).await;
    }
}
