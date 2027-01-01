use std::sync::Arc;

use super::*;
use crate::{names::tests::status, threads::tests::sent};

fn model(lead: Option<&str>, person: Option<&str>) -> Model {
    let mut status = status(&[("docs", "/docs"), ("api", "/api")]);
    status.lead = lead.map(|lead| lead.parse().unwrap());
    status.machines[0].is_foreign = person.is_some();
    status.machines[0].human = person.map(|name| name.parse().unwrap());
    Model {
        status: Some(Arc::new(status)),
        ..Model::new()
    }
}

fn who(whose: Whose, person: Option<&str>) -> Who {
    Who {
        whose,
        person: person.map(Into::into),
    }
}

#[test]
fn an_agent_has_the_look_of_whoever_it_belongs_to() {
    let docs: Address = "docs@desk".parse().unwrap();
    let gone: Address = "old@desk".parse().unwrap();
    let own = model(None, None);
    assert_eq!(own.look_of(&docs, None), who(Whose::Own, None));
    assert_eq!(own.look_of(&gone, None), who(Whose::Gone, None));
    let named = own.look_of(&gone, Some("bo".into()));
    assert_eq!(named, who(Whose::Guest, Some("bo")));
    let other = model(None, Some("bo"));
    assert_eq!(other.look_of(&docs, None), who(Whose::Guest, Some("bo")));
}

#[test]
fn a_lead_always_has_the_crown_and_keeps_its_person() {
    let docs: Address = "docs@desk".parse().unwrap();
    let own = model(Some("docs@desk"), None);
    assert_eq!(own.look_of(&docs, None), who(Whose::Lead, None));
    let other = model(Some("docs@desk"), Some("bo"));
    assert_eq!(other.look_of(&docs, None), who(Whose::Lead, Some("bo")));
    assert_eq!(Whose::Lead.icon(), icons::CROWN);
}

#[test]
fn a_message_has_the_look_of_its_writer() {
    let model = model(None, None);
    let docs: Address = "docs@desk".parse().unwrap();
    let mut item = sent(1, None, "docs@desk", None, "hi");
    assert_eq!(model.look_of_writer(&item, None), Whose::Me.into());
    let agent = model.look_of_writer(&item, Some(&docs));
    assert_eq!(agent, Whose::Own.into());
    item.other_human = Some("bo".into());
    assert_eq!(model.look_of_writer(&item, None), Who::person("bo"));
    item.other_human = None;
    item.by_guest = Some("bo".into());
    assert_eq!(model.look_of_writer(&item, None), Whose::Shared.into());
}

#[test]
fn a_group_and_one_who_is_gone_have_no_edge() {
    let edges = Whose::ALL.into_iter().filter(|whose| !whose.has_edge());
    assert_eq!(edges.collect::<Vec<_>>(), [Whose::Group, Whose::Gone]);
}
