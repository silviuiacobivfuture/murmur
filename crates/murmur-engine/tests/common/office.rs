//! A room with an invited Human.

use std::{collections::BTreeSet, path::Path};

use murmur_engine::Engine;
use murmur_proto::HumanId;

use super::{Machine, key, machine};

pub fn bo() -> HumanId {
    HumanId(key(2).id())
}

/// As the daemons do it: each side says who it is.
pub fn talk(a: &mut Engine, b: &mut Engine) {
    let nobody = BTreeSet::new();
    loop {
        let to_b = a.missing_for(Some(b.id()), b.versions(), &nobody, 50);
        let to_a = b.missing_for(Some(a.id()), a.versions(), &nobody, 50);
        let (to_a, to_b) = (to_a.unwrap(), to_b.unwrap());
        if to_a.is_empty() && to_b.is_empty() {
            return;
        }
        let moved = b.receive_from(Some(a.id()), to_b, 1_000).unwrap()
            + a.receive_from(Some(b.id()), to_a, 1_000).unwrap();
        // A guest does not take the word of one person for what another one hides. So it
        // waits for that one.
        if moved == 0 {
            return;
        }
    }
}

pub fn enable(engine: &mut Engine, session: &str, name: &str) {
    let name = Some(name.parse().unwrap());
    let folder = Path::new("/home/dev/project");
    engine
        .enable_agent(session, name, None, folder, 1_000)
        .unwrap();
}

/// The owner has alpha and gamma, Bo has beta.
pub fn office() -> (Machine, Machine, Machine) {
    let (mut a, mut b, mut c) = (machine(1), machine(2), machine(3));
    a.engine.found("alpha".parse().unwrap(), 1_000).unwrap();
    let gamma = "gamma".parse().unwrap();
    a.engine.admit(key(3).id(), gamma, 1_000).unwrap();
    let beta = "beta".parse().unwrap();
    let bo = "bo".parse().unwrap();
    a.engine.admit_human(bo, key(2).id(), beta, 1_000).unwrap();
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    enable(&mut a.engine, "sa", "one");
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    enable(&mut b.engine, "sb", "two");
    enable(&mut c.engine, "sc", "three");
    talk(&mut a.engine, &mut b.engine);
    talk(&mut a.engine, &mut c.engine);
    (a, b, c)
}
