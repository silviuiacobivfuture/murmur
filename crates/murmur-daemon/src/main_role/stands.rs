//! Who stands in for the main machine.

use murmur_core::Label;
use murmur_engine::{EngineError, MainChoice};

use super::holder;
use crate::{
    DaemonError, RoleError,
    house::House,
    hub::{Hub, lock, now},
    web,
};

/// Chooses who stands in, by name, for `Request::SetMainOrder`.
pub(crate) fn set_order(house: &House, hub: &Hub, names: &[Label]) -> Result<(), DaemonError> {
    let home = web::home(house, hub)?;
    let main = lock(&house.main_role.picture).main;
    let page = holder(house).is_some();
    home.update(|engine| {
        let machines = engine.machines();
        let find = |name: &Label| {
            let found = machines.iter().find(|(_, known)| known == name);
            let (id, _) = found.ok_or_else(|| EngineError::UnknownMachine(name.clone()))?;
            match engine.is_same_human(*id) {
                true => Ok(*id),
                false => Err(DaemonError::from(RoleError::NotYours)),
            }
        };
        let order = names.iter().map(find).collect::<Result<Vec<_>, _>>()?;
        let choice = match engine.main_choice() {
            Some(before) => MainChoice { order, ..before },
            None => MainChoice {
                page,
                main: main.unwrap_or_else(|| engine.id()),
                order,
            },
        };
        engine.choose_main(choice, now())?;
        Ok::<_, DaemonError>(())
    })
}
