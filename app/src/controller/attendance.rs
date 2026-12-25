//! Attendance ("Can I skip?"): Unconfirmed catch-up queue, per-course history & limits,
//! floating Class Card status row, and quiet post-class "Were you there?" notifications.

use dili_core::{AttendanceLimit, AttendanceStatus, ClassSession};

use super::*;

impl Controller {
    /// Ensures every semester with courses has an `attendance_since` date so upgrading mid-semester
    /// tracks from today forward instead of flooding Unconfirmed with months of past classes.
    pub(super) fn ensure_attendance_since(&self) {
        let mut st = self.state.borrow_mut();
        let today = st.clock.now().date;
        let mut changed = false;
        for sem in &mut st.semesters.semesters {
            if sem.schedule.attendance_since.is_none() && !sem.schedule.courses.is_empty() {
                let start = match sem.schedule.starts {
                    Some(s) if s > today => s,
                    _ => today,
                };
                sem.schedule.attendance_since = Some(start);
                changed = true;
            }
        }
        if changed {
            let result = st.save_semesters();
            drop(st);
            self.saved(result);
        }
    }

    pub(super) fn open_attendance(&self) {
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_picked(-1);
            app.set_calendar_open(false);
            app.set_checklist_open(false);
            app.set_attendance_open(true);
            app.set_settings_open(false);
        });
        self.refresh_attendance();
    }

    /// Pushes unconfirmed classes, per-course attendance cards, totals, and the floating
    /// class card's finished-class status to the UI.
    pub(super) fn refresh_attendance(&self) {
        let lang = self.language();
        let fmt = self.format();
        let st = self.state.borrow();
        let now = st.clock.now();
        let at = moment(now.date, now.time);
        let config = st.settings.attendance.config();
        let (unconfirmed, courses, (attended, absent, excused)) =
            view::attendance_views(st.schedule(), lang, &fmt, at, config);
        drop(st);
        self.with_ui(|ui| {
            let app = ui.global::<App>();
            app.set_unconfirmed(view::model(unconfirmed));
            app.set_attendance_courses(view::model(courses));
            app.set_attendance_total_attended(attended);
            app.set_attendance_total_absent(absent);
            app.set_attendance_total_excused(excused);
        });
        self.refresh_picked_attendance();
    }

    /// Updates the finished-class attendance row inside the floating `CoursePopup`.
    pub(super) fn refresh_picked_attendance(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let app = ui.global::<App>();
        let picked = app.get_picked();
        let block_idx = app.get_picked_block();
        let cleared = || {
            app.set_picked_attendance_shown(false);
            app.set_picked_attendance_status(-1);
            app.set_picked_attendance_date("".into());
            app.set_picked_attendance_start(0);
        };
        if picked < 0 || block_idx < 0 {
            return cleared();
        }
        let Some(block) = app.get_blocks().row_data(block_idx as usize) else { return cleared() };
        if block.plan || block.hidden || block.cancelled {
            return cleared();
        }
        let st = self.state.borrow();
        let schedule = st.schedule();
        let Some(course) = schedule.courses.get(block.course as usize) else { return cleared() };
        let config = st.settings.attendance.config();
        if schedule.effective_limit(course, config).is_off() {
            return cleared();
        }
        let now = st.clock.now();
        let date = days_after(now.date, i64::from(block.offset));
        if date < schedule.tracking_start(now.date) {
            return cleared();
        }
        let Some(start) = u16::try_from(block.start).ok().and_then(TimeOfDay::from_minutes) else {
            return cleared();
        };
        let end_min = u16::try_from(block.end % i32::from(DAY)).ok().and_then(TimeOfDay::from_minutes).unwrap_or(start);
        let ended = dili_core::session_end(date, start, end_min) <= moment(now.date, now.time);
        if !ended {
            return cleared();
        }
        let status = schedule.attendance_for(&course.code, date, start).map_or(-1, |s| s.index() as i32);
        app.set_picked_attendance_shown(true);
        app.set_picked_attendance_status(status);
        app.set_picked_attendance_date(date.to_string().into());
        app.set_picked_attendance_start(block.start);
    }

    /// Marks one class session in the currently viewed semester (with Undo).
    pub(super) fn mark_attendance(&self, code: &str, date_iso: &str, start_min: i32, status_idx: i32) {
        let Ok(date) = date_iso.parse::<jiff::civil::Date>() else { return };
        let Some(start) = u16::try_from(start_min).ok().and_then(TimeOfDay::from_minutes) else { return };
        let Some(status) = usize::try_from(status_idx).ok().and_then(AttendanceStatus::from_index) else { return };
        let changed = self.commit(|s| s.current_mut().schedule.set_attendance(code, date, start, status));
        if changed {
            self.play_effect(Effect::ToggleOn);
        }
    }

    /// Marks every currently unconfirmed session in the viewed semester as `Attended` (1 Undo step).
    pub(super) fn mark_all_attended(&self) {
        let now = self.moment_now();
        let config = self.state.borrow().settings.attendance.config();
        let mut count = 0usize;
        let changed = self.commit(|s| {
            count = s.current_mut().schedule.mark_all_attended(now, config);
            count > 0
        });
        if changed {
            self.play_effect(Effect::Save);
            self.show_toast(ToastKind::Saved, &self.format().number(count as i64), true);
        }
    }

    /// Adjusts `course.already_missed` by `delta` (`+1` or `-1`) from the Attendance page.
    pub(super) fn step_already_missed(&self, course: usize, delta: i32) {
        let changed = self.commit(|s| {
            let Some(c) = s.current_mut().schedule.courses.get_mut(course) else { return false };
            let next = (i32::from(c.already_missed) + delta).clamp(0, 50) as u16;
            if next == c.already_missed {
                return false;
            }
            c.already_missed = next;
            true
        });
        if changed {
            self.play_effect(Effect::ToggleOn);
        }
    }

    /// Settings → Attendance: default limit (`mode`: 0 = Percent, 1 = Count, 2 = Off).
    pub(super) fn set_attendance_default(&self, mode: i32, value: i32) {
        let limit = match mode {
            0 => AttendanceLimit::Percent { value: value.clamp(5, 75) as u8 },
            1 => AttendanceLimit::Count { value: value.clamp(0, 50) as u16 },
            _ => AttendanceLimit::Off,
        };
        self.update_settings(|s| s.attendance.default_limit = limit);
    }

    /// Settings → Attendance: how many lates equal 1 absence (`0` = noted only).
    pub(super) fn set_attendance_lates(&self, lates: i32) {
        let lates = lates.clamp(0, 10) as u8;
        self.update_settings(|s| s.attendance.lates_per_absence = lates);
    }

    /// Settings → Attendance: toggle post-class "Were you there?" Windows notifications.
    pub(super) fn set_attendance_ask(&self, ask: bool) {
        self.update_settings(|s| s.attendance.ask_after_class = ask);
    }

    /// Sends a quiet "Were you there?" notification for any tracked class that just ended.
    /// Missed/closed-app classes aren't spammed later; they wait in Unconfirmed.
    pub(super) fn check_attendance_prompts(&self, now: &Now) {
        let due: Vec<(ClassSession, dili_core::Schedule)> = {
            let st = self.state.borrow();
            if !st.settings.attendance.ask_after_class {
                return;
            }
            let Some(schedule) = st.running_schedule() else { return };
            let at = moment(now.date, now.time);
            let config = st.settings.attendance.config();
            let mut engine = self.reminders.borrow_mut();
            schedule
                .recently_ended_unconfirmed(at, 2, config)
                .into_iter()
                .filter(|s| engine.mark_attendance_prompted(s.date, &s.code, s.start))
                .map(|s| (s, schedule.clone()))
                .collect()
        };
        for (session, schedule) in due {
            self.send_attendance_prompt(&session, &schedule);
        }
    }

    /// Builds and sends one quiet 3-button Windows notification ("Were you at CS 201?").
    pub(super) fn send_attendance_prompt(&self, session: &ClassSession, schedule: &Schedule) {
        let Some(ui) = self.ui.upgrade() else { return };
        let fmt = self.format();
        let lang = self.language();
        let config = self.state.borrow().settings.attendance.config();
        let Some(course) = schedule.courses.get(session.course) else { return };
        let stats = schedule.course_attendance(session.course, config);
        let variant = self.phrases.borrow_mut().next("attendance-prompt");
        let messages = ui.global::<Messages>();
        let title = messages.invoke_attendance_prompt_title(session.code.as_str().into(), variant);
        let time = fmt.range(session.start.minutes().into(), session.end.minutes().into());
        let rem_text = fmt.number(stats.remaining.max(0).into());
        let over_text = fmt.number((-stats.remaining).max(0).into());
        let body = messages.invoke_attendance_prompt_body(
            course.name.get(lang).into(),
            time.into(),
            stats.remaining,
            rem_text.into(),
            over_text.into(),
        );
        let key = format!("{}|{}|{}", session.date, session.start.minutes(), session.code);
        let actions = vec![
            Action { label: messages.invoke_attended_label().into(), argument: Some(format!("att|0|{key}")) },
            Action { label: messages.invoke_absent_label().into(), argument: Some(format!("att|2|{key}")) },
            Action { label: messages.invoke_cancelled_label().into(), argument: Some(format!("att|4|{key}")) },
        ];
        // Always quiet (never an alarm, no custom sound loop).
        let toast = Toast {
            tag: toast_tag(&format!("att-{key}")),
            title: title.into(),
            body: body.into(),
            launch: "open-attendance".into(),
            alarm: false,
            sound: None,
            actions,
        };
        self.show_notification(&toast);
    }

    /// Handles a button click on a "Were you there?" notification:
    /// `rest` = `"<status>|<date>|<start>|<code>"`.
    pub(super) fn attendance_from_notification(&self, rest: &str) {
        let mut parts = rest.splitn(4, '|');
        let (Some(status_s), Some(date_s), Some(start_s), Some(code)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            self.show_window();
            return self.open_attendance();
        };
        let Ok(status_idx) = status_s.parse::<usize>() else { return };
        let Some(status) = AttendanceStatus::from_index(status_idx) else { return };
        let Ok(date) = date_s.parse::<jiff::civil::Date>() else { return };
        let Ok(start_min) = start_s.parse::<u16>() else { return };
        let Some(start) = TimeOfDay::from_minutes(start_min) else { return };
        let running = self.state.borrow().running_semester_index();
        let Some(sem_idx) = running else { return };
        let changed = self.commit(|s| {
            let Some(sem) = s.semesters.get_mut(sem_idx) else { return false };
            sem.schedule.set_attendance(code, date, start, status)
        });
        if changed {
            self.play_effect(Effect::ToggleOn);
        }
    }
}
