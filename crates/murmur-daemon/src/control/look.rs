//! Everything that can be set on this machine, as it is now.

use murmur_core::Popups;
use murmur_proto::{Allowed, Area, ControlReply, ControlRoom, LocalAsk, MachineSettings};

use super::program;
use crate::{
    DaemonError,
    defaults::{self, Kind},
    house::{House, Room, hex},
    hub::Hub,
    human, nets, phones, route,
    shared::{self, POPUPS},
    upkeep, web,
};

/// About `room`. `shared` is the one through which somebody asks.
pub(super) async fn settings(
    house: &House,
    room: &Room,
    shared: &Hub,
) -> Result<ControlReply, DaemonError> {
    let hub = &room.hub;
    let allowed = |area| {
        hub.with(|active| {
            let engine = &active.engine;
            Ok::<_, DaemonError>(match human::is_open(engine, area)? {
                true => Allowed::Yes,
                false if human::is_paused(engine, area)? => Allowed::Paused,
                false => Allowed::No,
            })
        })
    };
    let popups = hub.with(|active| shared::load::<Popups>(&active.engine, POPUPS))?;
    let local = program::ask(house, LocalAsk::Look).await;
    let (local, local_problem) = match local {
        Ok(reply) => (reply.place, None),
        Err(error) => (None, Some(error.failure())),
    };
    let infos = house.room_infos(hub).into_iter();
    let own = shared.room_id().map(|id| hex(&id));
    let page = web::room(house);
    let settings = MachineSettings {
        control: allowed(Area::Control)?,
        starts: allowed(Area::Starts)?,
        ssh: allowed(Area::Ssh)?,
        popups: popups.map_or_else(Popups::default, |(_, popups)| popups),
        fast_sending: upkeep::is_fast(house),
        update_check: !hub.fleet.news.is_off(),
        always_ask: route::always_asks(house)?,
        storage: upkeep::storage(hub)?,
        default_password: defaults::is_set(house, Kind::Password)?,
        default_pin: defaults::is_set(house, Kind::Pin)?,
        page: page.hub.web.address(),
        phones: phones::names(&page.hub),
        rooms: infos
            .map(|info| ControlRoom {
                is_shared: Some(&info.id) == own.as_ref(),
                id: info.id,
                name: info.name,
                machines: info.machines,
            })
            .collect(),
        // Without the client of a network there are none.
        nets: nets::nets(hub).await.ok(),
        local,
        local_problem,
    };
    Ok(ControlReply::Settings(Box::new(settings)))
}
