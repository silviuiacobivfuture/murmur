//! Many parts below each other, of which only those that can be seen are laid out. The
//! height of the others is a guess until then.

use std::ops::Range;

pub struct Tall {
    heights: Vec<f32>,
    /// Where each begins, and the end of the last.
    tops: Vec<f32>,
}

impl Tall {
    pub fn new(heights: Vec<f32>) -> Self {
        let mut tall = Self {
            tops: Vec::with_capacity(heights.len() + 1),
            heights,
        };
        tall.add_up();
        tall
    }

    fn add_up(&mut self) {
        self.tops.clear();
        let mut top = 0.0;
        self.tops.push(top);
        for height in &self.heights {
            top += height;
            self.tops.push(top);
        }
    }

    pub fn height(&self) -> f32 {
        self.tops.last().copied().unwrap_or_default()
    }

    pub fn top(&self, part: usize) -> f32 {
        self.tops.get(part).copied().unwrap_or_default()
    }

    /// The parts between two places.
    pub fn between(&self, from: f32, until: f32) -> Range<usize> {
        let first = self.tops.partition_point(|top| *top <= from);
        let last = self.tops.partition_point(|top| *top < until);
        let count = self.heights.len();
        first.saturating_sub(1).min(count)..last.min(count)
    }

    /// Takes how high they really are. Returns whether anything moved.
    pub fn learn(&mut self, seen: &[(usize, f32)]) -> bool {
        let mut is_new = false;
        for (part, height) in seen {
            if let Some(known) = self.heights.get_mut(*part)
                && (*known - height).abs() > 0.5
            {
                *known = *height;
                is_new = true;
            }
        }
        if is_new {
            self.add_up();
        }
        is_new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_seen_is_named() {
        let mut tall = Tall::new(vec![10.0; 100]);
        assert_eq!(tall.between(0.0, 25.0), 0..3);
        assert_eq!(tall.between(30.0, 50.0), 3..5);
        assert_eq!(tall.between(5_000.0, 6_000.0), 100..100);
        assert!(tall.learn(&[(0, 30.0)]) && !tall.learn(&[(0, 30.0)]));
        assert_eq!((tall.top(1), tall.height()), (30.0, 1020.0));
        assert_eq!(Tall::new(Vec::new()).between(0.0, 10.0), 0..0);
    }
}
