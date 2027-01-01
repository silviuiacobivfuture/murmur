//! What a machine is. What a system cannot tell is said, and never left out.

use eframe::egui::{Align, Label, Layout, RichText, Ui, vec2};
use murmur_proto::{DiskKind, Known, MachineInfo};

use crate::{
    app::App,
    kit,
    machines::words::{missing_words, told},
    text,
    theme::{self, Palette},
};

/// Room for the names.
const NAMES: f32 = 150.0;

/// How many there are with one disk.
const FACTS: f32 = 8.0;

pub(super) fn show(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let known = app.gauges(machine.id);
    let Some(specs) = known.and_then(|known| known.specs.clone()) else {
        if !super::silent(app, ui, machine) {
            // The names, and one line for each value.
            let each = if theme::is_small(ui) { 54.0 } else { 32.0 };
            kit::held(ui, FACTS * each, |ui| {
                kit::note(ui, "Asking the machine");
            });
        }
        return;
    };
    let line = |known: &Known<String>, what| match told(known, what, Some(&specs)) {
        Ok(value) => text::one_line(&value, 120),
        Err(why) => why,
    };
    let version = specs.version.value();
    let version = version.map_or_else(String::new, |one| format!(" {}", text::one_line(one, 40)));
    let cores = specs.cores.value();
    let cores = cores.map(|cores| text::plural(u64::from(*cores), "core", "cores"));
    let threads = text::plural(u64::from(specs.threads), "thread", "threads");
    let cores: Vec<_> = cores.into_iter().chain([threads]).collect();
    let gpus = match told(&specs.gpus, "the graphics card", Some(&specs)) {
        Ok(all) if all.is_empty() => "None".into(),
        Ok(all) => {
            let all: Vec<_> = all.iter().map(|one| text::one_line(one, 80)).collect();
            all.join(", ")
        }
        Err(why) => why,
    };
    let system = format!("{}{version}", line(&specs.system, "the system"));
    let built = text::one_line(&specs.architecture, 40);
    let kernel = format!("{}, {built}", line(&specs.kernel, "the kernel"));
    let cpu = format!(
        "{}, {}",
        line(&specs.cpu, "the processor"),
        cores.join(", ")
    );
    fact(ui, "System", &system);
    fact(ui, "Kernel", &kernel);
    fact(ui, "Model", &line(&specs.model, "the model"));
    fact(ui, "Processor", &cpu);
    fact(ui, "Memory", &text::size(specs.memory));
    fact(ui, "Graphics card", &gpus);
    for disk in &specs.disks {
        let kind = match disk.kind {
            DiskKind::Ssd => Some("SSD".to_owned()),
            DiskKind::Hdd => Some("hard disk".to_owned()),
            DiskKind::Unknown => None,
        };
        let system = text::one_line(&disk.file_system, 30);
        let system = Some(system).filter(|name| !name.is_empty());
        let taken = disk.removable.then(|| "can be taken out".to_owned());
        let all = [Some(text::size(disk.total)), kind, system, taken];
        let all: Vec<_> = all.into_iter().flatten().collect();
        let name = format!("Disk {}", text::one_line(&disk.place, 60));
        fact(ui, &name, &all.join(", "));
    }
    let running = match told(&specs.started, "the start", Some(&specs)) {
        Ok(since) => format!("for {}", text::span(since, text::now())),
        Err(why) => why,
    };
    fact(ui, "Running", &running);
    if let Known::Missing(why) = &specs.version {
        kit::faint(ui, missing_words(*why, "the version", Some(&specs)));
    }
}

fn fact(ui: &mut Ui, name: &str, value: &str) {
    let p = Palette::of(ui);
    let words = |text: &str, color| {
        Label::new(
            RichText::new(text)
                .font(theme::regular(theme::BODY))
                .color(color),
        )
        .wrap()
    };
    if theme::is_small(ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add(words(name, p.soft));
        ui.add(words(value, p.text));
        ui.add_space(8.0);
        return;
    }
    ui.horizontal_top(|ui| {
        let down = Layout::top_down(Align::Min);
        ui.allocate_ui_with_layout(vec2(NAMES, 24.0), down, |ui| {
            ui.set_width(NAMES);
            ui.add(words(name, p.soft));
        });
        ui.add(words(value, p.text));
    });
}
