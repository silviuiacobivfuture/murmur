//! The trusted nets, the machines that may work on each, and the one that the
//! room belongs to.

use std::collections::BTreeMap;

use murmur_core::{Label, MachineId, NameError, Named};
use murmur_proto::{Event, NetId, NetInfo};

use crate::{Engine, EngineError, members::Moment};

/// More than anybody needs, so that a list stays readable.
const MAX_NETS: usize = 32;

/// The latest change of each part, so that machines that hear of them in any
/// order agree.
#[derive(Debug, Default)]
pub(crate) struct Nets {
    /// `None` once a net is no longer trusted.
    names: BTreeMap<NetId, (Moment, Option<Label>)>,
    allowed: BTreeMap<(NetId, MachineId), (Moment, bool)>,
    room: Option<(Moment, NetId)>,
}

fn replace<K: Ord, V>(map: &mut BTreeMap<K, (Moment, V)>, key: K, at: Moment, value: V) {
    if map.get(&key).is_none_or(|current| current.0 < at) {
        map.insert(key, (at, value));
    }
}

impl Nets {
    /// Notes what the log says, if it is about nets.
    pub(crate) fn learn(&mut self, at: Moment, event: &Event) {
        match event {
            Event::NetNamed { net, name } if net.is_valid() => {
                replace(&mut self.names, net.clone(), at, name.clone());
            }
            Event::NetAllowed {
                net,
                machine,
                allowed,
            } if net.is_valid() => {
                replace(&mut self.allowed, (net.clone(), *machine), at, *allowed);
            }
            Event::RoomMoved { net }
                if net.is_valid() && self.room.as_ref().is_none_or(|(old, _)| *old < at) =>
            {
                self.room = Some((at, net.clone()));
            }
            _ => {}
        }
    }

    /// Two machines may have given one name at the same time. The first in the
    /// list has it, on every machine.
    fn find(&self, name: &Label) -> Option<&NetId> {
        let mut trusted = self.trusted();
        trusted.find(|(_, known)| *known == name).map(|(id, _)| id)
    }

    fn trusted(&self) -> impl Iterator<Item = (&NetId, &Label)> {
        let trusted = self.names.iter();
        trusted.filter_map(|(id, (_, name))| Some((id, name.as_ref()?)))
    }

    fn registered(&self, net: &NetId, machine: MachineId) -> Option<bool> {
        let known = self.allowed.get(&(net.clone(), machine));
        known.map(|(_, allowed)| *allowed)
    }

    /// Nothing may be said yet about a machine on the room's net: it proved
    /// the password to an older murmur, or that entry has not arrived.
    fn is_allowed(&self, net: &NetId, machine: MachineId) -> bool {
        let is_room = self.room.as_ref().is_some_and(|(_, id)| id == net);
        self.registered(net, machine).unwrap_or(is_room)
    }
}

impl Engine {
    /// The trusted nets in the order of their names.
    pub fn nets(&self) -> Vec<NetInfo> {
        let mut machines = self.machines();
        machines.sort_by(|a, b| a.1.cmp(&b.1));
        let mut nets: Vec<_> = self
            .nets
            .trusted()
            .map(|(id, name)| NetInfo {
                name: name.clone(),
                id: id.clone(),
                machines: machines
                    .iter()
                    .filter(|(machine, _)| self.nets.is_allowed(id, *machine))
                    .map(|(_, name)| name.clone())
                    .collect(),
            })
            .collect();
        nets.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        nets
    }

    /// The net the room belongs to, unless it is from before there were any.
    pub fn room_net(&self) -> Option<&NetId> {
        self.nets.room.as_ref().map(|(_, net)| net)
    }

    /// The name of a net, if it is trusted.
    pub fn net_name(&self, id: &NetId) -> Option<Label> {
        self.nets.names.get(id)?.1.clone()
    }

    pub fn find_net(&self, name: &Label) -> Result<NetId, EngineError> {
        let found = self.nets.find(name).cloned();
        found.ok_or_else(|| EngineError::UnknownNet(name.clone()))
    }

    /// Whether a machine is registered for the room's net.
    pub fn may_connect(&self, machine: MachineId) -> bool {
        let net = self.room_net();
        net.is_none_or(|net| self.nets.is_allowed(net, machine))
    }

    pub fn may_work_on(&self, machine: MachineId, net: &NetId) -> bool {
        self.nets.is_allowed(net, machine)
    }

    /// Trusts a net, or gives it a new name. This machine may work on it.
    pub fn name_net(&mut self, id: NetId, name: Label, now: u64) -> Result<(), EngineError> {
        self.require_owner()?;
        if !id.is_valid() {
            return Err(EngineError::Internal);
        }
        let is_new = self.net_name(&id).is_none();
        match self.nets.find(&name) {
            Some(known) if *known == id => {}
            Some(_) => {
                let taken: Vec<_> = self.nets.trusted().map(|(_, name)| name.clone()).collect();
                return Err(NameError::taken(Named::Net, &name, None, &taken).into());
            }
            None if is_new && self.nets.trusted().count() >= MAX_NETS => {
                return Err(EngineError::TooManyNets);
            }
            None => self.record_name(id.clone(), Some(name), now)?,
        }
        if is_new {
            self.register(id, self.id(), true, now)?;
        }
        Ok(())
    }

    /// No longer trusts a net. The room must not be on it.
    pub fn forget_net(&mut self, name: &Label, now: u64) -> Result<(), EngineError> {
        self.require_owner()?;
        let id = self.find_net(name)?;
        if self.room_net() == Some(&id) {
            return Err(EngineError::NetInUse(name.clone()));
        }
        // Trusting it again later must not bring these back.
        let known = self.nets.allowed.iter();
        let machines: Vec<_> = known
            .filter(|((net, _), (_, allowed))| *net == id && *allowed)
            .map(|((_, machine), _)| *machine)
            .collect();
        for machine in machines {
            self.register(id.clone(), machine, false, now)?;
        }
        self.record_name(id, None, now)
    }

    /// Lets a machine work on a net, or no longer.
    pub fn allow_on_net(
        &mut self,
        name: &Label,
        machine: &Label,
        allowed: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        self.require_owner()?;
        let id = self.find_net(name)?;
        let machine = self.require_machine(machine)?;
        // It could not take this back, since the others would not hear it.
        if !allowed && machine == self.id() && self.room_net() == Some(&id) {
            return Err(EngineError::NetInUse(name.clone()));
        }
        self.register(id, machine, allowed, now)
    }

    /// Moves the room to a trusted net, and all of its machines with it.
    pub fn move_room(&mut self, name: &Label, now: u64) -> Result<(), EngineError> {
        self.require_owner()?;
        let net = self.find_net(name)?;
        for (machine, _) in self.machines() {
            // One that was taken off this net stays off, except the one the
            // Human is using.
            if machine == self.id() || self.nets.registered(&net, machine).is_none() {
                self.register(net.clone(), machine, true, now)?;
            }
        }
        if self.room_net() != Some(&net) {
            let replaced = self.nets.room.as_ref().map(|(at, _)| at.0);
            self.record_over(replaced, Event::RoomMoved { net }, now)?;
        }
        Ok(())
    }

    fn record_name(
        &mut self,
        net: NetId,
        name: Option<Label>,
        now: u64,
    ) -> Result<(), EngineError> {
        let replaced = self.nets.names.get(&net).map(|(at, _)| at.0);
        self.record_over(replaced, Event::NetNamed { net, name }, now)?;
        Ok(())
    }

    pub(crate) fn register(
        &mut self,
        net: NetId,
        machine: MachineId,
        allowed: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        if self.nets.registered(&net, machine) == Some(allowed) {
            return Ok(());
        }
        let known = self.nets.allowed.get(&(net.clone(), machine));
        let replaced = known.map(|(at, _)| at.0);
        let event = Event::NetAllowed {
            net,
            machine,
            allowed,
        };
        self.record_over(replaced, event, now)?;
        Ok(())
    }
}
