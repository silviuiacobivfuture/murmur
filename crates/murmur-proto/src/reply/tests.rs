use super::*;
use crate::{Event, Request, Secret, Sender};
use murmur_core::{CoreError, Timestamp};

fn round_trip<T>(value: &T) -> String
where
    T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let json = serde_json::to_string(value).unwrap();
    assert_eq!(&serde_json::from_str::<T>(&json).unwrap(), value);
    json
}

#[test]
fn requests_and_replies_round_trip_as_json() {
    let json = round_trip(&Request::Send {
        from: Sender::Agent("builder".parse().unwrap()),
        to: "reviewer@laptop".parse().unwrap(),
        text: "line one\nline two".into(),
        files: vec!["a b.png".into()],
        reply_to: None,
        why: "the tests need it".into(),
        next: String::new(),
        together: false,
    });
    assert!(json.contains(r#""request":"send""#));
    round_trip(&Reply::Items {
        items: vec![Item {
            id: EntryId {
                author: MachineId([1; 32]),
                sequence: 1,
            },
            machine: "laptop".parse().unwrap(),
            timestamp: Timestamp::default(),
            event: Event::ClipText("x".into()),
            state: None,
            reason: None,
            other_human: None,
            by_murmur: false,
            taken_back: false,
            by_guest: None,
        }],
    });
}

#[test]
fn failures_keep_the_full_guidance() {
    let failure = Failure::from(&CoreError::InvalidAddress("bob".into()));
    assert_eq!(failure.code, "address.invalid");
    assert!(failure.fix.contains("agent@machine"));
    round_trip(&Reply::Failed(failure));
}

#[test]
fn passwords_never_show_in_debug_output() {
    let request = Request::ChangePassword {
        password: Secret("hunter2hunter2".into()),
        current: Some(Secret("hunter2".into())),
    };
    assert!(!format!("{request:?}").contains("hunter2"));
    round_trip(&request);
}
