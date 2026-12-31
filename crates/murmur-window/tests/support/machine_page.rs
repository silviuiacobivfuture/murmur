//! The page of a machine, and what is changed about machines and their agents.

use std::time::{Duration, Instant};

use egui_kittest::kittest::Queryable;
use murmur_core::Policy;
use murmur_proto::{Request, Scope, Status};

use super::stage::Stage;

pub fn change(request: &Request, status: &mut Status) {
    match request {
        Request::SetPolicy {
            scope: Scope::Agent(address),
            policy,
        } => {
            for machine in status.machines.iter_mut().filter(|m| m.online) {
                let here = machine.name == address.machine;
                for agent in &mut machine.agents {
                    if here && agent.name == address.agent {
                        agent.policy = Policy::resolve(*policy, None);
                    }
                }
            }
        }
        Request::RenameMachine { machine, name } => {
            let mut all = status.machines.iter_mut();
            if let Some(known) = all.find(|one| one.name == *machine) {
                known.name = name.clone();
            }
        }
        _ => {}
    }
}

impl Stage {
    /// Shows the page of a machine.
    pub fn machine(&mut self, name: &str) {
        self.view("Machines");
        self.reach(&format!("Open {name}, "));
        self.wait_until_steady();
    }

    /// The parts of a machine arrive one after the other, and each moves what is
    /// below it. A press in between would hit something else.
    fn wait_until_steady(&mut self) {
        let parts = [
            "Disk",
            "Terminal",
            "What it is",
            "Settings",
            "Check and repair",
        ];
        let (start, mut since, mut before) = (Instant::now(), Instant::now(), Vec::new());
        while since.elapsed() < Duration::from_millis(300) {
            assert!(start.elapsed() < Duration::from_secs(8), "it still moves");
            std::thread::sleep(Duration::from_millis(10));
            self.settle();
            let all = parts
                .iter()
                .flat_map(|one| self.window.query_all_by_label(one));
            let now: Vec<_> = all.map(|node| node.rect().top()).collect();
            if now != before {
                (since, before) = (Instant::now(), now);
            }
        }
    }
}
