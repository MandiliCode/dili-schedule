//! Plans: the window to add or change one, moving and calling them off.

use dili_core::{Agenda, What};

use super::*;

/// The window's text boxes: name, place and emoji.
type Texts = (String, String, Option<&'static str>);

impl Controller {
    pub(super) fn plan_defaults(&self) -> Vec<u16> {
        self.state.borrow().settings.reminders.before.clone()
    }

    /// The plan at this place in the UI's list (plans stand after the courses).
    pub(super) fn plan_at(&self, index: i32) -> Option<usize> {
        let courses = self.state.borrow().schedule().courses.len();
        usize::try_from(index).ok()?.checked_sub(courses)
    }

    /// A date given by the UI in days from today.
    pub(super) fn date_at(&self, offset: i32) -> jiff::civil::Date {
        days_after(self.state.borrow().clock.now().date, offset.into())
    }

    /// Opens the window for a new plan: on that day (from today) at that time, if given.
    pub(super) fn new_plan(&self, at: Option<(i32, i32)>) {
        let now = self.moment_now();
        let date = at.map(|(offset, _)| self.date_at(offset));
        // Another week that's already gone: nothing can be planned there.
        if self.week_shift.get() < 0 && date.is_some_and(|d| d < now.date()) {
            return self.show_toast(ToastKind::Past, "", false);
        }
        let start = at.and_then(|(_, minutes)| TimeOfDay::from_minutes(minutes.max(0) as u16));
        let mut draft = PlanDraft::new(date, start, &self.plan_defaults(), now);
        draft.color = {
            let st = self.state.borrow();
            dili_core::CourseColor::ALL[unused_color(st.schedule())]
        };
        self.open_plan_editor(draft, "", "", -1);
    }

    pub(super) fn edit_plan(&self, plan: usize) {
        let Some(p) = self.state.borrow().semesters.plans.get(plan).cloned() else { return };
        let draft = PlanDraft::edit(plan, &p, &self.plan_defaults(), self.moment_now());
        let emoji = view::emoji_index(p.emoji.as_deref());
        self.open_plan_editor(draft, &p.name, p.place.as_deref().unwrap_or(""), emoji);
    }

    fn open_plan_editor(&self, draft: PlanDraft, name: &str, place: &str, emoji: i32) {
        let is_new = draft.index.is_none();
        self.draft_hue.set(draft.hue);
        self.set_custom_colors();
        *self.plan_draft.borrow_mut() = Some(draft);
        self.with_ui(|ui| {
            ui.global::<App>().set_picked(-1);
            let e = ui.global::<PlanEditor>();
            e.set_is_new(is_new);
            e.set_name(name.into());
            e.set_place(place.into());
            e.set_emoji(emoji);
            e.set_problem(PlanProblem::None);
            e.set_open(true);
        });
        self.show_plan_draft();
        *self.window_baseline.borrow_mut() = self.plan_contents();
    }

    /// What's in the window, to notice changes.
    pub(super) fn plan_contents(&self) -> String {
        let (name, place, emoji) = self.plan_texts();
        let draft = self.plan_draft.borrow();
        draft.as_ref().map(|d| d.fingerprint(&name, &place, emoji)).unwrap_or_default()
    }

    /// Esc, or a click outside.
    pub(super) fn leave_plan(&self) {
        let changed = self.plan_contents() != *self.window_baseline.borrow();
        self.leave(changed, Self::close_plan_editor);
    }

    pub(super) fn edit_plan_draft(&self, change: impl FnOnce(&mut PlanDraft)) {
        {
            let mut draft = self.plan_draft.borrow_mut();
            let Some(draft) = draft.as_mut() else { return };
            change(draft);
        }
        self.with_ui(|ui| ui.global::<PlanEditor>().set_problem(PlanProblem::None));
        self.show_plan_draft();
    }

    /// A template: its colour, emoji and times; and its name, unless the student wrote another.
    pub(super) fn pick_plan_kind(&self, kind: i32, name: &str) {
        self.draft_hue.set(None);
        self.with_ui(|ui| {
            let e = ui.global::<PlanEditor>();
            let typed = e.get_name();
            let from_template = (0..4).any(|k| e.invoke_kind_name(k) == typed);
            if typed.trim().is_empty() || from_template {
                e.set_name(name.into());
            }
        });
        let mut emoji = None;
        self.edit_plan_draft(|d| emoji = d.pick(kind.max(0) as usize));
        if emoji.is_some() {
            self.with_ui(|ui| ui.global::<PlanEditor>().set_emoji(view::emoji_index(emoji)));
        }
    }

    fn plan_texts(&self) -> Texts {
        let Some(ui) = self.ui.upgrade() else { return Texts::default() };
        let e = ui.global::<PlanEditor>();
        let emoji = usize::try_from(e.get_emoji()).ok().and_then(|i| crate::emoji_list::EMOJI.get(i)).copied();
        (e.get_name().into(), e.get_place().into(), emoji)
    }

    fn show_plan_draft(&self) {
        let fmt = self.format();
        let rtl = fmt.language.right_to_left;
        let defaults = self.plan_defaults();
        let (name, place, emoji) = self.plan_texts();
        let st = self.state.borrow();
        let draft = self.plan_draft.borrow();
        let Some(d) = draft.as_ref() else { return };
        let today = st.clock.now().date;

        // What it would overlap, as it is now.
        let mut plans = st.semesters.plans.clone();
        let plan = d.plan(&name, &place, emoji, &defaults);
        let at = d.index.filter(|i| *i < plans.len()).unwrap_or(plans.len());
        if at < plans.len() {
            plans[at] = plan;
        } else {
            plans.push(plan);
        }
        let agenda = Agenda { schedule: st.schedule(), plans: &plans };
        let mut clashes: Vec<String> = agenda.clashes_of(at, today).iter().map(|c| what_name(agenda, c.with)).collect();
        clashes.dedup();

        let mut leads: Vec<u16> = crate::plans::LEADS.iter().chain(&d.leads).chain(&defaults).copied().collect();
        leads.sort_unstable();
        leads.dedup();
        let mut leads: Vec<LeadView> = leads
            .into_iter()
            .map(|m| LeadView { minutes: m.into(), label: fmt.number(m.into()).into(), on: d.leads.contains(&m) })
            .collect();
        if rtl {
            leads.reverse();
        }
        let order = day_order(st.schedule(), rtl);
        self.with_ui(|ui| {
            let e = ui.global::<PlanEditor>();
            e.set_kind(d.kind.map_or(-1, |k| k as i32));
            e.set_color(if d.hue.is_some() { 9 } else { d.color.index() as i32 });
            e.set_hue(d.hue.map_or(-1, i32::from));
            e.set_weekly(d.weekly);
            e.set_day_order(view::model(order));
            e.set_days(view::model(d.days.to_vec()));
            e.set_dates(view::model(
                d.dates
                    .iter()
                    .map(|date| PlanDate {
                        weekday: dili_core::weekday_of(*date).index() as i32,
                        date: fmt.day_month(date.month() as u8, date.day() as u8).into(),
                        past: *date < today,
                    })
                    .collect(),
            ));
            e.set_start(fmt.time(d.start.minutes().into()).into());
            e.set_end(fmt.time(d.end.minutes().into()).into());
            e.set_start_min(d.start.minutes().into());
            e.set_end_min(d.end.minutes().into());
            e.set_next_day(d.end < d.start);
            e.set_leads(view::model(leads));
            e.set_clash(clashes.first().cloned().unwrap_or_default().into());
            e.set_clash_more(clashes.len().saturating_sub(1) as i32);
        });
    }

    pub(super) fn close_plan_editor(&self) {
        *self.plan_draft.borrow_mut() = None;
        self.with_ui(|ui| {
            ui.global::<TimePicker>().set_open(false);
            ui.global::<DatePicker>().set_open(false);
            ui.global::<PlanEditor>().set_open(false);
        });
    }

    pub(super) fn save_plan(&self) {
        let (name, place, emoji) = self.plan_texts();
        let defaults = self.plan_defaults();
        let built = {
            let draft = self.plan_draft.borrow();
            let Some(d) = draft.as_ref() else { return };
            d.build(&name, &place, emoji, &defaults).map(|plan| (d.index, plan))
        };
        let (index, plan) = match built {
            Ok(built) => built,
            Err(problem) => {
                self.pending_quit.set(false);
                let v = self.phrases.borrow_mut().next("plan-problem");
                return self.with_ui(|ui| {
                    ui.global::<PlanEditor>().set_problem_v(v);
                    ui.global::<PlanEditor>().set_problem(problem);
                });
            }
        };
        self.close_plan_editor();
        let name = plan.name.clone();
        let at = index.unwrap_or(self.state.borrow().semesters.plans.len());
        let before = index.map(|i| self.plan_partners(i)).unwrap_or_default();
        let kind = if index.is_some() { ToastKind::Saved } else { ToastKind::Added };
        if index.is_none() {
            // It drops onto the timetable, like a new course.
            let place = (self.state.borrow().schedule().courses.len() + at) as i32;
            self.with_ui(|ui| ui.global::<App>().set_fresh_course(place));
        }
        let changed = self.commit_with_toast(
            |s| {
                match s.plans.get_mut(at) {
                    Some(old) if *old == plan => return false,
                    Some(old) => *old = plan,
                    None => s.plans.push(plan),
                }
                true
            },
            kind,
            &name,
        );
        if changed && !self.after_plan_change(at, &name, &before) {
            self.play_effect(Effect::Save);
        }
        self.finish_pending_quit();
    }

    pub(super) fn delete_plan(&self, plan: usize) {
        let Some(name) = self.state.borrow().semesters.plans.get(plan).map(|p| p.name.clone()) else { return };
        let deleted = self.commit_with_toast(
            |s| {
                s.plans.remove(plan);
                true
            },
            ToastKind::Deleted,
            &name,
        );
        if deleted {
            self.play_effect(Effect::Delete);
        }
    }

    /// A plan's block was dragged to another day or time (or its end was): for good, like a class.
    pub(super) fn move_plan(&self, plan: usize, from: i32, to: i32, start: TimeOfDay, end: TimeOfDay) {
        let Some(p) = self.state.borrow().semesters.plans.get(plan).cloned() else { return };
        let (from, to) = (self.date_at(from), self.date_at(to));
        if !p.is_weekly() && from != to && to < self.moment_now().date() {
            return self.show_toast(ToastKind::Past, "", false);
        }
        let before = self.plan_partners(plan);
        let changed = self.commit_with_toast(
            |s| dili_core::move_plan(&mut s.plans, plan, from, to, start, end),
            ToastKind::Moved,
            &p.name,
        );
        if changed {
            // Joined with another part of itself, it may stand a little earlier now.
            let at = {
                let st = self.state.borrow();
                let plans = &st.semesters.plans;
                let here = |q: &dili_core::Plan| q.name == p.name && (q.start, q.end) == (start, end) && q.falls_on(to);
                plans.iter().position(here).unwrap_or(plan)
            };
            self.after_plan_change(at, &p.name, &before);
        }
    }

    /// Calls a weekly plan off on one date, or brings it back.
    pub(super) fn toggle_plan(&self, plan: usize, offset: i32) {
        let date = self.date_at(offset);
        let Some(p) = self.state.borrow().semesters.plans.get(plan).cloned() else { return };
        let mut off = false;
        self.commit(|s| {
            off = s.plans[plan].toggle_skipped(date);
            true
        });
        // With other days left this week, the message names the day.
        let kind = match off {
            true if p.days.len() > 1 => ToastKind::CancelledDay,
            true => ToastKind::Cancelled,
            false => ToastKind::Restored,
        };
        self.with_ui(|ui| ui.global::<ToastState>().set_day(dili_core::weekday_of(date).index() as i32));
        self.show_toast(kind, &p.name, true);
    }

    /// Names of what a plan overlaps from today on.
    fn plan_partners(&self, plan: usize) -> Vec<String> {
        let st = self.state.borrow();
        let agenda = st.agenda();
        agenda.clashes_of(plan, st.clock.now().date).iter().map(|c| what_name(agenda, c.with)).collect()
    }

    /// Names of the plans that overlap a course's classes from today on.
    pub(super) fn course_plans(&self, course: usize) -> Vec<String> {
        let st = self.state.borrow();
        let agenda = st.agenda();
        let clashes = agenda.plan_clashes(st.clock.now().date);
        let mine = clashes.iter().filter(|c| matches!(c.with, What::Class(b) if b.course == course));
        mine.map(|c| agenda.plans[c.plan].name.clone()).collect()
    }

    /// After a plan was saved or moved: a run of clashing changes is undone at once, and a new
    /// clash is pointed out. True when it was.
    fn after_plan_change(&self, plan: usize, name: &str, before: &[String]) -> bool {
        self.warn_clash(name, &format!("plan {name}"), before, &self.plan_partners(plan))
    }
}

/// What a class or a plan is called in messages: the course's code, or the plan's name.
fn what_name(agenda: Agenda, what: What) -> String {
    match what {
        What::Class(b) => agenda.schedule.courses[b.course].code.clone(),
        What::Plan(i) => agenda.plans[i].name.clone(),
    }
}

/// The seven weekdays in reading order, starting with the study week's first day.
pub(super) fn day_order(schedule: &Schedule, rtl: bool) -> Vec<i32> {
    let first = schedule.week.first().map_or(0, |d| d.index() as i32);
    let mut order: Vec<i32> = (0..7).map(|n| (first + n) % 7).collect();
    if rtl {
        order.reverse();
    }
    order
}
