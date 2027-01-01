//! The values of a machine now, each in a gauge that chooses what the graph shows, and
//! what the chosen one is made of.

use std::f32::consts::PI;

use eframe::egui::{
    Color32, CornerRadius, Galley, Rect, Response, Role, Sense, Shape, Stroke, Ui, WidgetInfo,
    epaint::PathShape, pos2, text::LayoutJob, vec2,
};
use murmur_proto::{Known, Live, MachineInfo};

use super::{detail, graph, title};
use crate::{
    app::App,
    icons, kit,
    machines::{
        Gauges,
        values::{Metric, Now},
        words::{degrees, full_share, percent, speed, swap_name, warning_words},
    },
    text,
    theme::{self, Palette, Tone},
};

const LINE: f32 = 7.0;

pub(super) fn show(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let is_silent = super::silent(app, ui, machine);
    let known = app.gauges(machine.id);
    if !is_silent && known.is_none_or(Gauges::is_new) {
        let height = height(ui);
        kit::held(ui, height, |ui| kit::loading(ui, "Asking the machine"));
        return;
    }
    if is_silent {
        values(app, ui, machine, true);
        return;
    }
    let height = height(ui);
    kit::held(ui, height, |ui| values(app, ui, machine, false));
}

/// How high the part is with the values of the processor and one warning.
fn height(ui: &Ui) -> f32 {
    let (rows, high) = rows(ui, Metric::USUAL);
    let warning = 21.0;
    let threads = 18.0 + 48.0 + 28.0;
    // What is between them, and the two spaces around the graph.
    let between = 5.0 * ui.spacing().item_spacing.y + 16.0;
    warning + high * rows + graph::height(ui) + threads + between
}

/// How many rows of gauges there are, and how high one is with the gap below it.
fn rows(ui: &Ui, count: usize) -> (f32, f32) {
    let (gap, _, height) = sizes(ui);
    (count.div_ceil(columns(ui)) as f32, height + gap)
}

/// The gap between gauges, how wide one is at least, and how high.
fn sizes(ui: &Ui) -> (f32, f32, f32) {
    match theme::is_small(ui) {
        true => (4.0, 150.0, 80.0),
        false => (8.0, 198.0, 84.0),
    }
}

fn columns(ui: &Ui) -> usize {
    let (gap, least, _) = sizes(ui);
    let width = ui.available_width() + 2.0 * kit::PADDING;
    ((width + gap) / (least + gap)).floor().clamp(1.0, 4.0) as usize
}

fn values(app: &mut App, ui: &mut Ui, machine: &MachineInfo, is_silent: bool) {
    let Some(known) = app.gauges(machine.id) else {
        return;
    };
    let Some(live) = &known.live else {
        return;
    };
    if is_silent {
        let words = format!("These values are from {}.", graph::exact(live.at));
        kit::note(ui, words);
    }
    for warning in known.warnings.iter().filter(|_| !is_silent) {
        ui.horizontal_top(|ui| {
            kit::icon(ui, icons::WARNING, 18.0, Tone::Warn);
            let color = Palette::of(ui).warn;
            let words = eframe::egui::RichText::new(warning_words(warning));
            let words = words.font(theme::medium(theme::BODY)).color(color);
            ui.add(eframe::egui::Label::new(words).wrap());
        });
    }
    let all = Metric::of(live, known.specs.as_ref());
    let mut chosen = app.machines.metric;
    if !all.contains(&chosen) {
        chosen = Metric::Cpu;
    }
    let mut look = graph::Look {
        metric: chosen,
        span: app.machines.span,
        chosen: app.machines.chosen,
    };
    gauges(ui, &all, (live, known), is_silent, &mut look);
    ui.add_space(8.0);
    graph::show(ui, (live, known), is_silent, &mut look);
    ui.add_space(8.0);
    details(ui, look.metric, live);
    let machines = &mut app.machines;
    (machines.metric, machines.span, machines.chosen) = (look.metric, look.span, look.chosen);
}

fn gauges(
    ui: &mut Ui,
    all: &[Metric],
    (live, known): (&Live, &Gauges),
    is_old: bool,
    look: &mut graph::Look,
) {
    let (gap, _, height) = sizes(ui);
    // They begin where the text does, with their tone beyond it.
    let width = ui.available_width() + 2.0 * kit::PADDING;
    let columns = columns(ui);
    let each = (width - gap * (columns as f32 - 1.0)) / columns as f32;
    let rows = all.len().div_ceil(columns) as f32;
    let size = vec2(ui.available_width(), rows * (height + gap) - gap);
    let (_, place) = ui.allocate_space(size);
    let clip = ui.clip_rect();
    ui.set_clip_rect(clip.expand2(vec2(kit::PADDING, 0.0)));
    let corner = place.min - vec2(kit::PADDING, 0.0);
    for (index, metric) in all.iter().enumerate() {
        let (row, column) = (index / columns, index % columns);
        let at = corner + vec2(column as f32 * (each + gap), row as f32 * (height + gap));
        let rect = Rect::from_min_size(at, vec2(each, height));
        let now = metric.now(live, known);
        let name = metric.name(Some(live));
        let pressed = gauge(ui, rect, name, &now, (look.metric == *metric, is_old));
        if pressed.clicked() {
            (look.metric, look.chosen) = (*metric, None);
        }
    }
    ui.set_clip_rect(clip);
}

fn gauge(
    ui: &mut Ui,
    rect: Rect,
    name: &str,
    now: &Now,
    (is_chosen, is_old): (bool, bool),
) -> Response {
    let state = match now.tone {
        Some(Tone::Bad) => "critical",
        Some(_) => "needs a look",
        None => "",
    };
    let said = [name, &now.text, state, &now.about];
    let said: Vec<_> = said.into_iter().filter(|word| !word.is_empty()).collect();
    let id = ui.scope_id().with(("gauge", name));
    let response = ui.interact(rect, id, Sense::click());
    let said = said.join(", ");
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_chosen, &said));
    let p = Palette::of(ui);
    let fill = match (is_chosen, response.hovered()) {
        (true, _) => p.selected,
        (false, true) => p.raised.gamma_multiply(0.6),
        _ => Color32::TRANSPARENT,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
    let side = if theme::is_small(ui) { 60.0 } else { 68.0 };
    let middle = pos2(rect.left() + kit::PADDING + side / 2.0, rect.center().y);
    let color = match (is_old || now.is_missing, now.tone) {
        (true, _) => p.faint,
        (_, Some(tone)) => p.tone(tone),
        _ => p.accent,
    };
    if let Some(share) = now.share {
        let radius = (side - LINE) / 2.0;
        arc(ui, middle, radius, 1.0, color.gamma_multiply(0.22));
        if share > 0 {
            arc(ui, middle, radius, f32::from(share) / 1000.0, color);
        }
    }
    let number = if now.is_missing { "none" } else { &now.text };
    let faded = is_old || now.is_missing;
    let ink = if faded { p.soft } else { p.text };
    let mut job = words(number, theme::bold(theme::SMALL), ink, side + 2.0, 2);
    job.halign = eframe::egui::Align::Center;
    let number = painter.layout_job(job);
    let top = middle.y - number.size().y / 2.0;
    painter.galley(pos2(middle.x, top), number, ink);

    let left = rect.left() + kit::PADDING + side + if side < 64.0 { 8.0 } else { 12.0 };
    let width = rect.right() - 6.0 - left;
    let lay = |text: &str, font, color, rows| -> std::sync::Arc<Galley> {
        painter.layout_job(words(text, font, color, width, rows))
    };
    let mut lines = vec![lay(name, theme::medium(theme::BODY), p.text, 1)];
    if let Some(tone) = now.tone {
        let color = p.tone(tone);
        lines.push(lay(state, theme::medium(theme::SMALL), color, 1));
    }
    if !now.about.is_empty() {
        let rows = if now.is_missing { 3 } else { 2 };
        lines.push(lay(&now.about, theme::regular(theme::SMALL), p.soft, rows));
    }
    let height: f32 = lines.iter().map(|line| line.size().y).sum();
    let mut top = rect.center().y - height / 2.0;
    for line in lines {
        let below = line.size().y;
        painter.galley(pos2(left, top), line, p.text);
        top += below;
    }
    kit::focus_ring(ui, &response, theme::RADIUS);
    response
}

fn words(
    text: &str,
    font: eframe::egui::FontId,
    color: Color32,
    width: f32,
    rows: usize,
) -> LayoutJob {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, width);
    job.wrap.max_rows = rows;
    job
}

/// Three quarters of a circle, open below.
fn arc(ui: &Ui, middle: eframe::egui::Pos2, radius: f32, share: f32, color: Color32) {
    const FROM: f32 = 0.75 * PI;
    let steps = (48.0 * share).ceil().max(2.0) as usize;
    let points: Vec<_> = (0..=steps)
        .map(|step| {
            let angle = FROM + 1.5 * PI * share * step as f32 / steps as f32;
            middle + radius * vec2(angle.cos(), angle.sin())
        })
        .collect();
    // Round ends. On what is half clear they would be seen twice.
    if color.is_opaque() {
        for end in [points.first(), points.last()].into_iter().flatten() {
            ui.painter().circle_filled(*end, LINE / 2.0, color);
        }
    }
    let line = PathShape::line(points, Stroke::new(LINE, color));
    ui.painter().add(Shape::Path(line));
}

/// Cores, sensors, disks, nets or places of the swap.
fn details(ui: &mut Ui, metric: Metric, live: &Live) {
    match metric {
        Metric::Cpu => {
            if live.cpu.cores.len() > 1 {
                title(ui, "Each thread");
                cores(ui, &live.cpu.cores);
            }
            if let Known::Is(load) = &live.cpu.load {
                let load = load.map(|one| format!("{:.2}", f64::from(one) / 100.0));
                let about = "over 1, 5 and 15 minutes";
                detail(ui, "Average load", about, &load.join(", "));
            }
        }
        Metric::Memory => {
            title(ui, "In detail");
            let memory = &live.memory;
            let free = text::size(memory.available);
            detail(ui, "Available", "to programs", &free);
            if let Known::Is(cached) = memory.cached {
                let cached = text::size(cached);
                detail(ui, "Cache", "files kept to be quick", &cached);
            }
            if let Known::Is(stalled) = memory.stalled {
                detail(ui, "Waited for memory", "of the time", &percent(stalled));
            }
        }
        Metric::Swap if !live.swap.places.is_empty() => {
            title(ui, "Places");
            for (index, place) in live.swap.places.iter().enumerate() {
                let name = format!("{} {}", swap_name(place.kind), index + 1);
                let used = text::size(place.used);
                let value = format!("{used} of {}", text::size(place.total));
                detail(ui, &name, "", &value);
            }
        }
        Metric::Heat => {
            let Known::Is(all) = &live.heat else {
                return;
            };
            title(ui, "Sensors");
            let mut all: Vec<_> = all.iter().collect();
            all.sort_by_key(|one| std::cmp::Reverse(one.now));
            for one in all.into_iter().take(12) {
                let high = one.high.map(|high| format!("hot from {}", degrees(high)));
                let high = high.unwrap_or_default();
                detail(ui, &one.name, &high, &degrees(one.now));
            }
        }
        Metric::Full => {
            title(ui, "Disks");
            for disk in &live.disks {
                let free = text::size(disk.available);
                let about = format!("{free} free of {}", text::size(disk.total));
                detail(ui, &disk.place, &about, &percent(full_share(disk)));
            }
        }
        Metric::Net => {
            title(ui, "Networks");
            for net in &live.nets {
                let both = net.speed.read + net.speed.written;
                if net.is_real || both > 0 {
                    let about = if net.is_real { "" } else { "virtual" };
                    detail(ui, &net.name, about, &speed(both));
                }
            }
        }
        Metric::Swap | Metric::Battery | Metric::Speed => {}
    }
}

fn cores(ui: &mut Ui, cores: &[u16]) {
    const HIGH: f32 = 48.0;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
    let most = cores.iter().copied().max().unwrap_or(0);
    let name = format!(
        "The busiest of {} threads is at {}",
        cores.len(),
        percent(most)
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &name));
    let p = Palette::of(ui);
    let count = cores.len() as f32;
    let gap = if count > 100.0 { 1.0 } else { 2.0 };
    let width = ((rect.width() - gap * (count - 1.0)) / count).clamp(1.0, 20.0);
    for (index, core) in cores.iter().enumerate() {
        let left = rect.left() + index as f32 * (width + gap);
        let all = Rect::from_min_size(pos2(left, rect.top()), vec2(width, HIGH));
        let round = CornerRadius::same(2);
        ui.painter().rect_filled(all, round, p.raised);
        let part = HIGH * (f32::from(*core) / 1000.0).clamp(0.02, 1.0);
        let used = all.with_min_y(all.bottom() - part);
        ui.painter().rect_filled(used, round, p.accent);
    }
}
