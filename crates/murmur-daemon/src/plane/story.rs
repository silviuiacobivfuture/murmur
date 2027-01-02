//! Who did what to a task, as one comment in Plane that murmur keeps up to date. Only the
//! machine that reads writes it, when it has nothing else to do, and seldom: each time
//! takes a request, and people who follow the task may be told.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use murmur_engine::Story;
use murmur_plane::{Board, External, Id, PlaneError, html_to_text, text_to_html};
use murmur_proto::TaskId;

use super::{change::softly, desk::Desk, orders::Orders};

/// What is older was told long ago, or happened before murmur did this.
pub(super) const RECENT: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug)]
struct Told {
    /// `None` if Plane refused it.
    comment: Option<Id>,
    text: String,
    at: Instant,
}

/// What this machine told.
#[derive(Debug, Default)]
pub(super) struct Stories {
    /// By the ID that the comment has in Plane.
    told: BTreeMap<String, Told>,
    last: Option<Instant>,
}

/// The same on all machines, so there is never a second comment.
fn external(story: &Story) -> External {
    let about = match &story.task {
        TaskId::Plane { project, item } => format!("{}\n{}", project.0, item.0),
        TaskId::New(_) => String::new(),
    };
    let text = format!("who did what\n{about}\n{}", story.began.unwrap_or(0));
    External {
        source: "murmur".into(),
        id: blake3::hash(text.as_bytes()).to_hex().to_string(),
    }
}

fn left(since: Option<Instant>, pause: Duration) -> Duration {
    since.map_or(Duration::ZERO, |at| pause.saturating_sub(at.elapsed()))
}

impl Stories {
    /// The next one to tell, and how long it has to wait. `each` is between two changes of
    /// one comment. Two comments are closer together: after a start there can be many.
    fn next<'a>(
        &self,
        all: impl Iterator<Item = &'a Story>,
        each: Duration,
    ) -> Option<(Duration, &'a Story)> {
        let waiting = all.filter_map(|story| {
            let told = self.told.get(&external(story).id);
            let is_same = told.is_some_and(|told| told.text == story.text);
            (!is_same).then(|| (left(told.map(|told| told.at), each), story))
        });
        let next = waiting.min_by_key(|(wait, story)| (*wait, story.at));
        next.map(|(wait, story)| (wait.max(left(self.last, each / 6)), story))
    }
}

impl Desk {
    /// Where a story belongs, if that can be written now.
    fn place_of(&self, story: &Story) -> Option<(Id, Id)> {
        let TaskId::Plane { project, item } = &story.task else {
            return None;
        };
        let (project, item) = (project.0.parse().ok()?, item.0.parse().ok()?);
        let shelf = self
            .shelves
            .get(&project)
            .filter(|shelf| shelf.is_ready())?;
        shelf.items.contains_key(&item).then_some((project, item))
    }

    fn next_story<'a>(&self, orders: &'a Orders) -> Option<(Duration, &'a Story)> {
        let all = orders.stories.iter();
        let all = all.filter(|one| self.place_of(one).is_some());
        self.stories.next(all, self.timing.story)
    }

    /// How long until there is something to tell.
    pub(super) fn story_due(&self, orders: &Orders) -> Option<Duration> {
        self.next_story(orders).map(|(wait, _)| wait)
    }

    /// Writes one comment, if one is due. Whether something was sent.
    pub(super) fn tell_next(&mut self, orders: &Orders) -> Result<bool, PlaneError> {
        let Some((Duration::ZERO, story)) = self.next_story(orders) else {
            return Ok(false);
        };
        let Some((project, item)) = self.place_of(story) else {
            return Ok(false);
        };
        self.stories.last = Some(Instant::now());
        let (external, html) = (external(story), text_to_html(&story.text));
        let known = self.stories.told.get(&external.id);
        let known = known.and_then(|told| told.comment);
        let change = |id| softly(self.board.change_comment(project, item, id, &html));
        let comment = match known {
            // `None` if somebody deleted it. They do not want it there.
            Some(id) => change(id)?.map(|one| one.id),
            None => match softly(self.board.comment(project, item, &html, &external))? {
                // From before a restart, or by the machine that read before.
                Some(made) if !made.is_new && made.value.text.text != html_to_text(&html) => {
                    change(made.value.id)?.map(|one| one.id)
                }
                made => made.map(|made| made.value.id),
            },
        };
        let told = Told {
            comment,
            text: story.text.clone(),
            at: Instant::now(),
        };
        self.stories.told.insert(external.id, told);
        Ok(true)
    }

    /// As if a long time had passed.
    #[cfg(test)]
    pub(super) fn let_stories_rest(&mut self) {
        let each = self.timing.story;
        self.stories.last = None;
        for told in self.stories.told.values_mut() {
            told.at = told.at.checked_sub(each).unwrap_or(told.at);
        }
    }
}
