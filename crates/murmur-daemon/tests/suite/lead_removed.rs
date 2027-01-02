//! Nobody removes or moves the lead. When its machine leaves, murmur chooses the next one.

use murmur_proto::Request;

use crate::common::{
    asking::turn,
    claude::{NEW, follows, human, leads, may_follow, report},
    pair,
};

/// The machine with the lead leaves, and no other agent is there.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_leaves_ends_its_lead_and_another_one_starts() {
    for by_itself in [true, false] {
        let (a, b, claude) = may_follow(follows()).await;
        if by_itself {
            human(&a, Request::Leave).await.unwrap();
        } else {
            let remove = Request::RemoveMachine {
                machine: "alpha".parse().unwrap(),
            };
            human(&b, remove).await.unwrap();
        }
        let key = claude.key().await;
        claude.is_running(true);
        report(&b, NEW, &key).await;
        b.until("the next one", leads("lead@beta")).await;
        assert_eq!(claude.calls("--bg").len(), 1);
    }
}

/// An agent that is there costs nothing, so no Claude starts.
#[tokio::test(flavor = "multi_thread")]
async fn a_free_agent_leads_at_once_when_the_machine_of_the_lead_leaves() {
    let (a, b, claude) = may_follow(follows()).await;
    b.enable("sb", "two").await;
    b.ask(turn("sb", false)).await.unwrap();
    human(&a, Request::Leave).await.unwrap();
    b.until("two leads", leads("two@beta")).await;
    assert!(claude.calls("--bg").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lead_does_not_go_to_another_room() {
    let (a, _b) = pair().await;
    a.enable("sa", "one").await;
    let leave = Request::DisableAgent {
        claude_session: "sa".into(),
    };
    assert_eq!(a.code(leave).await, "lead.stays");
    let remove = Request::DismissAgent {
        agent: "one@alpha".parse().unwrap(),
        next: None,
    };
    assert_eq!(a.code(remove).await, "lead.stays");
    assert_eq!(a.status().await.lead.unwrap().to_string(), "one@alpha");
}
