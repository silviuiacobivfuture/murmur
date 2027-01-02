use serde::{Deserialize, Serialize};

use super::*;

#[derive(Default)]
struct Memory {
    saved: Arc<Mutex<Vec<Phone>>>,
    broken: bool,
}

impl PhoneStore for Memory {
    fn load(&self) -> Result<Vec<Phone>, String> {
        Ok(lock(&self.saved).clone())
    }
    fn save(&self, phones: &[Phone]) -> Result<(), String> {
        if self.broken {
            return Err("the disk is full".into());
        }
        *lock(&self.saved) = phones.to_vec();
        Ok(())
    }
}

fn label(text: &str) -> Label {
    text.parse().unwrap()
}

const GIVEN: Given = Given {
    by: murmur_core::MachineId([1; 32]),
    at: murmur_core::Timestamp {
        millis: 1,
        counter: 0,
    },
};

#[test]
fn tokens_survive_a_restart_but_are_stored_only_as_hashes() {
    let saved = Arc::new(Mutex::new(Vec::new()));
    let store = || {
        Box::new(Memory {
            saved: saved.clone(),
            broken: false,
        })
    };
    let (_, _, token) = Phones::open(store())
        .unwrap()
        .add(&label("pixel"), &[])
        .unwrap();
    assert!(
        !serde_json::to_string(&*lock(&saved))
            .unwrap()
            .contains(&token)
    );

    let phones = Phones::open(store()).unwrap();
    let paired = phones.authenticate(&token).unwrap();
    assert_eq!(paired.name, label("pixel"));
    phones.revoke(&label("pixel")).unwrap();
    assert!(paired.revoked.has_changed().is_err());
    assert!(phones.authenticate(&token).is_none());
    assert!(lock(&saved).is_empty());
    assert!(phones.revoke(&label("pixel")).is_err());
}

#[test]
fn phones_of_another_room_keep_their_cookies() {
    let [old, new] = [(); 2].map(|()| Phones::open(Box::<Memory>::default()).unwrap());
    let (_, _, first) = old.add(&label("pixel"), &[]).unwrap();
    let (_, _, second) = new.add(&label("pixel"), &[]).unwrap();
    for _ in 0..2 {
        new.adopt(old.list()).unwrap();
        let named = |token: &str| new.authenticate(token).unwrap().name;
        assert_eq!(named(&first), label("pixel-2"));
        assert_eq!(named(&second), label("pixel"));
        assert_eq!(new.list().len(), 2);
    }
}

#[test]
fn names_stay_unique_and_the_number_of_phones_is_limited() {
    let phones = Phones::open(Box::<Memory>::default()).unwrap();
    let long = label(&"a".repeat(63));
    for _ in 0..MAX_PHONES {
        phones.add(&long, &[]).unwrap();
    }
    let mut names: Vec<_> = phones.list().into_iter().map(|p| p.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), MAX_PHONES);
    assert_eq!(phones.add(&long, &[]), Err(WebError::TooManyPhones));
}

#[test]
fn a_phone_that_cannot_be_saved_is_not_let_in() {
    let phones = Phones::open(Box::new(Memory {
        broken: true,
        ..Memory::default()
    }))
    .unwrap();
    assert!(matches!(
        phones.add(&label("pixel"), &[]),
        Err(WebError::Store(_))
    ));
    assert!(phones.list().is_empty());
}

#[test]
fn the_oldest_stream_gives_way() {
    let phones = Phones::open(Box::<Memory>::default()).unwrap();
    let (_, name, _) = phones.add(&label("pixel"), &[]).unwrap();
    let mut open: Vec<_> = (0..=MAX_STREAMS)
        .map(|_| phones.open_stream(&name).unwrap())
        .collect();
    use tokio::sync::oneshot::error::TryRecvError::{Closed, Empty};
    assert_eq!(open[0].try_recv(), Err(Closed));
    assert_eq!(open[1].try_recv(), Err(Empty));
}

#[test]
fn a_phone_from_another_machine_has_one_cookie_here() {
    let phones = Phones::open(Box::<Memory>::default()).unwrap();
    let id = PhoneId([1; 16]);
    let first = phones.let_in(id, label("pixel"), GIVEN).unwrap();
    let paired = phones.authenticate(&first).unwrap();
    assert_eq!(paired.id, Some(id));
    let second = phones.let_in(id, label("pixel"), GIVEN).unwrap();
    assert!(phones.authenticate(&first).is_none());
    assert!(paired.revoked.has_changed().is_err());
    assert!(phones.authenticate(&second).is_some());
    assert_eq!(phones.list().len(), 1);
    assert_eq!(phones.list()[0].given, Some(GIVEN));
    // Nobody else gets the name of a phone that is known elsewhere.
    let (_, name, _) = phones.add(&label("tab"), &[label("tab")]).unwrap();
    assert_eq!(name, label("tab-2"));
    assert!(phones.shut_out(|phone| phone.id == Some(id)).unwrap());
    assert!(!phones.shut_out(|phone| phone.id == Some(id)).unwrap());
    assert!(phones.authenticate(&second).is_none());
}

#[test]
fn phones_of_an_older_version_get_an_id_and_keep_their_cookie() {
    let saved = Arc::new(Mutex::new(Vec::new()));
    let store = Memory {
        saved: saved.clone(),
        broken: false,
    };
    let old = format!(
        r#"[{{"name":"pixel","token_hash":{:?},"paired":{}}}]"#,
        hash("token").as_bytes(),
        unix_millis(SystemTime::now())
    );
    *lock(&saved) = serde_json::from_str(&old).unwrap();
    let phones = Phones::open(Box::new(store)).unwrap();
    assert_eq!(phones.authenticate("token").unwrap().id, None);
    phones.identify().unwrap();
    let paired = phones.authenticate("token").unwrap();
    let id = paired.id.unwrap();
    phones.identify().unwrap();
    phones.rename(id, &label("anna")).unwrap();
    assert_eq!(lock(&saved)[0].id, Some(id));
    assert_eq!(lock(&saved)[0].name, label("anna"));
    assert!(paired.revoked.has_changed().is_ok(), "nothing was cut off");
}

/// A Human can go back to 0.6.0, which knows no keys. It reads the list as it is, and
/// this version reads what that one wrote.
#[test]
fn an_older_version_reads_a_phone_that_has_a_key() {
    #[derive(Serialize, Deserialize)]
    struct Old {
        name: Label,
        token_hash: [u8; 32],
        paired: u64,
        #[serde(default)]
        id: Option<PhoneId>,
        #[serde(default)]
        given: Option<Given>,
    }
    let phones = Phones::open(Box::new(Memory::default())).unwrap();
    let (_, name, token) = phones.add(&label("pixel"), &[]).unwrap();
    let plain = serde_json::to_string(&phones.list()).unwrap();
    assert!(!plain.contains("key"), "as before without one");
    let key =
        "BO5HCEChHvjteFdxmJBb-4qPp4AP8PQ-REm1vhmgeeaJRFwA8kc-OSz-W2ZZ-YcWhxKkpzNgBjjrR2AcxwMK-9o";
    let key = PhoneKey::try_from(key.to_owned()).unwrap();
    let paired = phones.authenticate(&token).unwrap();
    phones.set_key(&paired, key).unwrap();

    let stored = serde_json::to_string(&phones.list()).unwrap();
    let again: Vec<Phone> = serde_json::from_str(&stored).unwrap();
    assert_eq!(again[0].key, Some(key));
    let old: Vec<Old> = serde_json::from_str(&stored).unwrap();
    assert_eq!(
        (&old[0].name, old[0].token_hash),
        (&name, again[0].token_hash)
    );
    let back = serde_json::to_string(&old).unwrap();
    let back: Vec<Phone> = serde_json::from_str(&back).unwrap();
    assert_eq!((back[0].key, back[0].id), (None, again[0].id));
}

/// A pass that somebody copied must not replace a phone that signs.
#[test]
fn a_pass_does_not_take_a_key_away() {
    let phones = Phones::open(Box::new(Memory::default())).unwrap();
    let id = random_id().unwrap();
    let let_in = || phones.let_in(id, label("pixel"), GIVEN);
    let first = let_in().unwrap();
    let token = let_in().unwrap();
    assert!(phones.authenticate(&first).is_none());
    let key =
        "BO5HCEChHvjteFdxmJBb-4qPp4AP8PQ-REm1vhmgeeaJRFwA8kc-OSz-W2ZZ-YcWhxKkpzNgBjjrR2AcxwMK-9o";
    let paired = phones.authenticate(&token).unwrap();
    let key = PhoneKey::try_from(key.to_owned()).unwrap();
    phones.set_key(&paired, key).unwrap();
    assert_eq!(let_in(), Err(WebError::Unsigned));
    assert!(phones.authenticate(&token).is_some());
}
