use super::*;

#[test]
fn facts_that_cannot_be_read_end_the_waiting_and_what_was_known_before() {
    let fleet = Fleet::default();
    let other = MachineId([2; 32]);
    let version = || fleet.of(other).map(|facts| facts.version);
    let said = r#"{"version":"1","subagents":{},"restartable":[]}"#;
    let first = Instant::now();
    assert!(!fleet.heard_since(other, first));
    fleet.heard(other, said, first);
    assert_eq!(version().as_deref(), Some("1"));
    fleet.heard(other, "?", first);
    assert_eq!(version().as_deref(), Some("1"), "on the same connection");
    let second = Instant::now() + Duration::from_nanos(1);
    std::thread::sleep(Duration::from_millis(20));
    fleet.heard(other, "?", second);
    assert!(fleet.heard_since(other, second));
    assert_eq!(version(), None);
}
