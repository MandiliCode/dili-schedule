//! Online classes: switching one online for a week, their links, and joining.

use super::*;

impl Controller {
    /// This week's class of an in-person course goes online, or back to its room.
    pub(super) fn toggle_online(&self, course: usize, offset: i32, start: i32) {
        let date = self.date_at(offset);
        let day = dili_core::weekday_of(date);
        let Some(start) = u16::try_from(start).ok().and_then(TimeOfDay::from_minutes) else { return };
        let (week_of, code) = {
            let st = self.state.borrow();
            let schedule = st.schedule();
            let Some(c) = schedule.courses.get(course) else { return };
            (schedule.week_start(date).to_string(), c.code.clone())
        };
        self.commit(|s| {
            s.current_mut().schedule.toggle_switched(&code, day, start, &week_of);
            true
        });
        let (online, has_link) = {
            let st = self.state.borrow();
            let schedule = st.schedule();
            let block = schedule.blocks().into_iter().find(|b| b.course == course && b.day == day && b.start == start);
            let online = block.is_some_and(|b| schedule.is_online(&b, &week_of));
            (online, block.is_some_and(|b| schedule.link_for(b.course, b.meeting).is_some()))
        };
        self.show_toast(if online { ToastKind::Online } else { ToastKind::InPerson }, &code, true);
        if online && !has_link {
            self.link_course.set(course);
            self.with_ui(|ui| ui.global::<LinkDialog>().invoke_show(code.into()));
        }
    }

    /// The link pasted after a class went online: kept for the whole course.
    pub(super) fn save_link(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let dialog = ui.global::<LinkDialog>();
        if !dialog.get_open() {
            return;
        }
        let Some(link) = dili_core::clean_link(&dialog.get_link()) else {
            return dialog.set_bad(true);
        };
        let course = self.link_course.get();
        dialog.set_open(false);
        let code = String::from(dialog.get_code());
        // Its own message, so Undo there takes back the link and not the switch before it.
        let changed = self.commit_with_toast(
            |s| match s.current_mut().schedule.courses.get_mut(course) {
                Some(c) => {
                    c.link = Some(link);
                    true
                }
                None => false,
            },
            ToastKind::Saved,
            &code,
        );
        if changed {
            self.play_effect(Effect::Save);
        }
    }

    /// Opens a class's link in the browser (or the app that handles it). Only ever https:
    /// links are checked again on the way out.
    pub(super) fn join(&self, course: usize, meeting: Option<usize>) {
        let link = self.state.borrow().schedule().link_for(course, meeting.unwrap_or(usize::MAX));
        if let Some(link) = link {
            let result = opener::open_browser(&link);
            self.not_opened(Some(link), result);
        }
    }

    /// Joins an online class from the running semester (used by the Now card even while viewing another semester).
    pub(super) fn join_live(&self, course: usize, meeting: Option<usize>) {
        let link = {
            let st = self.state.borrow();
            st.running_schedule().and_then(|s| s.link_for(course, meeting.unwrap_or(usize::MAX)))
        };
        if let Some(link) = link {
            let result = opener::open_browser(&link);
            self.not_opened(Some(link), result);
        }
    }

    /// "Join" on a notification: "2026-12-23|930|CS 201". When the class was changed since, or
    /// lost its link, the app opens instead.
    pub(super) fn join_from_notification(&self, argument: &str) {
        let Some(Subject::Class { code, date, start }) = snoozed_class(argument) else { return self.show_window() };
        let class = {
            let st = self.state.borrow();
            st.running_schedule().and_then(|schedule| {
                let mut on_day = schedule.classes_on(date).into_iter();
                let class = on_day.find(|b| b.start == start && schedule.courses[b.course].code == code);
                class.filter(|b| schedule.link_for(b.course, b.meeting).is_some())
            })
        };
        match class {
            Some(b) => self.join_live(b.course, Some(b.meeting)),
            None => self.show_window(),
        }
    }
}
