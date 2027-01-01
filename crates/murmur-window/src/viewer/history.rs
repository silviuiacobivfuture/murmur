//! What was changed, step by step. Each step is a whole value.

pub const MOST_STEPS: usize = 300;

pub struct Steps<T> {
    first: T,
    now: T,
    before: Vec<T>,
    after: Vec<T>,
    most: usize,
}

impl<T: Clone + PartialEq> Steps<T> {
    pub fn new(first: T, most: usize) -> Self {
        Self {
            now: first.clone(),
            first,
            before: Vec::new(),
            after: Vec::new(),
            most,
        }
    }

    pub fn now(&self) -> &T {
        &self.now
    }

    /// With `joins` it belongs to the last step, as the letters of a word do.
    pub fn set(&mut self, value: T, joins: bool) {
        let old = std::mem::replace(&mut self.now, value);
        if !joins || self.before.is_empty() {
            self.before.push(old);
        }
        if self.before.len() > self.most {
            self.before.remove(0);
        }
        self.after.clear();
    }

    pub fn undo(&mut self) -> bool {
        let Some(value) = self.before.pop() else {
            return false;
        };
        self.after.push(std::mem::replace(&mut self.now, value));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(value) = self.after.pop() else {
            return false;
        };
        self.before.push(std::mem::replace(&mut self.now, value));
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.before.is_empty()
    }

    pub fn is_changed(&self) -> bool {
        self.now != self.first
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_back_and_forward() {
        let mut steps = Steps::new("a".to_owned(), MOST_STEPS);
        assert!(!steps.undo() && !steps.is_changed());
        steps.set("ab".into(), true);
        steps.set("abc".into(), true);
        steps.set("abcd".into(), false);
        assert!(steps.undo());
        assert_eq!(steps.now(), "abc");
        assert!(steps.undo());
        assert_eq!((steps.now().as_str(), steps.is_changed()), ("a", false));
        assert!(steps.redo() && steps.redo() && !steps.redo());
        assert_eq!(steps.now(), "abcd");
        steps.undo();
        steps.set("x".into(), false);
        assert!(!steps.redo(), "another change ends what was undone");
    }

    #[test]
    fn only_so_many_steps_are_kept() {
        let mut steps = Steps::new(0, 5);
        (1..=20).for_each(|value| steps.set(value, false));
        while steps.undo() {}
        assert_eq!(*steps.now(), 15);
        assert!(steps.is_changed());
    }
}
