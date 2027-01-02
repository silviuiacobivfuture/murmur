//! What stands between the messages of a conversation: the days, a line before the
//! first new one, and at the end what its agent does now.

use eframe::egui::{Align, Layout, Rect, Role, Sense, Ui, Vec2, WidgetInfo};
use murmur_core::Recipient;
use murmur_proto::{AgentStatus, Cause, EntryId, NoAnswer};

use crate::{
    app::App,
    icons,
    kit::{self, Button},
    logs::Tab,
    look, text,
    theme::{self, Palette, Tone},
    threads::Entry,
    ways::{self, Press},
};

/// The height of each line.
const LINE: f32 = 32.0;

/// What stands above a message.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Above {
    day: Option<String>,
    /// How many are new from here on.
    news: Option<usize>,
}

impl Above {
    pub fn height(&self) -> f32 {
        let count = usize::from(self.day.is_some()) + usize::from(self.news.is_some());
        count as f32 * LINE
    }
}

/// For all messages, since the first one of a day can be anywhere.
/// Nothing stands above one that is folded away.
pub fn above(
    entries: &[Entry],
    fresh: Option<(Option<EntryId>, usize)>,
    is_hidden: impl Fn(usize) -> bool,
) -> Vec<Above> {
    let now = text::now();
    let mut last = String::new();
    let mut all = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        if is_hidden(index) {
            all.push(Above::default());
            continue;
        }
        let at = entry.item.timestamp.millis;
        let day = text::day(at);
        let news = fresh.filter(|(first, _)| *first == Some(entry.id()));
        all.push(Above {
            day: (day != last).then(|| text::day_name(at, now)),
            news: news.map(|(_, count)| count),
        });
        last = day;
    }
    all
}

pub fn draw(ui: &mut Ui, above: &Above, place: Rect) {
    let read = |ui: &Ui, line: Rect, words: &str| {
        let id = ui.scope_id().with((words, line.top() as i32));
        let response = ui.interact(line, id, Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, words));
    };
    let mut line = Rect::from_min_size(place.min, Vec2::new(place.width(), LINE));
    let painter = ui.painter();
    let p = Palette::of(ui);
    let font = |size| theme::medium(size);
    if let Some(day) = &above.day {
        let words = painter.layout_no_wrap(day.clone(), theme::regular(theme::SMALL), p.faint);
        let at = line.center() - words.size() / 2.0;
        painter.galley(at, words, p.faint);
        read(ui, line, day);
        line = line.translate(Vec2::new(0.0, LINE));
    }
    if let Some(count) = above.news {
        let words = painter.layout_no_wrap(format!("{count} new"), font(theme::SMALL), p.accent);
        let at = line.center() - words.size() / 2.0;
        let (left, right) = (at.x - 12.0, at.x + words.size().x + 12.0);
        painter.galley(at, words, p.accent);
        read(ui, line, &format!("{count} new"));
        let stroke = eframe::egui::Stroke::new(1.0, p.accent.gamma_multiply(0.6));
        painter.hline(line.left()..=left, line.center().y, stroke);
        painter.hline(right..=line.right(), line.center().y, stroke);
    }
}

/// Why an agent does not answer, and who waits for it. Also when it answers again.
fn no_answer(ui: &mut Ui, one: &NoAnswer) -> Option<Tab> {
    let clean = |words: &str| text::plain_line(words, 400);
    if let Some(over) = one.over {
        let words = format!("Answers again, {}", text::when(over, text::now()));
        line(ui, icons::CHECK_CIRCLE, &words, Tone::Good);
        kit::faint(ui, format!("Before: {}", clean(&one.what)));
        return None;
    }
    let (glyph, tone) = match one.cause {
        Cause::Machine(_) => (icons::WIFI_SLASH, Tone::Warn),
        _ if one.what.starts_with("Stopped") || one.cause == Cause::Ended => {
            (icons::WARNING_CIRCLE, Tone::Bad)
        }
        _ => (icons::WARNING, Tone::Warn),
    };
    let mut words = clean(&one.what);
    if one.since > 0 {
        words += &format!(", {}", text::when(one.since, text::now()));
    }
    if one.times > 1 {
        words += &format!(", {} times", one.times);
    }
    line(ui, glyph, &words, tone);
    let more = [&one.means, &one.waiting(), &one.next].map(|words| clean(words));
    let more: Vec<_> = more.into_iter().filter(|one| !one.is_empty()).collect();
    kit::note(ui, more.join(" "));
    let tab = match one.cause {
        Cause::Machine(_) => Tab::Machines,
        _ => Tab::Events,
    };
    let pressed = ui.add(Button::new("See the log").small()).clicked();
    pressed.then_some(tab)
}

/// Who works now, and with what. An agent that does not answer says why, and what to do.
pub fn now(app: &App, ui: &mut Ui, with: &Recipient) -> Option<Press> {
    match with {
        Recipient::Group(name) => {
            let is_busy = |who: &&murmur_core::Address| {
                let found = app.model.agent(who);
                found.is_some_and(|(machine, agent)| {
                    machine.online && agent.status == AgentStatus::Working
                })
            };
            let members = app.model.members_of(name);
            let busy: Vec<_> = members.iter().filter(is_busy).collect();
            let words = match busy.as_slice() {
                [] => return None,
                [one] => format!("{} works now", app.model.words(one)),
                some if some.len() <= 3 => {
                    let names: Vec<_> = some.iter().map(|one| app.model.words(one)).collect();
                    format!("{} work now", names.join(", "))
                }
                many => format!("{} agents work now", many.len()),
            };
            line(ui, icons::LIGHTNING, &words, Tone::Good);
        }
        Recipient::Agent(who) => {
            let (machine, agent) = app.model.agent(who)?;
            let status = app.model.status.as_ref();
            let silent = status.and_then(|all| all.no_answers.iter().find(|one| one.agent == *who));
            let is_working = machine.online && agent.status == AgentStatus::Working;
            let is_only_busy = |one: &&NoAnswer| one.over.is_some() || one.cause == Cause::Works;
            if let Some(one) = silent.filter(|one| !(is_working && is_only_busy(one))) {
                let log = no_answer(ui, one).map(Press::Log);
                return ways::go_on(app, ui, who).or(log);
            }
            if !machine.online {
                return None;
            }
            if is_working {
                let words = match text::plain_line(&agent.activity, 120) {
                    doing if doing.is_empty() => "Works: no details yet".into(),
                    doing => format!("Works: {doing}"),
                };
                line(ui, icons::LIGHTNING, &words, Tone::Good);
                if agent.since > 0 {
                    let span = text::span(agent.since, text::now());
                    kit::faint(ui, format!("For {span}"));
                }
                if let Some(one) = silent.filter(|one| one.over.is_none()) {
                    kit::faint(ui, one.waiting());
                }
            } else if let Some(stopped) = look::stopped(machine, agent) {
                let when = text::when(stopped.at, text::now());
                let words = format!("{}, {when}", stopped.look.word);
                line(ui, stopped.look.icon, &words, stopped.look.tone);
                kit::note(ui, stopped.about);
                return ways::go_on(app, ui, who);
            }
        }
    }
    None
}

fn line(ui: &mut Ui, glyph: &str, words: &str, tone: Tone) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        kit::icon(ui, glyph, theme::ICON, tone);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            let words = eframe::egui::RichText::new(words).font(theme::medium(theme::SMALL));
            let words = words.color(Palette::of(ui).tone(tone));
            ui.add(eframe::egui::Label::new(words).wrap());
        });
    });
}
