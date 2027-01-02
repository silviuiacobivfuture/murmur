//! The messages between machines. They have no names on the way, only numbers.

use murmur_core::{Entry, MachineId, Timestamp};
use murmur_proto::{
    FileAnswer, FileRequest, Greeting, HostMessage, HumanId, Invitation, JoinerMessage, Knows,
    Opening, PROTOCOL, Packed, PeerAsk, PeerMessage, ProofStep, WorkAnswer, WorkRefusal, encode,
    signing_bytes,
};
use serde::Serialize;

const M: MachineId = MachineId([1; 32]);
const ID: [u8; 16] = [7; 16];

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn all<T: Serialize>(name: &str, messages: &[T]) -> String {
    let line = |message| format!("{name} {}\n", hex(&encode(message).unwrap()));
    messages.iter().map(line).collect()
}

#[test]
fn messages_between_machines_keep_their_bytes() {
    let label = |name: &str| name.parse().unwrap();
    let entry = Entry {
        author: M,
        sequence: 3,
        timestamp: Timestamp {
            millis: 5,
            counter: 1,
        },
        lasting: true,
        hash: [6; 32],
        signature: [8; 64],
        body: b"body".to_vec(),
    };
    let agents = r#"[{"name":"api","title":"t","status":"idle","policy":{"policy":"auto","source":"agent"},"folder":"/f","activity":"a","since":5}]"#;
    let file = FileRequest {
        hash: [6; 32],
        offset: 9,
    };
    let (room, name, founder) = (ID, label("home"), M);
    let mut lines = hex(&signing_bytes(&ID, &entry)) + "\n";
    lines += &all(
        "peer",
        &[
            PeerMessage::Hello {
                name: label("desk"),
                versions: [(M, 3)].into_iter().collect(),
                clock: 5,
            },
            PeerMessage::Entries(vec![entry.into()]),
            PeerMessage::Stored([(M, 3)].into_iter().collect()),
            PeerMessage::Agents(serde_json::from_str(agents).unwrap()),
            PeerMessage::Verifier {
                changed: 5,
                bytes: vec![1, 2],
            },
            PeerMessage::Pin {
                changed: 5,
                hash: Some(vec![1, 2]),
            },
            PeerMessage::Addresses(vec![(M, "100.64.0.1:47800".parse().unwrap())]),
            PeerMessage::Facts("{}".into()),
        ],
    );
    lines += &all(
        "ask",
        &[
            PeerAsk::File(file.clone()),
            PeerAsk::Work("{}".into()),
            PeerAsk::Proven(Opening {
                ask: "{}".into(),
                proof: None,
            }),
            PeerAsk::Proven(Opening {
                ask: "{}".into(),
                proof: Some((Knows::Password, vec![1, 2])),
            }),
        ],
    );
    lines += &all(
        "proof",
        &[ProofStep::Prove(vec![1, 2]), ProofStep::Answer("{}".into())],
    );
    lines += &all(
        "work",
        &[
            WorkAnswer::Given("{}".into()),
            WorkAnswer::Refused(WorkRefusal::Unknown),
            WorkAnswer::Refused(WorkRefusal::PinNeeded),
            WorkAnswer::Refused(WorkRefusal::Busy),
        ],
    );
    lines += &all("file", &[file]);
    lines += &all("answer", &[FileAnswer::Follows, FileAnswer::Missing]);
    let request = vec![1, 2];
    lines += &all(
        "joiner",
        &[
            JoinerMessage::Describe,
            JoinerMessage::Join {
                request: request.clone(),
            },
            JoinerMessage::Prove {
                finalization: vec![1, 2],
                name: label("desk"),
            },
            JoinerMessage::JoinUnseen {
                request: request.clone(),
            },
            JoinerMessage::DescribeAll,
            JoinerMessage::UseInvitation {
                id: [3; 8],
                request,
            },
        ],
    );
    lines += &all(
        "host",
        &[
            HostMessage::Offer {
                room,
                name: label("home"),
                machine: label("desk"),
            },
            HostMessage::Challenge {
                response: vec![1, 2],
            },
            HostMessage::Welcome { founder },
            HostMessage::Throttled {
                retry_after_secs: 5,
            },
            HostMessage::Rejected,
            HostMessage::Nothing,
            HostMessage::Admitted {
                room,
                name: label("home"),
                founder,
            },
            HostMessage::Offers(vec![(ID, label("home"), label("desk"))]),
            HostMessage::NoInvitation,
            HostMessage::AdmittedAs {
                room,
                name,
                founder,
                human: HumanId(M),
            },
        ],
    );
    // New in 0.4.0, and so at the end.
    lines += &all(
        "peer",
        &[
            PeerMessage::Secret(Packed::raw("{}".into())),
            PeerMessage::Tasks(Packed::raw("{}".into())),
        ],
    );
    // New in 0.7.0.
    lines += &all("joiner", &[JoinerMessage::DescribeOwn]);
    let own = HostMessage::Own {
        group: ID,
        name: Some(label("ann")),
        machines: vec![label("desk")],
    };
    lines += &all("host", &[own]);
    // New in 0.9.0.
    lines += &all("joiner", &[JoinerMessage::Net(r#""who""#.into())]);
    lines += &all("host", &[HostMessage::Net(r#""waits""#.into())]);
    let invitation: Invitation =
        serde_json::from_str(include_str!("../frozen/invitation.txt")).unwrap();
    lines += &format!("code {}\n", invitation.code().0);
    // New in 0.9.0.
    lines += &all("peer", &[PeerMessage::Signs(Packed::raw("{}".into()))]);
    assert_eq!(lines, include_str!("../frozen/wire.txt"));
    const { assert!(PROTOCOL >= Greeting::OWN.oldest && Greeting::OWN.oldest == 1) };
}
