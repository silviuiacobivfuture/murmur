//! The scenes of the map for the preview.

use murmur_proto::{Delivery, Reply, Request};

use super::{World, crowd, data};

/// One agent told another one something, just now.
pub fn talk(world: &mut World, from: (usize, usize), to: (usize, usize), minutes: u64) {
    let machines = &world.status.machines;
    let (author, receiver) = (&machines[from.0], &machines[to.0]);
    let number = 5000 + u64::try_from(world.history.len()).unwrap();
    let to = format!("{}@{}", receiver.agents[to.1].name, receiver.name);
    let sender = author.agents[from.1].name.clone();
    let mut item = data::message(
        number,
        (author.id.0[0], author.name.as_str(), sender.as_str()),
        (receiver.id.0[0], &to),
        minutes,
        "The new build is ready. Can you look at the first page?",
    );
    item.state = Some(Delivery::Delivered);
    world.history.insert(0, item);
}

pub fn play(command: &str, world: &mut World) -> bool {
    let Some(scene) = command.strip_prefix("map ") else {
        return false;
    };
    let words: Vec<_> = scene.split(' ').collect();
    match words[..] {
        ["agents", count] => {
            let count = count.parse().unwrap();
            if count < 4 {
                world.status.machines.truncate(1);
            }
            crowd::fill(&mut world.status, count);
        }
        ["rooms", count] => crowd::rooms(&mut world.status, count.parse().unwrap()),
        ["talk"] => talk(world, (2, 0), (0, 0), 0),
        ["talks"] => {
            for (from, to, minutes) in [
                ((0, 0), (1, 0), 1),
                ((1, 1), (0, 1), 2),
                ((2, 0), (1, 2), 3),
                ((0, 1), (0, 0), 3),
            ] {
                talk(world, from, to, minutes);
            }
        }
        ["lead"] => {
            let machine = &world.status.machines[0];
            let lead = format!("{}@{}", machine.agents[0].name, machine.name);
            world.status.lead = Some(lead.parse().unwrap());
        }
        ["asks", count] => crowd::ask(&mut world.status, count.parse().unwrap()),
        ["waits"] => crowd::wait(&mut world.status),
        _ => return false,
    }
    true
}

/// Moves an agent. A refused move stays in what was asked.
pub fn answer(request: &Request, world: &mut World) -> Option<Reply> {
    if !crowd::is_move(request) {
        return None;
    }
    world.asked.push(request.clone());
    if let Some(failure) = &world.refuse {
        return Some(Reply::Failed(failure.clone()));
    }
    crowd::answer(request, &mut world.status)
}
