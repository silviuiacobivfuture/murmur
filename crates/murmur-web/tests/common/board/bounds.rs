//! Limits, rules that end and what agents used, as the daemon tells of them.

use std::collections::BTreeMap;

use murmur_core::Policy;
use murmur_proto::{
    AgentUsed, ApprovalOf, AtLimit, ContextUse, CostTold, Ends, EntryId, LimitAsk, LimitFacts,
    LimitKind, LimitNotice, LimitOf, LimitRow, LimitUse, NamedRule, Reply, RuleNotice, Spending,
    Status, Tokens, Used, Waiting, WorkLimits,
};

/// An agent at its limit of the room, and a rule that ends in five minutes.
pub fn play(status: &mut Status, now: u64) {
    let minutes = WorkLimits {
        minutes: Some(60),
        ..WorkLimits::default()
    };
    status.settings.limits = vec![LimitRow {
        of: LimitOf::Room,
        limits: minutes,
    }];
    let machine = status.machines.iter_mut().find(|one| one.is_this).unwrap();
    let agent = machine.agents[0].name.clone();
    let facts = LimitFacts {
        used: LimitUse {
            minutes: 61,
            starts: 2,
            ..LimitUse::default()
        },
        reached: Some(AtLimit {
            agent: agent.clone(),
            limit: LimitKind::Minutes,
            most: 60,
            used: 61,
            since: now,
            until: None,
            works: false,
            waits: 2,
        }),
    };
    machine.facts.get_or_insert_default().limits = BTreeMap::from([(agent, facts)]);
    status.settings.timed = vec![NamedRule {
        id: EntryId {
            author: machine.id,
            sequence: 8_001,
        },
        of: ApprovalOf::Room,
        policy: Policy::Auto,
        ends: Ends::After { minutes: 120 },
        since: now,
        at: Some(now + 5 * 60_000),
    }];
}

pub fn waiting(status: &Status) -> Vec<(u64, Waiting)> {
    let mut all = Vec::new();
    for machine in &status.machines {
        let facts = machine.facts.iter().flat_map(|facts| &facts.limits);
        for reached in facts.filter_map(|(_, facts)| facts.reached.clone()) {
            let agent = murmur_core::Address {
                agent: reached.agent.clone(),
                machine: machine.name.clone(),
            };
            let notice = LimitNotice {
                leads: status.lead.as_ref() == Some(&agent),
                agent,
                reached,
            };
            all.push((notice.reached.since, Waiting::Limit { notice }));
        }
    }
    for rule in status.settings.timed.iter().cloned() {
        let since = rule.since;
        let notice = RuleNotice { rule, ended: None };
        all.push((since, Waiting::Rule { notice }));
    }
    all
}

fn used(status: &Status) -> Used {
    let tokens = Tokens {
        input: 10,
        output: 1_500,
        ..Tokens::default()
    };
    let spending = Spending {
        models: BTreeMap::from([("m".into(), tokens)]),
        turns: 2,
        unknown: 1,
        since: 5,
        cost: Some(CostTold {
            micros: 1_230_000,
            unsure: false,
        }),
        ..Spending::default()
    };
    let context = ContextUse {
        tokens: Tokens {
            cache_read: 50_000,
            ..Tokens::default()
        },
        model: "m".into(),
        window: Some(200_000),
        at: 5,
    };
    let machine = status.machines.iter().find(|one| one.is_this).unwrap();
    Used {
        agents: vec![AgentUsed {
            agent: murmur_core::Address {
                agent: machine.agents[0].name.clone(),
                machine: machine.name.clone(),
            },
            used: spending.clone(),
            context: Some(context),
        }],
        tasks: vec![("SHOP-7".into(), spending.clone())],
        projects: vec![("SHOP".into(), spending.clone())],
        room: spending,
        ..Used::default()
    }
}

pub fn answer(status: &mut Status, ask: &LimitAsk) -> Reply {
    match ask {
        LimitAsk::Used => return Reply::Used(used(status)),
        LimitAsk::Set { of, limits } => {
            let rows = &mut status.settings.limits;
            rows.retain(|row| row.of != *of);
            if !limits.is_empty() {
                let (of, limits) = (of.clone(), *limits);
                rows.push(LimitRow { of, limits });
            }
        }
        LimitAsk::GoOn { agent, .. } => {
            for facts in status
                .machines
                .iter_mut()
                .filter_map(|one| one.facts.as_mut())
            {
                if let Some(facts) = facts.limits.get_mut(&agent.agent) {
                    facts.reached = None;
                }
            }
        }
        LimitAsk::Seen { rule } => status.settings.timed.retain(|one| one.id != *rule),
    }
    Reply::Done
}
