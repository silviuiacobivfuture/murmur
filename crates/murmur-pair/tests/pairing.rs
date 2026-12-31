use murmur_core::MachineId;
use murmur_pair::{Asking, Bind, Context, Joiner, PairError, SharedKey, Verifier};

const PASSWORD: &str = "correct horse battery";

fn context() -> Context {
    Context {
        room: [1; 16],
        joiner: MachineId([2; 32]),
        responder: MachineId([3; 32]),
        channel: [4; 32],
    }
}

fn pair(
    verifier: &Verifier,
    password: &str,
    joiner_side: &impl Bind,
    responder_side: &impl Bind,
) -> Result<(SharedKey, SharedKey), PairError> {
    let (joiner, request) = Joiner::start(password)?;
    let (pending, response) = verifier.respond(&request, responder_side)?;
    let (joiner_key, finalization) = joiner.finish(&response, joiner_side)?;
    Ok((joiner_key, pending.finish(&finalization)?))
}

#[test]
fn right_password_agrees_on_a_fresh_key() {
    let verifier = Verifier::create(PASSWORD).unwrap();
    let (a, b) = pair(&verifier, PASSWORD, &context(), &context()).unwrap();
    assert_eq!(a.as_bytes(), b.as_bytes());
    let (again, _) = pair(&verifier, PASSWORD, &context(), &context()).unwrap();
    assert_ne!(a.as_bytes(), again.as_bytes());
}

#[test]
fn verifier_survives_a_restart() {
    let bytes = Verifier::create(PASSWORD).unwrap().to_bytes();
    let restored = Verifier::from_bytes(&bytes).unwrap();
    assert!(pair(&restored, PASSWORD, &context(), &context()).is_ok());
    assert!(!bytes.windows(7).any(|w| w == b"correct"));
}

#[test]
fn wrong_passwords_are_rejected() {
    let verifier = Verifier::create(PASSWORD).unwrap();
    for wrong in ["", "correct horse batterY", "correct horse battery "] {
        let result = pair(&verifier, wrong, &context(), &context());
        assert_eq!(result.unwrap_err(), PairError::Rejected, "{wrong:?}");
    }
}

#[test]
fn relaying_to_another_connection_or_machine_fails() {
    let verifier = Verifier::create(PASSWORD).unwrap();
    let mut other_channel = context();
    other_channel.channel = [9; 32];
    let mut other_machine = context();
    other_machine.joiner = MachineId([9; 32]);
    for other in [other_channel, other_machine] {
        let result = pair(&verifier, PASSWORD, &context(), &other);
        assert_eq!(result.unwrap_err(), PairError::Rejected);
    }
}

#[test]
fn short_passwords_are_refused_and_length_counts_characters() {
    assert!(matches!(
        Verifier::create("ééééé"),
        Err(PairError::PasswordTooShort { minimum: 10 })
    ));
}

#[test]
fn garbage_and_tampering_never_panic_or_pass() {
    let verifier = Verifier::create(PASSWORD).unwrap();
    for garbage in [&[][..], &[0; 3], &[0xff; 500]] {
        assert!(verifier.respond(garbage, &context()).is_err());
        assert!(Verifier::from_bytes(garbage).is_err());
    }
    let (joiner, request) = Joiner::start(PASSWORD).unwrap();
    let (pending, response) = verifier.respond(&request, &context()).unwrap();
    let (_, mut finalization) = joiner.finish(&response, &context()).unwrap();
    finalization[0] ^= 1;
    assert_eq!(
        pending.finish(&finalization).unwrap_err(),
        PairError::Rejected
    );
}

#[test]
fn a_password_can_be_checked_without_a_second_machine() {
    let verifier = Verifier::create("correct horse battery").unwrap();
    assert_eq!(verifier.check("correct horse battery"), Ok(()));
    assert_eq!(
        verifier.check("wrong horse battery"),
        Err(PairError::Rejected)
    );
}

/// The Human shows a PIN to another machine, for one request.
#[test]
fn a_proof_is_good_for_one_request_and_not_for_joining() {
    let asking = Asking {
        room: [1; 16],
        asker: MachineId([2; 32]),
        asked: MachineId([3; 32]),
        channel: [4; 32],
        request: [5; 32],
    };
    let verifier = Verifier::of_pin("4071").unwrap();
    pair(&verifier, "4071", &asking, &asking).unwrap();
    let others = [
        Asking {
            request: [9; 32],
            ..asking.clone()
        },
        Asking {
            asked: MachineId([9; 32]),
            ..asking.clone()
        },
        Asking {
            channel: [9; 32],
            ..asking.clone()
        },
    ];
    for other in others {
        let result = pair(&verifier, "4071", &asking, &other);
        assert_eq!(result.unwrap_err(), PairError::Rejected);
    }
    let result = pair(&verifier, "4071", &asking, &context());
    assert_eq!(result.unwrap_err(), PairError::Rejected);
    let result = pair(&verifier, "4072", &asking, &asking);
    assert_eq!(result.unwrap_err(), PairError::Rejected);
    assert!(matches!(
        Verifier::of_pin("407"),
        Err(PairError::PinTooShort { minimum: 4 })
    ));
}

#[test]
fn a_password_opens_the_same_secret_only_with_its_verifier() {
    let verifier = Verifier::create(PASSWORD).unwrap();
    let secret = verifier.open(PASSWORD).unwrap();
    let restored = Verifier::from_bytes(&verifier.to_bytes()).unwrap();
    assert_eq!(*restored.open(PASSWORD).unwrap(), *secret);
    let other = Verifier::create(PASSWORD).unwrap();
    assert_ne!(*other.open(PASSWORD).unwrap(), *secret);
    assert_eq!(
        verifier.open("a wrong password").err(),
        Some(PairError::Rejected)
    );
}
