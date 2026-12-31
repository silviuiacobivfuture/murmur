//! Who writes to whom, said once and not for each receiver.

use murmur_core::Address;
use murmur_proto::Flow;

/// Nobody writes to itself, so a line with all names on both sides leaves nothing
/// out.
pub fn lines(flows: &[&Flow], is_allowed: bool, named: impl Fn(&Address) -> String) -> Vec<String> {
    let called = |all: &[&Address]| -> String {
        let names: Vec<_> = all.iter().map(|who| named(who)).collect();
        names.join(", ")
    };
    let (some, single): (Vec<_>, Vec<_>) = together(flows, everybody)
        .into_iter()
        .partition(|group| group.len() > 1);
    let some = some.into_iter().map(|group| {
        let all = everybody(group[0]);
        let (count, names) = (all.len(), called(&all));
        match (count == group.len(), is_allowed) {
            (true, true) => format!("These {count} agents may write to each other: {names}"),
            (true, false) => format!("Messages between these {count} agents: {names}"),
            (false, _) => format!("{names} → {}", called(&receivers(&group))),
        }
    });
    let single: Vec<_> = single.into_iter().flatten().collect();
    let rest = together(&single, |flow| flow.from.iter().collect());
    let rest = rest.into_iter().map(|group| {
        let from: Vec<_> = group[0].from.iter().collect();
        format!("{} → {}", called(&from), called(&receivers(&group)))
    });
    some.chain(rest).collect()
}

fn receivers<'a>(group: &[&'a Flow]) -> Vec<&'a Address> {
    group.iter().map(|flow| &flow.to).collect()
}

fn everybody(flow: &Flow) -> Vec<&Address> {
    flow.from.iter().chain([&flow.to]).collect()
}

/// Those with the same agents, in whatever order, in the order they came.
fn together<'a>(
    flows: &[&'a Flow],
    agents: impl Fn(&'a Flow) -> Vec<&'a Address>,
) -> Vec<Vec<&'a Flow>> {
    let mut groups: Vec<(Vec<String>, Vec<&Flow>)> = Vec::new();
    for flow in flows {
        let mut key: Vec<_> = agents(flow).iter().map(ToString::to_string).collect();
        key.sort();
        match groups.iter_mut().find(|(known, _)| *known == key) {
            Some((_, group)) => group.push(flow),
            None => groups.push((key, vec![flow])),
        }
    }
    groups.into_iter().map(|(_, group)| group).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow(from: &[&str], to: &str) -> Flow {
        let at = |name: &str| format!("{name}@desk").parse().unwrap();
        Flow {
            from: from.iter().map(|name| at(name)).collect(),
            to: at(to),
            before: murmur_core::Policy::Ask,
            after: murmur_core::Policy::Auto,
        }
    }

    fn said(flows: &[Flow], is_allowed: bool) -> Vec<String> {
        let flows: Vec<_> = flows.iter().collect();
        lines(&flows, is_allowed, |who| who.agent.to_string())
    }

    #[test]
    fn names_are_said_once_and_nothing_is_left_out() {
        let mut among = vec![
            flow(&["two", "three"], "one"),
            flow(&["one", "three"], "two"),
            flow(&["one", "two"], "three"),
        ];
        let all = "These 3 agents may write to each other: two, three, one";
        assert_eq!(said(&among, true), [all]);
        assert_eq!(said(&among[..2], true), ["two, three, one → one, two"]);
        among.push(flow(&["one"], "away"));
        among.push(flow(&["two"], "away"));
        among.push(flow(&["two"], "far"));
        let each = [
            "Messages between these 3 agents: two, three, one",
            "one → away",
            "two → away, far",
        ];
        assert_eq!(said(&among, false), each);
    }
}
