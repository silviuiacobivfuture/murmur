//! What a new lead has to know is given to it until it says that it has it, and
//! to nobody else.

use murmur_core::Address;
use murmur_proto::{Request, Status};

use crate::common::claude::{NEW, fetch, human, leaderless, report, start_on};

#[tokio::test(flavor = "multi_thread")]
async fn a_summary_comes_again_until_it_is_confirmed() {
    let (a, mut b, claude) = leaderless().await;
    human(&a, start_on("beta", None)).await.unwrap();
    let key = claude.key().await;
    claude.is_running(true);
    let (text, hook) = fetch(&b, NEW, &key).await;
    assert!(text.contains("one@alpha"), "{text}");
    drop(hook);
    // As hooks before 0.4.0: they ask for more on the same connection, and show
    // the summary only after that.
    let (again, mut old) = fetch(&b, NEW, &key).await;
    assert_eq!(again, text);
    old.request(&Request::Status).await.unwrap();
    old.received().await;
    old.request(&Request::Status).await.unwrap();

    b.stop().await;
    b.resume().await;
    // Claude Code may start it anew without its key.
    assert_eq!(fetch(&b, NEW, "").await.0, text);
    for other in ["another-session", "sa"] {
        assert_eq!(fetch(&b, other, &key).await.0, "", "{other}");
    }
    assert_eq!(report(&b, NEW, "").await, text);
    for key in [key.as_str(), ""] {
        assert_eq!(report(&b, NEW, key).await, "", "it came after all");
    }
    b.stop().await;
    b.resume().await;
    assert_eq!(report(&b, NEW, &key).await, "", "it came after all");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_summary_is_gone_once_somebody_else_leads() {
    let (a, b, claude) = leaderless().await;
    human(&a, start_on("beta", None)).await.unwrap();
    let key = claude.key().await;
    claude.is_running(true);
    let (text, _hook) = fetch(&b, NEW, &key).await;
    assert!(!text.is_empty());
    let has_both = |s: &Status| s.machines.iter().flat_map(|m| &m.agents).count() == 2;
    a.until("the new one", has_both).await;
    for leads in ["one@alpha", "lead@beta"] {
        let agent: Address = leads.parse().unwrap();
        let choose = Request::SetLead {
            agent: agent.clone(),
        };
        human(&a, choose).await.unwrap();
        // Its name changes with its role.
        let leads_there = |s: &Status| {
            let lead = s.lead.as_ref();
            lead.is_some_and(|lead| lead.machine == agent.machine)
        };
        b.until("the choice", leads_there).await;
        // Not even if it leads again: it is about a time long ago by then.
        assert_eq!(fetch(&b, NEW, &key).await.0, "", "{leads}");
    }
}
