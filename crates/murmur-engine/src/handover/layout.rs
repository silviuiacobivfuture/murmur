//! Fits a handover into its limit.
//!
//! Every section gets some room before any gets much, in turns that begin with
//! the most important one. Then all texts grow together until the room is used,
//! so one long text cannot push out the others. What is left out is counted.

use murmur_core::quote::block;

/// Texts are not cut shorter than this. Less of one helps nobody.
const MIN_TEXT: usize = 160;
/// This part of the room, in percent, is for the first pieces. The rest makes
/// their texts longer, or lets in more if all of them fit.
const FIRST: usize = 60;
/// Kept free in each section to say how many pieces are missing.
const MORE: usize = 48;

pub(super) struct Section {
    pub title: String,
    /// Pieces that it may add in each turn.
    pub share: usize,
    /// As they are shown.
    pub pieces: Vec<Piece>,
    /// How many there are beyond `pieces`.
    pub others: usize,
}

#[derive(Default)]
pub(super) struct Piece {
    /// Lower ones are let in first. One that belongs to another has a higher one.
    pub rank: usize,
    /// Written by murmur, in whole lines. Never cut.
    pub head: String,
    pub text: Option<Quote>,
}

pub(super) struct Quote {
    /// With the mark at the start of every line.
    shown: String,
    /// How much longer than others it may become.
    weight: usize,
    /// Follows the text if that is cut.
    note: String,
}

impl Quote {
    /// `rest` says how to get what is missing. Empty if there is no way.
    pub(super) fn new(text: &str, weight: usize, rest: &str) -> Self {
        Self {
            shown: block(text, usize::MAX).text + "\n",
            weight,
            note: format!("(Cut here.{rest})\n"),
        }
    }

    fn space(&self, cap: usize) -> usize {
        let longest = cap.saturating_mul(self.weight).max(MIN_TEXT);
        longest.saturating_add(self.note.len())
    }

    /// Bytes it needs if texts can have `cap`. Grows with `cap`.
    fn cost(&self, cap: usize) -> usize {
        self.shown.len().min(self.space(cap))
    }

    fn show(&self, cap: usize) -> String {
        let space = self.space(cap);
        if self.shown.len() <= space {
            return self.shown.clone();
        }
        let end = space - self.note.len() - 1;
        let kept = &self.shown[..self.shown.floor_char_boundary(end)];
        // Not a mark without anything after it.
        let kept = kept.trim_end_matches(['\n', '|', ' ']);
        format!("{kept}\n{}", self.note)
    }
}

impl Piece {
    fn cost(&self, cap: usize) -> usize {
        self.head.len() + self.text.as_ref().map_or(0, |text| text.cost(cap))
    }
}

/// A section, and which of its pieces are let in.
struct Filling<'a> {
    section: &'a Section,
    /// Places in `pieces`, by rank.
    queue: Vec<usize>,
    /// How many of `queue` are in.
    count: usize,
}

impl Filling<'_> {
    fn next(&self) -> Option<&Piece> {
        self.section.pieces.get(*self.queue.get(self.count)?)
    }

    fn admitted(&self) -> impl Iterator<Item = &Piece> {
        let queue = self.queue.iter().take(self.count);
        queue.filter_map(|index| self.section.pieces.get(*index))
    }
}

/// At most `limit` bytes. Sections come as they are given, the most important
/// one first.
pub(super) fn lay_out(intro: &str, sections: &[Section], limit: usize) -> String {
    let mut out = intro[..intro.floor_char_boundary(limit)].to_owned();
    let mut space = limit - out.len();
    let mut fillings = Vec::new();
    for section in sections.iter().filter(|section| !section.pieces.is_empty()) {
        let Some(left) = space.checked_sub(section.title.len() + MORE) else {
            break;
        };
        space = left;
        let mut queue: Vec<_> = (0..section.pieces.len()).collect();
        queue.sort_by_key(|index| section.pieces.get(*index).map(|piece| piece.rank));
        fillings.push(Filling {
            section,
            queue,
            count: 0,
        });
    }
    let first = space / 100 * FIRST;
    fill(&mut fillings, |used, piece| {
        used.shortest + piece.cost(0) <= first
    });
    fill(&mut fillings, |used, piece| {
        used.longest + piece.cost(0) <= space
    });
    let cap = cap(&fillings, space);
    for filling in &fillings {
        out += &filling.section.title;
        let mut shown = filling.queue.iter().take(filling.count).collect::<Vec<_>>();
        shown.sort_unstable();
        for piece in shown
            .iter()
            .filter_map(|index| filling.section.pieces.get(**index))
        {
            out += &piece.head;
            out += &piece
                .text
                .as_ref()
                .map_or(String::new(), |text| text.show(cap));
        }
        let missing = filling.section.pieces.len() - filling.count + filling.section.others;
        if missing > 0 {
            out += &format!("({missing} more did not fit.)\n");
        }
    }
    out
}

/// Bytes of all pieces that were let in.
#[derive(Default)]
struct Used {
    shortest: usize,
    longest: usize,
}

/// Lets pieces in by turns, until in each section the next one does not fit.
fn fill(fillings: &mut [Filling<'_>], fits: impl Fn(&Used, &Piece) -> bool) {
    let mut used = Used::default();
    for piece in fillings.iter().flat_map(Filling::admitted) {
        used.shortest += piece.cost(0);
        used.longest += piece.cost(usize::MAX);
    }
    loop {
        let mut is_done = true;
        for filling in fillings.iter_mut() {
            for _ in 0..filling.section.share {
                let Some(piece) = filling.next().filter(|piece| fits(&used, piece)) else {
                    break;
                };
                used.shortest += piece.cost(0);
                used.longest += piece.cost(usize::MAX);
                filling.count += 1;
                is_done = false;
            }
        }
        if is_done {
            return;
        }
    }
}

/// The length up to which every text fits.
fn cap(fillings: &[Filling<'_>], space: usize) -> usize {
    let fits = |cap| {
        let pieces = fillings.iter().flat_map(Filling::admitted);
        pieces.map(|piece| piece.cost(cap)).sum::<usize>() <= space
    };
    let (mut low, mut high) = (0, space + 1);
    while high - low > 1 {
        let middle = low.midpoint(high);
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(rank: usize, text: usize) -> Piece {
        Piece {
            rank,
            head: format!("piece {rank}\n"),
            text: Some(Quote::new(&"é ".repeat(text / 3), 1, "")),
        }
    }

    fn section(title: &str, texts: &[usize]) -> Section {
        Section {
            title: format!("# {title}\n"),
            share: 1,
            pieces: texts
                .iter()
                .enumerate()
                .map(|(n, t)| piece(n, *t))
                .collect(),
            others: 0,
        }
    }

    #[test]
    fn it_never_exceeds_the_limit_and_uses_most_of_it() {
        let sections = [
            section("one", &[10, 9_000, 400]),
            section("two", &[50_000; 80]),
            section("three", &[300; 5]),
        ];
        for limit in 0..6_000 {
            let text = lay_out("Hello.\n", &sections, limit);
            assert!(text.len() <= limit, "{} of {limit}", text.len());
        }
        for limit in [2_000, 9_000, 16_384, 60_000] {
            let text = lay_out("Hello.\n", &sections, limit);
            assert!(text.len() <= limit && text.len() > limit * 9 / 10);
        }
    }

    #[test]
    fn no_section_and_no_text_pushes_out_the_others() {
        let sections = [
            section("one", &[90_000; 50]),
            section("two", &[90_000, 100]),
            section("three", &[30]),
        ];
        let text = lay_out("", &sections, 8_000);
        for title in ["# one", "# two", "# three"] {
            let part = text.split(title).nth(1).unwrap();
            assert!(part.starts_with("\npiece 0\n| é"), "{text}");
        }
        assert!(text.contains("more did not fit"));
        // Short ones are whole, and what they leave goes to the long ones.
        assert_eq!(
            text.matches("(Cut here.)").count(),
            text.matches("piece").count() - 2
        );
    }

    #[test]
    fn all_is_shown_if_it_fits() {
        let sections = [section("one", &[500; 9]), section("two", &[4_000])];
        let text = lay_out("", &sections, 16_384);
        assert!(!text.contains("Cut here") && !text.contains("did not fit"));
        assert_eq!(text.matches("piece").count(), 10);
        // Every line of a text is marked, wherever it was cut.
        let lines = Section {
            pieces: vec![Piece {
                text: Some(Quote::new(&"x\n\n".repeat(900), 3, " Ask.")),
                ..Piece::default()
            }],
            ..section("lines", &[])
        };
        for limit in 300..700 {
            let text = lay_out("", std::slice::from_ref(&lines), limit);
            let marked = |line: &str| line.starts_with("| ") || line == "(Cut here. Ask.)";
            assert!(text.lines().skip(1).all(marked), "{text}");
        }
    }
}
