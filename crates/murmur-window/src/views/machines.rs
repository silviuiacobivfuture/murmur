//! The machines of the room at a glance: whether each is there, how busy it is and what
//! needs a look. Each opens its page, where all that can be done with it is.

use eframe::egui::{Align, CornerRadius, Id, Layout, Sense, Ui, vec2};
use murmur_core::{Label as Name, MachineId};
use murmur_proto::{Area, MachineInfo, Request, Status, Update, Warning, WarningKind};

use super::{fleet, home, offer, overview::ALONE, told, updates};
use crate::{
    action::Action,
    app::App,
    control::NEEDS_LOGIN,
    icons,
    kit::{self, Entry, Row},
    machines::values::{Metric, Now},
    outbox::Change,
    overlays::{Overlay, confirm::Confirm, login, permit, pin::PinPrompt, rename::Rename},
    people, text,
    theme::{self, Palette, Tone},
};

/// Below this the buttons would leave no room for the name.
pub const NARROW: f32 = 560.0;
const LOG_IN: &str = "Log in with your murmur password to see how busy your machines are.";
/// The widest that a value of a machine gets.
const VALUE: f32 = 200.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let about = in_short(app);
    super::header(app, ui, "Machines", &about, |_, _| {});
    kit::column(ui, "machines", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        // Said once, and not in each row.
        if app.model.is_locked() {
            if offer::first(
                app,
                ui,
                "Unlock",
                "Unlock to see how busy your machines are.",
            ) {
                app.overlay = Some(Overlay::Pin(PinPrompt::unlock()));
            }
        } else if status.machines.iter().any(|one| needs_login(app, one))
            && offer::first(app, ui, "Log in", LOG_IN)
        {
            login::hold(&mut app.overlay, None, NEEDS_LOGIN[0]);
        }
        told::show(app, ui);
        offer::show(app, ui);
        let (own, others): (Vec<_>, Vec<_>) = status.machines.iter().partition(|m| !m.is_foreign);
        for machine in in_order(app, ui, &status, own) {
            line(app, ui, &status, machine);
        }
        if status.machines.len() == 1 {
            kit::note(ui, ALONE);
            ui.add_space(home::AFTER);
        }
        if !others.is_empty() {
            ui.add_space(8.0);
            kit::heading(ui, "Of others");
            for machine in others {
                line(app, ui, &status, machine);
            }
        }
        ui.add_space(8.0);
        kit::section(
            ui,
            "New versions",
            |_| {},
            |ui| {
                fleet::update_all(app, ui, &status);
                updates::settings(app, ui, &status);
            },
        );
    });
}

/// Whether its values wait for the murmur password on this machine.
fn needs_login(app: &App, machine: &MachineInfo) -> bool {
    let known = app.gauges(machine.id).filter(|known| known.live.is_none());
    let failure = known.and_then(|known| known.failure.as_ref());
    app.silent(machine).is_none() && failure.is_some_and(|why| why.code == NEEDS_LOGIN[0])
}

/// What needs a look comes first, then the one that serves the page, and the others by name. While
/// the view is open the order stays, so that no row moves under the pointer.
fn in_order<'a>(
    app: &App,
    ui: &Ui,
    status: &Status,
    mut all: Vec<&'a MachineInfo>,
) -> Vec<&'a MachineInfo> {
    let key = Id::unique("order of the machines");
    let now = ui.ctx().cumulative_pass_nr();
    let before: Option<(u64, Vec<MachineId>)> = ui.data(|data| data.get_temp(key));
    // Another view was shown since, or other machines are there.
    let kept = before.filter(|(at, order)| {
        now <= at + 1 && order.len() == all.len() && all.iter().all(|one| order.contains(&one.id))
    });
    let rank = |machine: &MachineInfo| {
        if trouble(app, machine).is_some() {
            0
        } else if serves(status, machine) {
            1
        } else if machine.online {
            2
        } else {
            3
        }
    };
    match kept {
        Some((_, order)) => {
            all.sort_by_key(|one| order.iter().position(|id| *id == one.id));
        }
        None => all.sort_by(|a, b| (rank(a), &a.name).cmp(&(rank(b), &b.name))),
    }
    let order: Vec<_> = all.iter().map(|one| one.id).collect();
    ui.data_mut(|data| data.insert_temp(key, (now, order)));
    all
}

fn serves(status: &Status, machine: &MachineInfo) -> bool {
    let page = status.roles.page.as_ref();
    page.is_some_and(|page| page.machine.as_ref() == Some(&machine.name))
}

/// What is wrong with a machine now, in short.
fn trouble(app: &App, machine: &MachineInfo) -> Option<String> {
    let known = app.gauges(machine.id).filter(|_| machine.online);
    if let Some(known) = known
        && let Some(first) = known.warnings.first()
    {
        let words = warning(first);
        return Some(match known.warnings.len() - 1 {
            0 => words,
            more => format!("{words} and {more} more"),
        });
    }
    let update = machine.facts.as_ref()?.update.as_ref()?;
    matches!(update, Update::Failed(_)).then(|| "The update failed".into())
}

fn warning(warning: &Warning) -> String {
    match warning.kind {
        WarningKind::DiskFull => "Disk almost full".into(),
        WarningKind::TooHot if warning.about.is_empty() => "Too hot".into(),
        WarningKind::TooHot => format!("{} too hot", text::one_line(&warning.about, 30)),
        WarningKind::MemoryShort => "Little memory left".into(),
        WarningKind::Other => "Needs a look".into(),
    }
}

/// One machine, which opens its page.
fn line(app: &mut App, ui: &mut Ui, status: &Status, machine: &MachineInfo) {
    let name = machine.name.as_str();
    let trouble = trouble(app, machine);
    let about = about(status, machine);
    let known = app.gauges(machine.id);
    let known = known.filter(|_| app.silent(machine).is_none());
    let values: Vec<(&str, Now)> = known
        .and_then(|known| {
            let live = known.live.as_ref()?;
            let all = [
                (Metric::Cpu, "CPU"),
                (Metric::Memory, "Memory"),
                (Metric::Full, "Disk"),
            ];
            Some(
                all.map(|(metric, name)| (name, metric.now(live, known)))
                    .into(),
            )
        })
        .unwrap_or_default();
    let waits = needs_login(app, machine);
    let failure = known.filter(|known| known.live.is_none() && !waits);
    let failure = failure.and_then(|known| known.failure.as_ref());
    let failure = failure.map(|failure| match failure.code.as_str() {
        "machine.outdated" => "Needs a newer murmur".to_owned(),
        _ => format!("No values: {}", text::one_line(&failure.message, 120)),
    });
    let whose = people::other(machine).map(|name| format!("of {name}"));
    let said = values.iter().map(|(name, now)| match now.is_missing {
        true => format!("{name}: {}", now.about),
        false => format!("{name} {}", now.text),
    });
    let words = [Some(name.to_owned()), Some(about.clone()), whose];
    let words = words.into_iter().chain([trouble.clone(), failure.clone()]);
    let words: Vec<_> = words.flatten().chain(said).collect();
    // The room for its values is there before they are, so that no row moves.
    let has_bars = !waits && failure.is_none() && app.silent(machine).is_none();
    let height = match (has_bars, &failure) {
        (true, _) => 88.0,
        (_, Some(_)) => 76.0,
        _ => 56.0,
    };
    let row = Row {
        id: Id::unique(("machine", machine.id)),
        height,
        selected: false,
        bleed: kit::PADDING,
        name: &format!("Open {}", words.join(", ")),
    };
    let opened = kit::row(ui, &row, |ui| {
        let glyph = match machine.online {
            true => kit::machine_icon(machine.is_this),
            false => icons::WIFI_SLASH,
        };
        kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
        kit::right(ui, |ui| {
            kit::leads(ui);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let rest = height - 40.0 - if has_bars { 32.0 } else { 0.0 };
                ui.add_space((rest - if failure.is_some() { 18.0 } else { 0.0 }) / 2.0);
                kit::line(ui, 22.0, |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let rest = trouble.as_ref();
                    let rest =
                        rest.map_or(0.0, |one| 8.0 + kit::badge_width(ui, icons::WARNING, one));
                    people::named(ui, machine, theme::medium(theme::BODY), rest);
                    if let Some(trouble) = &trouble {
                        kit::badge(ui, icons::WARNING, trouble, Tone::Warn);
                    }
                });
                let small = theme::regular(theme::SMALL);
                kit::text(ui, &about, small.clone(), Some(Tone::Plain));
                if let Some(failure) = &failure {
                    kit::text(ui, failure, small, Some(Tone::Warn));
                }
                if !values.is_empty() {
                    ui.add_space(6.0);
                    bars(ui, &values);
                }
            });
        });
    });
    if opened.clicked() {
        app.open_machine(&machine.name);
    }
}

fn about(status: &Status, machine: &MachineInfo) -> String {
    let state = if machine.online { "Online" } else { "Offline" };
    let mut all = vec![state.to_owned()];
    if serves(status, machine) {
        all.push("serves the page".into());
    }
    if machine.is_this {
        all.push("this machine".into());
    }
    all.push(match machine.agents.len() {
        0 => "no agents".into(),
        count => text::plural(count as u64, "agent", "agents"),
    });
    all.join(" · ")
}

/// Side by side: the name of a value, how much it is, and that as a bar.
fn bars(ui: &mut Ui, values: &[(&str, Now)]) {
    let p = Palette::of(ui);
    let gap = 16.0;
    let count = values.len() as f32;
    let width = ((ui.available_width() - gap * (count - 1.0)) / count).min(VALUE);
    let all = vec2(width * count + gap * (count - 1.0), 26.0);
    let (rect, _) = ui.allocate_exact_size(all, Sense::hover());
    let painter = ui.painter();
    for (index, (name, now)) in values.iter().enumerate() {
        let left = rect.min + vec2(index as f32 * (width + gap), 0.0);
        let color = now.tone.map_or(p.accent, |tone| p.tone(tone));
        let word = if now.is_missing { "none" } else { &now.text };
        let word = painter.layout_no_wrap(word.into(), theme::medium(theme::SMALL), p.text);
        let small =
            |name: &str| painter.layout_no_wrap(name.into(), theme::regular(theme::SMALL), p.soft);
        let long = small(name);
        // The smallest phone has no room for "Memory".
        let is_short = *name == "Memory" && long.size().x + word.size().x + 6.0 > width;
        let name = if is_short { small("RAM") } else { long };
        let at = left + vec2(width - word.size().x, 0.0);
        painter.galley(left, name, p.soft);
        painter.galley(at, word, p.text);
        let share = f32::from(now.share.unwrap_or(0)) / 1000.0;
        bar(ui, left + vec2(0.0, 20.0), width, (share, color));
    }
}

/// How much of all something is, for where the words are beside it.
pub fn bar(
    ui: &Ui,
    at: eframe::egui::Pos2,
    width: f32,
    (share, color): (f32, eframe::egui::Color32),
) {
    let p = Palette::of(ui);
    let all = eframe::egui::Rect::from_min_size(at, vec2(width, 5.0));
    let round = CornerRadius::same(3);
    ui.painter().rect_filled(all, round, p.raised);
    let mut part = all;
    part.set_width(width * share.clamp(0.0, 1.0));
    ui.painter().rect_filled(part, round, color);
}

/// How many there are, and how many of them are not there.
pub fn in_short(app: &App) -> String {
    let machines = app.model.status.iter().flat_map(|status| &status.machines);
    let away = machines.clone().filter(|machine| !machine.online).count();
    let all = text::plural(machines.count() as u64, "machine", "machines");
    match away {
        0 => all,
        away => format!("{all}, {away} offline"),
    }
}

/// What is seldom done with a machine. The owner of a room can send any away.
pub fn machine_menu(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let blocked = app.model.blocked();
    let own = "Remove this machine from another one, or leave the room on its page";
    let mut entries = Vec::new();
    if !machine.is_foreign {
        entries.push(Entry {
            glyph: icons::PENCIL_SIMPLE,
            name: "Rename",
            about: "Its agents and messages stay.",
            blocked,
        });
    }
    if !machine.is_foreign {
        entries.push(Entry {
            glyph: icons::LOCK_OPEN,
            name: "Allow other machines here",
            about: "They and your phone can then work on it.",
            blocked,
        });
    }
    if !machine.is_foreign || app.model.guest().is_none() {
        entries.push(Entry {
            glyph: icons::TRASH,
            name: "Remove from the room",
            about: joins_again(machine),
            blocked: machine.is_this.then_some(own).or(blocked),
        });
    }
    if entries.is_empty() {
        return;
    }
    let name = format!("More for {}", machine.name);
    let chosen = kit::action_menu(ui, "machine menu", &name, &entries);
    match chosen.map(|chosen| entries[chosen].glyph) {
        Some(icons::PENCIL_SIMPLE) => app.overlay = Some(Overlay::Rename(Rename::new(machine))),
        Some(icons::LOCK_OPEN) => permit::open_for(app, &machine.name, &Area::ALL),
        Some(_) => app.overlay = Some(Overlay::Confirm(remove_machine(machine))),
        None => {}
    }
}

pub fn dismiss(machine: &MachineInfo, agent: &Name) -> Confirm {
    let address = murmur_core::Address {
        agent: agent.clone(),
        machine: machine.name.clone(),
    };
    Confirm::act(
        format!("Remove {address} from the room?"),
        "It stops receiving messages and has no role or project here any more. The Claude session keeps \
             running and can join again. Its messages stay in the history."
            .into(),
        "Remove agent",
        Action::Change(Change::Dismiss {
            machine: machine.id,
            agent: agent.clone(),
        }),
        Request::DismissAgent {
            agent: address,
            next: None,
        },
    )
}

fn joins_again(machine: &MachineInfo) -> &'static str {
    match machine.is_foreign {
        true => "It can join again with an invitation.",
        false => "It can join again with your murmur password.",
    }
}

fn remove_machine(machine: &MachineInfo) -> Confirm {
    Confirm::act(
        format!("Remove {} from the room?", machine.name),
        format!(
            "This cannot be undone. {} It keeps what it already received, but gets nothing new.",
            joins_again(machine)
        ),
        "Remove machine",
        Action::RemoveMachine(machine.name.clone()),
        Request::RemoveMachine {
            machine: machine.name.clone(),
        },
    )
}
