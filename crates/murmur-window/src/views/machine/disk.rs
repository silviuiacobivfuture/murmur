//! What fills a disk of a machine: the scan, a picture of the largest parts, and the
//! list of them, level by level. It shows and never deletes.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::MachineId;
use murmur_proto::{MachineInfo, Progress};

use super::{parts, title};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Checked},
    machines::words::full_share,
    overlays::{failure_lines, folders::is_path},
    text,
    theme::{self, Tone},
};

const SCAN: &str = "A scan shows what fills the disk. It reads names and sizes only, and can take \
                    some minutes.";

/// What the Human wants to see or do next.
pub(super) enum Wish {
    Open(Vec<String>),
    Scan(Option<String>),
    Stop,
    Retry,
    All,
}

pub(super) fn show(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let blocked = app.model.blocked();
    let Some(known) = app.gauges(machine.id) else {
        kit::note(ui, "Asking the machine");
        return;
    };
    let disk = &known.disk;
    let running = disk.scan.as_ref().and_then(|scan| scan.running.as_ref());
    let found = disk.scan.as_ref().and_then(|scan| scan.found.as_ref());
    let busy = blocked.or(disk.is_busy.then_some("Wait a moment"));
    let mut wish = None;
    let live = known.live.as_ref().map(|live| &live.disks);
    let disks = live.or(known.specs.as_ref().map(|specs| &specs.disks));
    for one in disks.into_iter().flatten() {
        let may_scan = running.is_none() && found.is_none_or(|found| found.place != one.place);
        if bar(ui, one, may_scan.then_some(busy)) {
            wish = Some(Wish::Scan(Some(one.place.clone())));
        }
    }
    if disks.is_none_or(Vec::is_empty) {
        // As high as one disk, with its button, its bar and the space below.
        ui.spacing_mut().item_spacing.y = 4.0;
        kit::held(ui, theme::control(ui) + 13.0, |ui| {
            kit::note(ui, "Its disks are not known yet.");
        });
    }
    if let Some(running) = running {
        wish = scanning(ui, running, blocked).or(wish);
    }
    if let Some(failure) = &disk.failure {
        failure_lines(ui, failure);
        if ui.add(Button::new("Try again").blocked(blocked)).clicked() {
            wish = Some(Wish::Retry);
        }
    }
    if let Some(found) = found {
        ui.add_space(8.0);
        let shows_all = app.machines.shows_all;
        wish = parts::show(ui, found, (&disk.under, shows_all), blocked).or(wish);
        let again = Button::new("Scan again").icon(icons::ARROWS_CLOCKWISE);
        if running.is_none() && ui.add(again.blocked(busy)).clicked() {
            wish = Some(Wish::Scan(Some(found.place.clone())));
        }
    } else if running.is_none() && disk.failure.is_none() {
        kit::note(ui, SCAN);
        let scan = Button::new("Scan the disk with your files");
        let scan = scan.icon(icons::MAGNIFYING_GLASS);
        if ui.add(scan.blocked(busy)).clicked() {
            wish = Some(Wish::Scan(None));
        }
    }
    let place = found.map(|found| found.place.clone());
    if running.is_none() {
        let typed = &mut app.machines.of(machine.id).disk.typed;
        wish = one_folder(ui, typed, busy).or(wish);
    }
    if let Some(wish) = wish {
        act(app, machine.id, place, wish);
    }
}

fn act(app: &mut App, id: MachineId, place: Option<String>, wish: Wish) {
    match wish {
        Wish::Open(under) => app.show_disk(id, place, under),
        Wish::Scan(place) => app.scan_disk(id, place),
        Wish::Stop => app.stop_scan(id),
        Wish::Retry => app.retry_disk(id),
        Wish::All => app.machines.shows_all = true,
    }
}

/// A scan of only one folder, which is quicker than that of a disk.
fn one_folder(ui: &mut Ui, typed: &mut String, blocked: Option<&str>) -> Option<Wish> {
    ui.add_space(8.0);
    Checked::new("scan folder", "Scan only one folder")
        .hint("/home/ann/projects")
        .show(ui, typed);
    let path = typed.trim().to_owned();
    let wrong = match path.is_empty() {
        true => Some("Type a folder first"),
        false => {
            (!is_path(&path)).then_some("Begin with / or a drive, so that the folder is clear")
        }
    };
    let scan = Button::new("Scan this folder").icon(icons::MAGNIFYING_GLASS);
    let is_on = ui.add(scan.blocked(blocked.or(wrong))).clicked();
    is_on.then_some(Wish::Scan(Some(path)))
}

/// How full a disk is. `scan` holds why it cannot be scanned now, if there is a button.
fn bar(ui: &mut Ui, disk: &murmur_proto::Disk, scan: Option<Option<&str>>) -> bool {
    let mut is_pressed = false;
    let place = text::one_line(&disk.place, 80);
    let height = if scan.is_some() {
        theme::control(ui)
    } else {
        24.0
    };
    ui.spacing_mut().item_spacing.y = 4.0;
    kit::line(ui, height, |ui| {
        kit::right(ui, |ui| {
            if let Some(blocked) = scan {
                let name = format!("Scan {place}");
                let scan = Button::new("Scan").named(&name).blocked(blocked);
                is_pressed = ui.add(scan).clicked();
            }
            let (free, all) = (text::size(disk.available), text::size(disk.total));
            let small = theme::regular(theme::SMALL);
            let words = format!("{free} free of {all}");
            kit::text(ui, words, small, Some(Tone::Plain));
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                title(ui, &place);
            });
        });
    });
    let share = f32::from(full_share(disk)) / 1000.0;
    kit::progress(ui, share, Tone::Accent);
    ui.add_space(4.0);
    is_pressed
}

fn scanning(ui: &mut Ui, running: &Progress, blocked: Option<&str>) -> Option<Wish> {
    ui.add_space(4.0);
    let mut wish = None;
    kit::line(ui, 44.0, |ui| {
        kit::right(ui, |ui| {
            let stop = Button::new("Stop").icon(icons::X).blocked(blocked);
            if ui.add(stop).clicked() {
                wish = Some(Wish::Stop);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    title(
                        ui,
                        &format!("Scanning {}", text::one_line(&running.place, 60)),
                    );
                    let of = running.of.map(|of| format!(" of {}", text::size(of)));
                    let words = format!(
                        "{} files, {}{} so far",
                        thousands(running.files),
                        text::size(running.size),
                        of.unwrap_or_default()
                    );
                    let small = theme::regular(theme::SMALL);
                    kit::text(ui, words, small, Some(Tone::Plain));
                });
            });
        });
    });
    if let Some(of) = running.of.filter(|of| *of > 0) {
        let share = running.size as f64 / of as f64;
        kit::progress(ui, share as f32, Tone::Accent);
    }
    let words = "It reads names and sizes, and never what is in a file. It steps back when the \
                 machine is busy.";
    kit::note(ui, words);
    wish
}

/// Such as "187,880".
fn thousands(count: u64) -> String {
    let digits = count.to_string();
    let mut all = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            all.push(',');
        }
        all.push(digit);
    }
    all
}

pub(super) fn files(count: u64) -> String {
    let word = if count == 1 { "file" } else { "files" };
    format!("{} {word}", thousands(count))
}
