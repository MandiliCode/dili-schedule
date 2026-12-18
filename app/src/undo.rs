//! The undo history. Each step keeps the state from before a change.
//!
//! A change to a class that leaves it clashing is tagged with that course's code. Undo jumps
//! back past a whole run of such steps for the same course, to the last state where it didn't
//! clash. "Keep both" accepts the clash: it removes the tags of that run, so Undo goes back one
//! step at a time again.

/// How many changes can be undone.
pub const LIMIT: usize = 50;

struct Step<T> {
    before: T,
    /// The course this change left clashing (and not accepted with "Keep both").
    clash: Option<String>,
}

pub struct UndoStack<T> {
    steps: Vec<Step<T>>,
}

impl<T> Default for UndoStack<T> {
    fn default() -> Self {
        UndoStack { steps: Vec::new() }
    }
}

impl<T> UndoStack<T> {
    pub fn push(&mut self, before: T) {
        self.steps.push(Step { before, clash: None });
        if self.steps.len() > LIMIT {
            self.steps.remove(0);
        }
    }

    /// Marks the latest change as one that left `code` clashing.
    pub fn tag_clash(&mut self, code: &str) {
        if let Some(step) = self.steps.last_mut() {
            step.clash = Some(code.to_owned());
        }
    }

    /// "Keep both": the clash is on purpose, so the run of clashing steps on top ends here.
    pub fn keep_clash(&mut self) {
        let Some(code) = self.steps.last().and_then(|s| s.clash.clone()) else { return };
        for step in self.steps.iter_mut().rev() {
            if step.clash.as_deref() != Some(code.as_str()) {
                break;
            }
            step.clash = None;
        }
    }

    /// Takes back the latest change, or the whole run of changes that kept the same course
    /// clashing, and returns the state to go back to.
    pub fn pop(&mut self) -> Option<T> {
        let top = self.steps.pop()?;
        let mut before = top.before;
        if let Some(code) = top.clash {
            while self.steps.last().is_some_and(|s| s.clash.as_deref() == Some(code.as_str())) {
                if let Some(step) = self.steps.pop() {
                    before = step.before;
                }
            }
        }
        Some(before)
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn clear(&mut self) {
        self.steps.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_steps_undo_one_at_a_time() {
        let mut u = UndoStack::default();
        u.push(1);
        u.push(2);
        assert_eq!(u.pop(), Some(2));
        assert_eq!(u.pop(), Some(1));
        assert_eq!(u.pop(), None);
    }

    #[test]
    fn a_run_of_clashing_changes_undoes_together() {
        let mut u = UndoStack::default();
        u.push(0); // state 0 → 1: fine
        u.push(1); // 1 → 2: CS 201 clashes
        u.tag_clash("CS 201");
        u.push(2); // 2 → 3: still clashing
        u.tag_clash("CS 201");
        u.push(3); // 3 → 4: still clashing
        u.tag_clash("CS 201");
        assert_eq!(u.pop(), Some(1), "back to the last state without the clash");
        assert_eq!(u.pop(), Some(0));
    }

    #[test]
    fn another_course_breaks_the_run() {
        let mut u = UndoStack::default();
        u.push(0);
        u.tag_clash("MATH 202");
        u.push(1);
        u.tag_clash("CS 201");
        u.push(2);
        u.tag_clash("CS 201");
        assert_eq!(u.pop(), Some(1));
        assert_eq!(u.pop(), Some(0));
    }

    #[test]
    fn keep_both_ends_the_run() {
        let mut u = UndoStack::default();
        u.push(0);
        u.push(1);
        u.tag_clash("CS 201");
        u.push(2);
        u.tag_clash("CS 201");
        u.keep_clash();
        assert_eq!(u.pop(), Some(2), "one step at a time after Keep both");
        assert_eq!(u.pop(), Some(1));
    }

    #[test]
    fn keep_both_then_more_clashing_changes() {
        let mut u = UndoStack::default();
        u.push(0);
        u.tag_clash("CS 201");
        u.keep_clash();
        u.push(1);
        u.tag_clash("CS 201");
        u.push(2);
        u.tag_clash("CS 201");
        // The accepted step isn't part of the new run.
        assert_eq!(u.pop(), Some(1));
        assert_eq!(u.pop(), Some(0));
    }

    #[test]
    fn limit_drops_the_oldest() {
        let mut u = UndoStack::default();
        for i in 0..LIMIT + 5 {
            u.push(i);
        }
        let mut count = 0;
        while u.pop().is_some() {
            count += 1;
        }
        assert_eq!(count, LIMIT);
    }
}
