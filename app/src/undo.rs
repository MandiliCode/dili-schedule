//! The undo history. Each step knows what one change touched, and how that was before.
//!
//! A step belongs to the semester it was made in: in another one, Undo leaves it alone, and it
//! can be undone again back there. Taking a step back only restores what that change touched,
//! so what was done in another semester since then stays.
//!
//! A change that makes a class clash is tagged with that course's code, and so are the ones
//! after it while it still clashes. Undo jumps back past a whole run of such steps, to the last
//! state where it didn't clash. "Keep both" accepts the clash: it removes the tags of that run,
//! so Undo goes back one step at a time again.

use dili_core::{Cancelled, Event, Semesters};

/// How many changes can be undone.
pub const LIMIT: usize = 50;

/// Names a semester for as long as the app runs (its place changes when others come and go).
type Id = u32;

struct Step {
    before: Semesters,
    /// The ids of `before`'s semesters.
    ids: Vec<Id>,
    /// The semester that was shown before the change, and after it: that's whose step it is.
    from: Id,
    owner: Id,
    /// The semesters whose contents it changed (with the ones it added or removed).
    semesters: Vec<Id>,
    /// It added or removed one.
    list: bool,
    plans: bool,
    todos: bool,
    /// So much changed (a file edited by hand) that it only goes back as a whole.
    whole: bool,
    /// The course this change left clashing (and not accepted with "Keep both").
    clash: Option<String>,
}

impl Step {
    /// Whether both changed the same thing, so the later one has to be undone first.
    fn overlaps(&self, other: &Step) -> bool {
        self.whole
            || other.whole
            || (self.list && other.list)
            || (self.plans && other.plans)
            || (self.todos && other.todos)
            || self.semesters.iter().any(|id| other.semesters.contains(id))
    }
}

struct RedoGroup {
    /// The state right before undo (what Redo restores for the touched parts).
    after: Semesters,
    /// `self.ids` right before undo.
    after_ids: Vec<Id>,
    /// The semester shown after undo (whose Redo this is).
    owner: Id,
    /// The semester shown before undo (active after Redo).
    to: Id,
    /// Union of everything touched by the undone step(s).
    semesters: Vec<Id>,
    list: bool,
    plans: bool,
    todos: bool,
    whole: bool,
    /// The original undo steps (oldest first), pushed back onto `steps` on Redo.
    steps: Vec<Step>,
}

impl RedoGroup {
    fn overlaps_scope(&self, semesters: &[Id], list: bool, plans: bool, todos: bool, whole: bool) -> bool {
        self.whole
            || whole
            || (self.list && list)
            || (self.plans && plans)
            || (self.todos && todos)
            || self.semesters.iter().any(|id| semesters.contains(id))
    }

    fn overlaps_step(&self, step: &Step) -> bool {
        self.overlaps_scope(&step.semesters, step.list, step.plans, step.todos, step.whole)
    }

    fn overlaps_group(&self, other: &RedoGroup) -> bool {
        self.overlaps_scope(&other.semesters, other.list, other.plans, other.todos, other.whole)
    }
}

#[derive(Default)]
pub struct UndoStack {
    steps: Vec<Step>,
    redo_steps: Vec<RedoGroup>,
    /// The ids of the semesters as they are now.
    ids: Vec<Id>,
    next_id: Id,
}

impl UndoStack {
    fn new_id(&mut self) -> Id {
        self.next_id += 1;
        self.next_id
    }

    /// Remembers a change that was just made.
    pub fn record(&mut self, before: Semesters, after: &Semesters) {
        if self.ids.len() != before.semesters.len() {
            // Only at the start.
            self.steps.clear();
            self.redo_steps.clear();
            self.ids = (0..before.semesters.len()).map(|_| self.new_id()).collect();
        }
        let ids = self.ids.clone();
        let (old, new) = (&before.semesters, &after.semesters);
        // The place of the one that `long` has and `short` doesn't.
        let extra = |long: &[dili_core::Semester], short: &[dili_core::Semester]| {
            (0..long.len()).rev().find(|&i| long[..i] == short[..i] && long[i + 1..] == short[i..])
        };
        let (mut semesters, mut list, mut whole) = (Vec::new(), false, false);
        if new.len() == old.len() {
            semesters.extend((0..old.len()).filter(|&i| old[i] != new[i]).map(|i| ids[i]));
        } else if new.len() == old.len() + 1
            && let Some(i) = extra(new, old)
        {
            let id = self.new_id();
            self.ids.insert(i, id);
            semesters.push(id);
            list = true;
        } else if new.len() + 1 == old.len()
            && let Some(i) = extra(old, new)
        {
            semesters.push(self.ids.remove(i));
            list = true;
        } else {
            self.ids = new.iter().map(|_| self.new_id()).collect();
            whole = true;
        }
        let step = Step {
            from: ids[before.active.min(ids.len() - 1)],
            owner: self.ids[after.active.min(self.ids.len() - 1)],
            plans: before.plans != after.plans,
            todos: before.todos != after.todos,
            before,
            ids,
            semesters,
            list,
            whole,
            clash: None,
        };
        // A new change invalidates any redo in the same semester or touching the same data.
        self.redo_steps.retain(|g| g.owner != step.owner && !g.overlaps_step(&step));
        self.steps.push(step);
        if self.steps.len() > LIMIT {
            self.steps.remove(0);
        }
    }

    /// The latest change left `code` clashing. `new_clash`: with something it didn't overlap
    /// before. Without that it only counts as part of a run that's still going.
    pub fn tag_clash(&mut self, code: &str, new_clash: bool) {
        let Some((step, earlier)) = self.steps.split_last_mut() else { return };
        let goes_on = earlier.last().is_some_and(|s| s.owner == step.owner && s.clash.as_deref() == Some(code));
        if new_clash || goes_on {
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

    /// The step Undo takes back now: the latest one of the semester that's shown, unless
    /// something was changed on top of it in another semester (the plans and the checklist are
    /// the same everywhere).
    fn next(&self, now: &Semesters) -> Option<usize> {
        let shown = self.ids.get(now.active)?;
        let i = self.steps.iter().rposition(|s| s.whole || s.owner == *shown)?;
        self.steps[i + 1..].iter().all(|later| !later.overlaps(&self.steps[i])).then_some(i)
    }

    /// Whether Undo would do anything.
    pub fn can_undo(&self, now: &Semesters) -> bool {
        self.next(now).is_some()
    }

    /// Takes back the latest change, or the whole run of changes that kept the same course
    /// clashing, and returns what `now` becomes.
    pub fn undo(&mut self, now: &Semesters) -> Option<Semesters> {
        let first = self.next(now)?;
        let after = now.clone();
        let after_ids = self.ids.clone();
        let to = *after_ids.get(now.active)?;
        let step = self.steps.remove(first);
        let clash = step.clash.clone();
        let (mut semesters, mut list, mut plans, mut todos, mut whole) =
            (step.semesters.clone(), step.list, step.plans, step.todos, step.whole);
        let mut undone_steps = vec![step];
        let mut state = self.take_back(undone_steps.last().unwrap(), now);
        while clash.is_some()
            && let Some(i) = self.next(&state)
            && self.steps[i].clash == clash
        {
            let step = self.steps.remove(i);
            for id in &step.semesters {
                if !semesters.contains(id) {
                    semesters.push(*id);
                }
            }
            list |= step.list;
            plans |= step.plans;
            todos |= step.todos;
            whole |= step.whole;
            state = self.take_back(&step, &state);
            undone_steps.push(step);
        }
        undone_steps.reverse();
        let owner = *self.ids.get(state.active).unwrap_or(&to);
        self.redo_steps.push(RedoGroup {
            after,
            after_ids,
            owner,
            to,
            semesters,
            list,
            plans,
            todos,
            whole,
            steps: undone_steps,
        });
        if self.redo_steps.len() > LIMIT {
            self.redo_steps.remove(0);
        }
        Some(state)
    }

    /// The redo group that Redo would re-apply in the shown semester.
    fn next_redo(&self, now: &Semesters) -> Option<usize> {
        let shown = self.ids.get(now.active)?;
        let i = self.redo_steps.iter().rposition(|g| g.whole || g.owner == *shown)?;
        self.redo_steps[i + 1..].iter().all(|later| !later.overlaps_group(&self.redo_steps[i])).then_some(i)
    }

    /// Whether Redo would do anything in the shown semester.
    #[allow(dead_code)]
    pub fn can_redo(&self, now: &Semesters) -> bool {
        self.next_redo(now).is_some()
    }

    /// Re-applies the latest undone change (or reverted clash run) in this semester.
    pub fn redo(&mut self, now: &Semesters) -> Option<Semesters> {
        let group = self.redo_steps.remove(self.next_redo(now)?);
        let state = if group.whole {
            self.ids = group.after_ids;
            group.after
        } else {
            let mut state = now.clone();
            for id in &group.semesters {
                let target = group.after_ids.iter().position(|i| i == id);
                let current = self.ids.iter().position(|i| i == id);
                match (target, current) {
                    (Some(target), Some(current)) => state.semesters[current] = group.after.semesters[target].clone(),
                    (Some(target), None) => {
                        let place = target.min(self.ids.len());
                        self.ids.insert(place, *id);
                        state.semesters.insert(place, group.after.semesters[target].clone());
                    }
                    (None, Some(current)) => {
                        self.ids.remove(current);
                        state.semesters.remove(current);
                    }
                    (None, None) => {}
                }
            }
            if group.plans {
                state.plans = group.after.plans;
            }
            if group.todos {
                state.todos = group.after.todos;
            }
            state.active = self.ids.iter().position(|id| *id == group.to).unwrap_or(0);
            state
        };
        for step in group.steps {
            self.steps.push(step);
            if self.steps.len() > LIMIT {
                self.steps.remove(0);
            }
        }
        Some(state)
    }

    fn take_back(&mut self, step: &Step, now: &Semesters) -> Semesters {
        if step.whole {
            self.ids = step.ids.clone();
            return step.before.clone();
        }
        let mut state = now.clone();
        for id in &step.semesters {
            let was = step.ids.iter().position(|i| i == id);
            let is = self.ids.iter().position(|i| i == id);
            match (was, is) {
                (Some(was), Some(is)) => state.semesters[is] = step.before.semesters[was].clone(),
                (Some(was), None) => {
                    let place = was.min(self.ids.len());
                    self.ids.insert(place, *id);
                    state.semesters.insert(place, step.before.semesters[was].clone());
                }
                (None, Some(is)) => {
                    self.ids.remove(is);
                    state.semesters.remove(is);
                }
                (None, None) => {}
            }
        }
        if step.plans {
            state.plans = step.before.plans.clone();
        }
        if step.todos {
            state.todos = step.before.todos.clone();
        }
        // The semester stays as it is, unless the change itself had switched it.
        state.active = self.ids.iter().position(|id| *id == step.from).unwrap_or(0);
        state
    }
}

/// What Undo did, for its message.
#[derive(Debug, Clone, PartialEq)]
pub enum Undone {
    /// Something that was deleted is there again.
    Back(Thing),
    /// Something that was added is gone again.
    Gone(Thing),
    /// Something is as it was before.
    Changed(Thing),
    /// Several things at once.
    Several,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Thing {
    /// A semester, a course or a plan, by its name.
    Named(String),
    Event(Event),
    /// A line of the checklist.
    Todo(String),
}

/// Compares the state before and after Undo. A course that comes back brings its quizzes and
/// its lines of the checklist along: then it's about the course.
pub fn what_changed(old: &Semesters, new: &Semesters) -> Undone {
    let names = |s: &Semesters| s.semesters.iter().map(|x| x.name.clone()).collect::<Vec<_>>();
    if old.semesters.len() != new.semesters.len() {
        return sort_out(&names(old), &names(new), |n| Thing::Named(n.clone())).unwrap_or(Undone::Several);
    }
    let (a, b) = (&old.current().schedule, &new.current().schedule);
    // The classes that are off, online, or marked in attendance belong to their course.
    let of_course =
        |list: &[Cancelled], code: &str| list.iter().filter(|c| c.code == code).cloned().collect::<Vec<_>>();
    let courses = |s: &dili_core::Schedule| {
        let with = |c: &dili_core::Course| {
            let att: Vec<_> = s.attendance.iter().filter(|r| r.code == c.code).cloned().collect();
            (c.clone(), of_course(&s.cancelled, &c.code), of_course(&s.switched, &c.code), att)
        };
        s.courses.iter().map(with).collect::<Vec<_>>()
    };
    let about = [
        sort_out(&courses(a), &courses(b), |c| Thing::Named(c.0.code.clone())),
        sort_out(&old.plans, &new.plans, |p| Thing::Named(p.name.clone())),
        sort_out(&a.events, &b.events, |e| Thing::Event(e.clone())),
        sort_out(&old.todos, &new.todos, |t| Thing::Todo(t.text.clone())),
    ];
    // Classes and plans together: no single thing was changed (the test extras do that).
    if about[0].is_some() && about[1].is_some() {
        return Undone::Several;
    }
    if let Some(undone) = about.into_iter().flatten().next() {
        return undone;
    }
    // Its name, its dates or its study days.
    let semester = &new.current().name;
    if old.current() != new.current() { Undone::Changed(Thing::Named(semester.clone())) } else { Undone::Several }
}

/// `None` when both lists hold the same.
fn sort_out<T: PartialEq>(old: &[T], new: &[T], thing: impl Fn(&T) -> Thing) -> Option<Undone> {
    let came: Vec<&T> = new.iter().filter(|x| !old.contains(x)).collect();
    let went: Vec<&T> = old.iter().filter(|x| !new.contains(x)).collect();
    Some(match (&came[..], &went[..]) {
        ([], []) => return None,
        ([one], []) => Undone::Back(thing(one)),
        ([], [one]) => Undone::Gone(thing(one)),
        ([one], [_]) => Undone::Changed(thing(one)),
        _ => Undone::Several,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dili_core::{Course, CourseColor, Semester, Todo};

    fn course(code: &str) -> Course {
        Course {
            code: code.into(),
            name: code.into(),
            color: CourseColor::Gray,
            crn: None,
            section: None,
            units: None,
            instructor: None,
            reminders: None,
            meetings: Vec::new(),
            hidden: None,
            hue: None,
            emoji: None,
            link: None,
            online: false,
            attendance_limit: None,
            already_missed: 0,
        }
    }

    fn todo(text: &str) -> Todo {
        let due = dili_core::Due::Someday;
        Todo { text: text.into(), course: None, due, reminders: None, ticked: None, ticked_for: None }
    }

    /// The app in small: changes go through `change`, like the controller's `commit`.
    #[derive(Default)]
    struct App {
        now: Semesters,
        stack: UndoStack,
    }

    impl App {
        fn change(&mut self, f: impl FnOnce(&mut Semesters)) {
            let before = self.now.clone();
            f(&mut self.now);
            self.stack.record(before, &self.now);
        }

        fn add(&mut self, code: &str) {
            self.change(|s| s.current_mut().schedule.courses.push(course(code)));
        }

        fn teacher(&mut self, name: &str) {
            self.change(|s| s.current_mut().schedule.courses[0].instructor = Some(name.into()));
        }

        fn undo(&mut self) -> bool {
            match self.stack.undo(&self.now) {
                Some(state) => {
                    self.now = state;
                    true
                }
                None => false,
            }
        }

        fn redo(&mut self) -> bool {
            match self.stack.redo(&self.now) {
                Some(state) => {
                    self.now = state;
                    true
                }
                None => false,
            }
        }

        fn codes(&self) -> Vec<&str> {
            self.now.current().schedule.courses.iter().map(|c| c.code.as_str()).collect()
        }

        fn taught_by(&self) -> Option<&str> {
            self.now.current().schedule.courses[0].instructor.as_deref()
        }
    }

    fn semester(name: &str) -> Semester {
        Semester { name: name.into(), ..Default::default() }
    }

    #[test]
    fn plain_steps_undo_one_at_a_time() {
        let mut app = App::default();
        app.add("CS 201");
        app.add("MATH 202");
        assert!(app.undo());
        assert_eq!(app.codes(), ["CS 201"]);
        assert!(app.undo());
        assert!(app.codes().is_empty());
        assert!(!app.undo());
    }

    #[test]
    fn another_semesters_steps_wait_until_you_are_back() {
        let mut app = App::default();
        app.add("CS 201");
        app.change(|s| s.add(semester("Semester 2")));
        app.add("PHYS 101");
        app.now.active = 0;
        assert!(app.stack.can_undo(&app.now), "adding CS 201");
        app.add("MATH 202");
        app.now.active = 1;
        // In Semester 2 Undo takes back what was done there, and leaves MATH 202 alone.
        assert!(app.undo());
        assert_eq!((app.now.active, app.codes()), (1, vec![]));
        app.now.active = 0;
        assert_eq!(app.codes(), ["CS 201", "MATH 202"]);
        assert!(app.undo());
        assert_eq!((app.now.active, app.codes()), (0, vec!["CS 201"]));
    }

    #[test]
    fn nothing_to_undo_in_a_semester_without_changes() {
        let mut app = App {
            now: Semesters { semesters: vec![semester("1"), semester("2")], ..Default::default() },
            ..Default::default()
        };
        app.add("CS 201");
        app.now.active = 1;
        assert!(!app.stack.can_undo(&app.now));
        assert!(!app.undo());
        app.now.active = 0;
        assert!(app.undo());
    }

    #[test]
    fn the_shared_checklist_never_loses_a_later_change() {
        let mut app = App {
            now: Semesters { semesters: vec![semester("1"), semester("2")], ..Default::default() },
            ..Default::default()
        };
        app.change(|s| s.todos.push(todo("one")));
        app.now.active = 1;
        app.change(|s| s.todos.push(todo("two")));
        app.now.active = 0;
        assert!(!app.undo(), "\"two\" came later, and would be lost");
        app.now.active = 1;
        assert!(app.undo());
        app.now.active = 0;
        assert!(app.undo());
        assert!(app.now.todos.is_empty());
    }

    #[test]
    fn a_deleted_semester_comes_back_with_its_own_steps() {
        let mut app = App {
            now: Semesters { semesters: vec![semester("1"), semester("2"), semester("3")], ..Default::default() },
            ..Default::default()
        };
        app.add("CS 201");
        app.change(|s| {
            s.remove(0);
        });
        assert_eq!(app.now.current().name, "2");
        app.now.active = 1;
        app.add("BIO 101");
        assert!(app.undo(), "adding BIO 101");
        app.add("CHEM 101");
        app.now.active = 0;
        assert!(app.undo());
        assert_eq!((app.now.current().name.as_str(), app.codes()), ("1", vec!["CS 201"]));
        assert_eq!(app.now.semesters[2].schedule.courses.len(), 1, "CHEM 101 in Semester 3 stays");
        assert!(app.undo(), "adding CS 201, from before the semester was deleted");
        assert!(app.codes().is_empty());
    }

    #[test]
    fn a_new_semester_goes_away_again() {
        let mut app = App::default();
        app.add("CS 201");
        app.change(|s| s.add(semester("Semester 2")));
        assert!(app.undo());
        assert_eq!((app.now.semesters.len(), app.codes()), (1, vec!["CS 201"]));
    }

    #[test]
    fn a_file_with_other_semesters_goes_back_as_a_whole() {
        let mut app = App::default();
        app.add("CS 201");
        let old = app.now.clone();
        app.change(|s| {
            *s = Semesters { semesters: vec![semester("A"), semester("B"), semester("C")], ..Default::default() }
        });
        app.add("PHYS 101");
        app.now.active = 2;
        assert!(!app.undo(), "PHYS 101 in A would be lost");
        app.now.active = 0;
        assert!(app.undo());
        app.now.active = 2;
        assert!(app.undo());
        assert_eq!(app.now, old);
        assert!(app.undo());
    }

    #[test]
    fn a_run_of_clashing_changes_undoes_together() {
        let mut app = App::default();
        app.add("CS 201"); // fine
        app.teacher("1");
        app.stack.tag_clash("CS 201", true);
        for name in ["2", "3"] {
            app.teacher(name); // still clashing
            app.stack.tag_clash("CS 201", false);
        }
        assert!(app.undo());
        assert_eq!(app.taught_by(), None, "back to the last state without the clash");
        assert!(app.undo());
        assert!(app.codes().is_empty());
    }

    #[test]
    fn another_course_breaks_the_run() {
        let mut app = App::default();
        app.add("CS 201");
        app.stack.tag_clash("MATH 202", true);
        app.teacher("1");
        app.stack.tag_clash("CS 201", true);
        app.teacher("2");
        app.stack.tag_clash("CS 201", false);
        assert!(app.undo());
        assert_eq!((app.codes(), app.taught_by()), (vec!["CS 201"], None));
    }

    #[test]
    fn after_keep_both_edits_undo_one_at_a_time() {
        let mut app = App::default();
        app.add("CS 201");
        app.stack.tag_clash("CS 201", true);
        app.teacher("1");
        app.stack.tag_clash("CS 201", false);
        app.stack.keep_clash();
        // Later edits don't change what it clashes with.
        for name in ["2", "3"] {
            app.teacher(name);
            app.stack.tag_clash("CS 201", false);
        }
        for name in [Some("2"), Some("1"), None] {
            assert!(app.undo());
            assert_eq!(app.taught_by(), name);
        }
        // A new clash starts a new run.
        app.teacher("4");
        app.stack.tag_clash("CS 201", true);
        app.teacher("5");
        app.stack.tag_clash("CS 201", false);
        assert!(app.undo());
        assert_eq!(app.taught_by(), None);
    }

    #[test]
    fn limit_drops_the_oldest() {
        let mut app = App::default();
        for i in 0..LIMIT + 5 {
            app.add(&i.to_string());
        }
        let count = std::iter::from_fn(|| app.undo().then_some(())).count();
        assert_eq!((count, app.codes().len()), (LIMIT, 5));
    }

    #[test]
    fn it_knows_what_it_did() {
        let named = |n: &str| Thing::Named(n.into());
        let mut full = Semesters::default();
        full.current_mut().schedule.courses = vec![course("CS 201"), course("MATH 202")];
        full.todos = vec![todo("Read chapter 4")];
        // Deleting a course takes its lines along.
        let mut without = full.clone();
        without.current_mut().schedule.courses.remove(0);
        without.todos.clear();
        assert_eq!(what_changed(&without, &full), Undone::Back(named("CS 201")));
        assert_eq!(what_changed(&full, &without), Undone::Gone(named("CS 201")));
        let mut edited = full.clone();
        edited.current_mut().schedule.courses[1].units = Some(3);
        assert_eq!(what_changed(&edited, &full), Undone::Changed(named("MATH 202")));
        let mut unticked = full.clone();
        unticked.todos.clear();
        assert_eq!(what_changed(&unticked, &full), Undone::Back(Thing::Todo("Read chapter 4".into())));
        let mut cleared = full.clone();
        cleared.current_mut().schedule.courses.clear();
        assert_eq!(what_changed(&cleared, &full), Undone::Several);
        let mut renamed = full.clone();
        renamed.current_mut().name = "Spring".into();
        assert_eq!(what_changed(&full, &renamed), Undone::Changed(named("Spring")));
        let mut two = full.clone();
        two.add(semester("Semester 2"));
        assert_eq!(what_changed(&two, &full), Undone::Gone(named("Semester 2")));
    }

    #[test]
    fn redo_mirrors_undo_per_semester_and_clears_on_new_edit() {
        let mut app = App {
            now: Semesters { semesters: vec![semester("1"), semester("2")], ..Default::default() },
            ..Default::default()
        };
        app.add("CS 201");
        app.add("MATH 202");
        assert!(app.undo());
        assert_eq!(app.codes(), ["CS 201"]);

        // Redo does nothing in another semester.
        app.now.active = 1;
        assert!(!app.stack.can_redo(&app.now));
        assert!(!app.redo());
        // Editing semester 2 doesn't wipe semester 1's redo.
        app.add("PHYS 101");

        app.now.active = 0;
        assert!(app.stack.can_redo(&app.now));
        assert!(app.redo());
        assert_eq!(app.codes(), ["CS 201", "MATH 202"]);
        assert!(!app.redo());
        // Semester 2's edit stayed intact.
        app.now.active = 1;
        assert_eq!(app.codes(), ["PHYS 101"]);

        // Undo then a new edit in the same semester clears redo.
        app.now.active = 0;
        assert!(app.undo());
        app.add("ENG 101");
        assert!(!app.stack.can_redo(&app.now));
        assert!(!app.redo());
    }

    #[test]
    fn redo_restores_a_reverted_clash_run_in_one_press() {
        let mut app = App::default();
        app.add("CS 201");
        app.teacher("1");
        app.stack.tag_clash("CS 201", true);
        app.teacher("2");
        app.stack.tag_clash("CS 201", false);
        app.teacher("3");
        app.stack.tag_clash("CS 201", false);

        assert!(app.undo());
        assert_eq!(app.taught_by(), None);
        assert!(app.redo());
        assert_eq!(app.taught_by(), Some("3"));
        // Undoing again still takes back the whole clash run in one press.
        assert!(app.undo());
        assert_eq!(app.taught_by(), None);
    }
}
