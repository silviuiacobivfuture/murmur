use super::*;

#[test]
fn unsent_text_to_a_person_is_there_again_once() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("window.json");
    let who: Who = ("abc".into(), "ann".parse().unwrap());
    let mut persons = Persons::default();
    let draft = persons.drafts.entry(who.clone()).or_default();
    draft.text = "half a sent".into();
    persons.keep(&path);
    assert_eq!(Persons::take(&path).drafts[&who].text, "half a sent");
    assert!(Persons::take(&path).drafts.is_empty());
}
