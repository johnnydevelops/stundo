//! Batch-2 features: other timetables, Lehrstoff history, office hours, school
//! calendar, free rooms, message reader, homework checklist + reminders, exam
//! reminders, grade calculator, settings, calendar export, accounts and children.

use std::sync::atomic::Ordering;

use chrono::{Datelike, Days, Local, NaiveDate, NaiveTime, TimeZone, Timelike};
use slint::ComponentHandle;
use untis_core::{Attachment, Backend, Client, Demo, Error, Exam, HomeworkData};

use super::*;
use crate::store::Settings;
use crate::views::{Tr, model, ss};

/// Demo parent account (two children).
pub fn demo_parent() -> Demo {
    Demo::parent(today())
}

/// Demo teacher account (class register).
pub fn demo_teacher() -> Demo {
    Demo::teacher(today())
}

// ---------------------------------------------------------------------------
// Wiring
// ---------------------------------------------------------------------------

pub fn wire(ui: &AppWindow) {
    let app = ui.global::<App>();
    let p = platform::get();
    app.set_can_scan(p.can_scan_qr());
    app.set_can_notify_changes(p.supports_change_notifications());
    // Demo accounts: developer builds only (debug Rust or the `demo` feature).
    app.set_show_demo(cfg!(feature = "demo") || cfg!(debug_assertions));
    load_settings_into_ui(ui);

    app.on_scan_qr(|| {
        platform::get().scan_qr(Box::new(|text| {
            if let Some(text) = text {
                on_ui(move |ui| {
                    let app = ui.global::<App>();
                    app.set_qr_link(ss(&text));
                    app.invoke_login_qr();
                });
            }
        }));
    });

    app.on_login_sso(|| {
        with_ui_now(start_sso);
    });

    // --- accounts / children ---
    app.on_select_account(|i| {
        with_ui_now(|ui| {
            if let Some(account) = store().set_active(i as usize) {
                reset_client();
                enter_main(ui, account);
            }
        });
    });
    app.on_add_account(|| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            app.set_schools(model(vec![]));
            app.set_search_hint(ss(""));
            app.set_screen(Screen::Search);
        });
    });
    app.on_start_demo_parent(|| sign_in(Account::DemoParent));
    app.on_start_demo_teacher(|| sign_in(Account::DemoTeacher));
    app.on_select_child(|i| {
        with_ui_now(|ui| {
            let Some(child) = st(|s| s.children.get(i as usize).cloned()) else {
                return;
            };
            ACTIVE_CHILD.store(child.id, Ordering::Relaxed);
            if let Some(a) = store().load_account() {
                store().set_scope(&format!("{}-{}", a.key(), child.id));
            }
            let handle = client();
            runtime().spawn(async move {
                if let Some(c) = handle.lock().await.as_mut() {
                    c.set_active_student(child.id);
                }
            });
            st(|s| {
                s.loaded.clear();
                s.weeks.clear();
            });
            refresh_profile(ui);
            let app = ui.global::<App>();
            app.set_tab(0);
            show_view("today", true);
            show_view("account", true);
        });
    });

    // --- other timetables ---
    app.on_open_picker(|| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            app.set_picker_query(ss(""));
            app.set_screen(Screen::Picker);
            show_view("picker", false);
            refresh_picker(ui);
        });
    });
    app.on_picker_search(|_| {
        with_ui_now(refresh_picker);
    });
    app.on_reset_element(|| {
        with_ui_now(|ui| {
            if let Ok(mut t) = TARGET.lock() {
                *t = None;
            }
            st(|s| s.viewing = None);
            ui.global::<App>().set_tt_element_name(ss(""));
            load_week(st(|s| s.monday).unwrap_or_else(|| monday_of(today())));
        });
    });

    // --- lesson homework sub-page ---
    app.on_open_lesson_homework(|| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            app.set_lesson_hw_tab(0);
            refresh_lesson_homework(ui);
            app.set_screen(Screen::Lessonhw);
            if st(|s| s.homework.is_none()) {
                crate::show_view("homework", false);
            }
        });
    });
    app.on_select_lesson_hw_tab(|i| {
        with_ui_now(|ui| {
            ui.global::<App>().set_lesson_hw_tab(i);
            refresh_lesson_homework(ui);
        });
    });

    // --- lists ---
    app.on_row_toggled(|kind, action, value| {
        if kind == ListKind::Homework {
            let id = homework_id(action);
            store().set_homework_done(id, value);
            if crate::watch::set_homework_done(store().dir(), id, value) {
                crate::platform::get().refresh_widget();
            }
            with_ui_now(|ui| {
                refresh_homework(ui);
                if let Some(hw) = st(|s| s.homework.clone()) {
                    schedule_reminders(&hw);
                }
            });
        }
    });
    app.on_select_topic_subject(|i| {
        with_ui_now(|ui| {
            ui.global::<App>().set_topic_subject(i);
            refresh_topics(ui);
        });
    });
    app.on_select_freeroom_slot(|i| {
        with_ui_now(|ui| {
            ui.global::<App>().set_freeroom_slot(i);
            fetch_free_rooms(i as usize);
        });
    });

    // --- grade calculator ---
    app.on_open_calc(|| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            let subjects: Vec<slint::SharedString> =
                st(|s| views::marks_by_subject(&s.grades).keys().map(ss).collect());
            app.set_calc_subjects(model(subjects));
            app.set_calc_subject(0);
            st(|s| s.calc_hypo.clear());
            app.set_screen(Screen::Calc);
            refresh_calc(ui);
        });
    });
    app.on_select_calc_subject(|i| {
        with_ui_now(|ui| {
            ui.global::<App>().set_calc_subject(i);
            st(|s| s.calc_hypo.clear());
            refresh_calc(ui);
        });
    });
    app.on_calc_add(|m| {
        st(|s| s.calc_hypo.push(m as f64));
        with_ui_now(refresh_calc);
    });
    app.on_calc_remove(|i| {
        st(|s| {
            if (i as usize) < s.calc_hypo.len() {
                s.calc_hypo.remove(i as usize);
            }
        });
        with_ui_now(refresh_calc);
    });
    app.on_select_calc_scale(|i| {
        if let Some(scale) = views::GradeScale::ALL.get(i as usize) {
            let mut s = store().settings();
            s.grade_scale = Some(*scale);
            store().save_settings(&s);
            st(|s| s.calc_hypo.clear());
        }
        with_ui_now(|ui| {
            refresh_calc(ui);
            // The grades list colours by the same scale.
            let rows = st(|s| views::grades_rows(&s.grades, grade_scale(&s.grades), &tr(ui)));
            ui.global::<App>().set_grades_rows(model(rows));
        });
    });
    app.on_calc_target_changed(|_| {
        with_ui_now(refresh_calc);
    });

    // --- settings / export ---
    app.on_settings_changed(|| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            let s = Settings {
                change_notifications: app.get_set_notifications(),
                sync_minutes: app.get_set_sync_minutes().max(15) as u32,
                homework_reminders: app.get_set_reminders(),
                exam_reminders: app.get_set_exam_reminders(),
                reminder_time: app.get_set_reminder_time().to_string(),
                ..store().settings()
            };
            store().save_settings(&s);
            apply_settings(&s, true);
            if let Some(hw) = st(|s| s.homework.clone()) {
                schedule_reminders(&hw);
            }
            show_view("exams", true);
        });
    });
    app.on_export_calendar(export_calendar);
    app.on_toggle_exam_day(|i| toggle_lead(i, true));
    app.on_toggle_hw_day(|i| toggle_lead(i, false));

    // Background sync follows the saved setting from the start.
    apply_settings(&store().settings(), false);
}

/// Logs out the shared client so the next request logs in with the active account.
fn reset_client() {
    let handle = client();
    runtime().spawn(async move {
        *handle.lock().await = None;
    });
}

/// Handles taps on list rows beyond the Today list. Returns true if handled.
pub fn row_clicked(ui: &AppWindow, kind: ListKind, action: i32) -> bool {
    match kind {
        ListKind::Picker => {
            let Some(e) = st(|s| s.elements.get(action as usize).cloned()) else {
                return true;
            };
            if let Ok(mut t) = TARGET.lock() {
                *t = Some((e.kind, e.id));
            }
            let name = if e.long_name.is_empty() || e.long_name == e.short_name {
                e.short_name.clone()
            } else {
                format!("{} · {}", e.short_name, e.long_name)
            };
            st(|s| s.viewing = Some((e, name.clone())));
            let app = ui.global::<App>();
            app.set_tt_element_name(ss(&name));
            app.set_screen(Screen::Main);
            app.set_tab(1);
            load_week(st(|s| s.monday).unwrap_or_else(|| monday_of(today())));
            true
        }
        ListKind::Messages => {
            if let Some(id) = st(|s| s.inbox_ids.get(action as usize).copied()) {
                open_message(ui, id);
            }
            true
        }
        ListKind::Doc => {
            if let Some(a) = st(|s| s.doc_attachments.get(action as usize).cloned()) {
                open_attachment(ui, a);
            }
            true
        }
        ListKind::Homework => {
            // Outside `st`: `homework_id` reads the state itself (nested borrows panic).
            let id = homework_id(action);
            let att = st(|s| {
                s.homework.as_ref().and_then(|h| {
                    h.homeworks
                        .iter()
                        .find(|x| x.id == id)
                        .and_then(|x| x.attachments.first().cloned())
                })
            });
            if let Some(a) = att {
                open_attachment(ui, a);
            }
            true
        }
        ListKind::Officehours => {
            if let Some(h) = st(|s| s.office_hours.get(action as usize).cloned())
                && !h.email.is_empty()
            {
                platform::get().open_url(&format!("mailto:{}", h.email));
            }
            true
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Profile, accounts, settings
// ---------------------------------------------------------------------------

pub fn refresh_profile(ui: &AppWindow) {
    let tr = tr(ui);
    let app = ui.global::<App>();
    let (accounts, active) = store().accounts();
    let rows: Vec<Row> = accounts
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let mut r = blank_row();
            // The user name tells accounts apart (two may share a school).
            r.title = ss(a.user());
            r.subtitle = ss(a.school_name());
            if i == active {
                r.badge = ss(&tr.active);
                r.tone = Tone::Good;
            }
            r.action = i as i32;
            r
        })
        .collect();
    app.set_account_rows(model(rows));

    // Children of parent accounts.
    let handle = client();
    let children = handle
        .try_lock()
        .ok()
        .and_then(|c| c.as_ref().map(|c| c.students()))
        .unwrap_or_default();
    let current = ACTIVE_CHILD.load(Ordering::Relaxed);
    let child_rows: Vec<Row> = children
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut r = blank_row();
            r.title = ss(&c.name);
            if c.id == current || (current == 0 && i == 0) {
                r.badge = ss(&tr.active);
                r.tone = Tone::Good;
            }
            r.action = i as i32;
            r
        })
        .collect();
    st(|s| s.children = children);
    app.set_child_rows(model(child_rows));
}

pub(crate) fn blank_row() -> Row {
    Row {
        section: Default::default(),
        meta: Default::default(),
        title: Default::default(),
        subtitle: Default::default(),
        body: Default::default(),
        badge: Default::default(),
        tone: Tone::Neutral,
        accent: slint::Color::from_argb_u8(0, 0, 0, 0),
        muted: false,
        action: -1,
        checkable: false,
        checked: false,
    }
}

const EXAM_DAYS: [u32; 5] = [14, 7, 3, 2, 1];
const HW_DAYS: [u32; 2] = [2, 1];

fn lead_label(d: u32, tr: &Tr) -> String {
    match d {
        1 => tr.one_day_before.clone(),
        7 => tr.one_week_before.clone(),
        14 => tr.two_weeks_before.clone(),
        n => Tr::x(&tr.days_before, &n.to_string()),
    }
}

fn load_settings_into_ui(ui: &AppWindow) {
    let s = store().settings();
    let tr = tr(ui);
    let app = ui.global::<App>();
    app.set_exam_day_options(model(
        EXAM_DAYS.iter().map(|d| ss(lead_label(*d, &tr))).collect(),
    ));
    app.set_exam_day_selected(model(
        EXAM_DAYS
            .iter()
            .map(|d| s.exam_reminder_days.contains(d))
            .collect(),
    ));
    app.set_hw_day_options(model(
        HW_DAYS.iter().map(|d| ss(lead_label(*d, &tr))).collect(),
    ));
    app.set_hw_day_selected(model(
        HW_DAYS
            .iter()
            .map(|d| s.homework_reminder_days.contains(d))
            .collect(),
    ));
    app.set_set_notifications(s.change_notifications);
    app.set_set_sync_minutes(s.sync_minutes as i32);
    app.set_set_reminders(s.homework_reminders);
    app.set_set_exam_reminders(s.exam_reminders);
    app.set_set_reminder_time(ss(&s.reminder_time));
}

/// Toggles one reminder lead time and reschedules.
fn toggle_lead(i: i32, exam: bool) {
    let mut s = store().settings();
    let (opts, list): (&[u32], &mut Vec<u32>) = if exam {
        (&EXAM_DAYS, &mut s.exam_reminder_days)
    } else {
        (&HW_DAYS, &mut s.homework_reminder_days)
    };
    let Some(d) = opts.get(i as usize).copied() else {
        return;
    };
    if let Some(pos) = list.iter().position(|x| *x == d) {
        list.remove(pos);
    } else {
        list.push(d);
    }
    store().save_settings(&s);
    with_ui_now(|ui| {
        load_settings_into_ui(ui);
        if let Some(hw) = st(|s| s.homework.clone()) {
            schedule_reminders(&hw);
        }
    });
    show_view("exams", true);
}

fn apply_settings(s: &Settings, ask_permission: bool) {
    let p = platform::get();
    if ask_permission && (s.change_notifications || s.homework_reminders || s.exam_reminders) {
        p.request_notification_permission();
    }
    p.set_background_sync(s.change_notifications, s.sync_minutes);
}

fn reminder_at(day: NaiveDate, time: &str) -> Option<i64> {
    let t = NaiveTime::parse_from_str(time, "%H:%M").unwrap_or(NaiveTime::from_hms_opt(18, 0, 0)?);
    Local
        .from_local_datetime(&day.and_time(t))
        .single()
        .map(|d| d.timestamp())
}

/// Notification ids: homework 1xxxxxxx, exams 2xxxxxxx (fits Android's int ids).
fn notif_id(kind: i64, id: i64, slot: i64) -> i64 {
    kind * 100_000_000 + (id.rem_euclid(10_000_000)) * 10 + slot
}

/// Homework reminders N days before the due date (at the reminder time), for open
/// homework. Slots: one per possible lead time, so toggling a lead time cancels it.
pub fn schedule_reminders(hw: &HomeworkData) {
    let s = store().settings();
    let done = store().homework_done();
    let p = platform::get();
    let now = Local::now().timestamp();
    let tr = with_ui_now(tr);
    for h in &hw.homeworks {
        let open = !h.completed && !done.contains(&h.id);
        for (slot, days) in HW_DAYS.iter().enumerate() {
            let id = notif_id(1, h.id, slot as i64);
            let at = h
                .due_date
                .checked_sub_days(Days::new(*days as u64))
                .and_then(|d| reminder_at(d, &s.reminder_time));
            let wanted = s.homework_reminders && open && s.homework_reminder_days.contains(days);
            match (wanted, at, &tr) {
                (true, Some(at), Some(tr)) if at > now => {
                    let subject = hw.subject_of(h).unwrap_or_default();
                    let title = if *days == 1 {
                        Tr::x(&tr.hw_reminder_title, subject)
                    } else {
                        Tr::x(&tr.hw_due_in_days, subject).replace("%n", &days.to_string())
                    };
                    p.schedule_notification(id, at, &title, h.text.trim());
                }
                _ => p.cancel_notification(id),
            }
        }
    }
}

/// Exam reminders at the configured lead times (default: 1 week, 3 days, 1 day).
pub fn schedule_exam_reminders(exams: &[Exam]) {
    let s = store().settings();
    let p = platform::get();
    let now = Local::now().timestamp();
    let tr = with_ui_now(tr);
    for e in exams {
        let key = if e.id != 0 {
            e.id
        } else {
            e.exam_date.num_days_from_ce() as i64 * 100
                + e.start_time.num_seconds_from_midnight() as i64 / 600
        };
        for (slot, days) in EXAM_DAYS.iter().enumerate() {
            let id = notif_id(2, key, slot as i64);
            let at = e
                .exam_date
                .checked_sub_days(Days::new(*days as u64))
                .and_then(|d| reminder_at(d, &s.reminder_time));
            let wanted = s.exam_reminders && s.exam_reminder_days.contains(days);
            match (wanted, at, &tr) {
                (true, Some(at), Some(tr)) if at > now => {
                    let what = exam_title(e);
                    let title = if *days == 1 {
                        Tr::x(&tr.exam_tomorrow, &what)
                    } else {
                        Tr::x(&tr.exam_in_days, &what).replace("%n", &days.to_string())
                    };
                    let body = format!(
                        "{} {} · {}",
                        tr.date(e.exam_date),
                        views::hm(e.start_time),
                        e.rooms.join(", ")
                    );
                    let body = if e.text.trim().is_empty() {
                        body
                    } else {
                        format!("{body}\n{}", e.text.trim())
                    };
                    p.schedule_notification(id, at, &title, body.trim_end_matches([' ', '·']));
                }
                _ => p.cancel_notification(id),
            }
        }
    }
}

/// "G Klassenarbeit" rather than "G G Klassenarbeit" when the name repeats the subject.
pub fn exam_title(e: &Exam) -> String {
    let name = e.name.trim();
    if name.is_empty() {
        e.subject.clone()
    } else if name.starts_with(e.subject.as_str()) {
        name.to_string()
    } else {
        format!("{} {}", e.subject, name)
    }
}

// ---------------------------------------------------------------------------
// Homework checklist
// ---------------------------------------------------------------------------

/// Rows of the lesson homework sub-page for the selected chip.
pub fn refresh_lesson_homework(ui: &AppWindow) {
    let app = ui.global::<App>();
    let tr = tr(ui);
    let done = store().homework_done();
    let (lesson, hw) = st(|s| (s.lesson.clone(), s.homework.clone()));
    let Some((entry, detail)) = lesson else {
        return;
    };
    let (rows, loading) = if app.get_lesson_hw_tab() == 0 {
        (
            views::lesson_homework_rows(detail.as_ref(), &done, &tr),
            detail.is_none(),
        )
    } else {
        match &hw {
            Some(hw) => (
                views::pending_homework_rows(
                    hw,
                    &views::subject_short(&entry),
                    &done,
                    today(),
                    &tr,
                ),
                false,
            ),
            None => (Vec::new(), true),
        }
    };
    app.set_lesson_hw_rows(model(rows));
    app.set_lesson_hw_state(ListState {
        loading,
        error: ss(""),
        note: ss(""),
    });
}

/// Rows carry ids in Slint's 32-bit `int`, but homework ids are 64-bit: map a row's
/// action back to the full id of a known homework (homework list or open lesson).
fn homework_id(action: i32) -> i64 {
    st(|s| {
        let list = s
            .homework
            .iter()
            .flat_map(|h| h.homeworks.iter().map(|x| x.id));
        let lesson = s
            .lesson
            .iter()
            .filter_map(|(_, d)| d.as_ref())
            .flat_map(|d| d.calendar_entries.iter())
            .flat_map(|c| {
                c.homeworks
                    .iter()
                    .chain(c.homeworks_given.iter())
                    .map(|x| x.id)
            });
        list.chain(lesson).find(|id| *id as i32 == action)
    })
    .unwrap_or(action as i64)
}

pub fn refresh_homework(ui: &AppWindow) {
    refresh_lesson_homework(ui);
    let Some(hw) = st(|s| s.homework.clone()) else {
        return;
    };
    let done = store().homework_done();
    let rows = views::homework_rows(&hw, &done, today(), &tr(ui));
    ui.global::<App>().set_homework_rows(model(rows));
}

// ---------------------------------------------------------------------------
// Lehrstoff history
// ---------------------------------------------------------------------------

pub fn load_topics() {
    let (start, _) = school_year();
    let t = today();
    load!(
        Vec<untis_core::LessonTopic>,
        "topics".into(),
        set_topics_state,
        |c| c.lesson_topics(start, t),
        |ui: &AppWindow, d: &Vec<untis_core::LessonTopic>| {
            st(|s| s.topics = d.clone());
            let tr = tr(ui);
            let mut subjects = vec![ss(&tr.all_subjects)];
            subjects.extend(views::topic_subjects(d).iter().map(ss));
            let app = ui.global::<App>();
            if app.get_topic_subject() as usize >= subjects.len() {
                app.set_topic_subject(0);
            }
            app.set_topic_subjects(model(subjects));
            refresh_topics(ui);
        }
    );
}

fn refresh_topics(ui: &AppWindow) {
    let app = ui.global::<App>();
    let i = app.get_topic_subject();
    let filter = if i > 0 {
        app.get_topic_subjects()
            .row_data(i as usize)
            .map(|s| s.to_string())
    } else {
        None
    };
    let rows = st(|s| views::topics_rows(&s.topics, filter.as_deref(), &tr(ui)));
    app.set_topics_rows(model(rows));
}

// ---------------------------------------------------------------------------
// Office hours, school calendar
// ---------------------------------------------------------------------------

pub fn load_office_hours() {
    let t = today();
    load!(
        Vec<untis_core::OfficeHour>,
        "officehours".into(),
        set_officehours_state,
        |c| c.office_hours(t),
        |ui: &AppWindow, d: &Vec<untis_core::OfficeHour>| {
            // Rows are sorted by teacher; keep the same order for tap lookups.
            let mut sorted = d.clone();
            sorted.sort_by(|a, b| {
                a.teacher
                    .cmp(&b.teacher)
                    .then(a.weekday.cmp(&b.weekday))
                    .then(a.start.cmp(&b.start))
            });
            st(|s| s.office_hours = sorted.clone());
            let rows = views::officehours_rows(&sorted, &tr(ui));
            ui.global::<App>().set_officehours_rows(model(rows));
        }
    );
}

pub fn load_schoolcal() {
    with_ui_now(|ui| {
        let app = ui.global::<App>();
        match st(|s| s.app_data.clone()) {
            Some(a) => {
                app.set_schoolcal_rows(model(views::schoolcal_rows(&a, today(), &tr(ui))));
                app.set_schoolcal_state(list_state(false, "", ""));
            }
            None => {
                app.set_schoolcal_state(list_state(true, "", ""));
                show_view("account", true);
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Free rooms
// ---------------------------------------------------------------------------

pub fn load_free_rooms() {
    with_ui_now(|ui| {
        let tr = tr(ui);
        let now = app_now().naive_local();
        let t = now.date();
        let wd = t.weekday().num_days_from_sunday() as i64 + 1;
        let units = st(|s| {
            s.timegrid
                .iter()
                .find(|g| g.day == wd)
                .or(s.timegrid.iter().find(|g| g.day == 2))
                .map(|g| g.time_units.clone())
                .unwrap_or_default()
        });
        let mut slots = Vec::new();
        let mut labels = Vec::new();
        // "Now": the current period, or the rest of the hour.
        let cur = units
            .iter()
            .find(|u| u.start_time <= now.time() && now.time() < u.end_time);
        let (s0, e0) = match cur {
            Some(u) => (now, t.and_time(u.end_time)),
            None => (now, now + chrono::Duration::minutes(45)),
        };
        slots.push((s0, e0));
        labels.push(ss(&tr.now_slot));
        for u in &units {
            if t.and_time(u.end_time) <= now {
                continue;
            }
            slots.push((t.and_time(u.start_time), t.and_time(u.end_time)));
            labels.push(ss(format!(
                "{} · {}",
                Tr::x(&tr.period_n, &u.name),
                views::hm(u.start_time)
            )));
        }
        st(|s| s.freeroom_slots = slots);
        let app = ui.global::<App>();
        app.set_freeroom_slots(model(labels));
        app.set_freeroom_slot(0);
    });
    fetch_free_rooms(0);
}

fn fetch_free_rooms(slot: usize) {
    let Some((start, end)) = st(|s| s.freeroom_slots.get(slot).copied()) else {
        return;
    };
    with_ui_now(|ui| {
        ui.global::<App>()
            .set_freerooms_state(list_state(true, "", ""))
    });
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => c.free_rooms(start, end).await,
            Err(e) => Err(e),
        };
        drop(guard);
        on_ui(move |ui| {
            let tr = tr(ui);
            let app = ui.global::<App>();
            if app.get_freeroom_slot() as usize != slot {
                return;
            }
            match result {
                Ok(rooms) => {
                    app.set_freerooms_rows(model(views::freeroom_rows(&rooms, &tr)));
                    app.set_freerooms_state(list_state(false, "", ""));
                }
                Err(e) => {
                    app.set_freerooms_rows(model(vec![]));
                    app.set_freerooms_state(list_state(false, &unsupported_text(&e, &tr), ""));
                }
            }
        });
    });
}

fn unsupported_text(e: &Error, tr: &Tr) -> String {
    match e {
        Error::Unsupported => tr.not_available.clone(),
        other => error_text(other, tr),
    }
}

// ---------------------------------------------------------------------------
// Timetable picker
// ---------------------------------------------------------------------------

pub fn load_picker() {
    load!(
        Vec<untis_core::TimetableElement>,
        "elements".into(),
        set_picker_state,
        |c| c.timetable_elements(),
        |ui: &AppWindow, d: &Vec<untis_core::TimetableElement>| {
            st(|s| s.elements = d.clone());
            refresh_picker(ui);
        }
    );
}

fn refresh_picker(ui: &AppWindow) {
    let app = ui.global::<App>();
    let q = app.get_picker_query().to_string();
    let rows = st(|s| views::picker_rows(&s.elements, &q, &tr(ui)));
    app.set_picker_rows(model(rows));
}

// ---------------------------------------------------------------------------
// Messages and attachments
// ---------------------------------------------------------------------------

fn open_message(ui: &AppWindow, id: i64) {
    let app = ui.global::<App>();
    app.set_doc_title(ss(""));
    app.set_doc_meta(ss(""));
    app.set_doc_body(ss(""));
    app.set_doc_rows(model(vec![]));
    app.set_doc_error(ss(""));
    app.set_doc_can_reply(false);
    app.set_doc_loading(true);
    app.set_screen(Screen::Doc);
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => c.message(id).await,
            Err(e) => Err(e),
        };
        drop(guard);
        on_ui(move |ui| {
            let tr = tr(ui);
            let app = ui.global::<App>();
            app.set_doc_loading(false);
            match result {
                Ok(m) => {
                    app.set_doc_title(ss(&m.subject));
                    app.set_doc_can_reply(m.reply_allowed);
                    st(|s| s.doc_message = Some((m.id, m.subject.clone())));
                    let meta = [
                        m.sender
                            .as_ref()
                            .map(|s| Tr::x(&tr.from, &s.display_name))
                            .unwrap_or_default(),
                        m.sent
                            .map(|d| format!("{} · {}", tr.date(d.date()), views::hm(d.time())))
                            .unwrap_or_default(),
                    ]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                    app.set_doc_meta(ss(meta));
                    app.set_doc_body(ss(views::strip_html(&m.body)));
                    let rows: Vec<Row> = m
                        .attachments
                        .iter()
                        .enumerate()
                        .map(|(i, a)| {
                            let mut r = blank_row();
                            r.title = ss(&a.name);
                            r.meta = ss(&tr.attachment);
                            r.action = i as i32;
                            r
                        })
                        .collect();
                    st(|s| s.doc_attachments = m.attachments.clone());
                    app.set_doc_rows(model(rows));
                }
                Err(e) => app.set_doc_error(ss(unsupported_text(&e, &tr))),
            }
        });
    });
}

fn mime_for(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "txt" => "text/plain",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

fn open_attachment(ui: &AppWindow, a: Attachment) {
    let tr = tr(ui);
    ui.global::<App>().set_doc_error(ss(&tr.downloading));
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => c.download(&a).await,
            Err(e) => Err(e),
        };
        drop(guard);
        let saved = result.map(|bytes| {
            let safe: String = a
                .name
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || ".-_ ".contains(c) {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let dir = platform::get().export_dir();
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join(if safe.is_empty() {
                "attachment".to_string()
            } else {
                safe
            });
            std::fs::write(&path, bytes).map(|_| path)
        });
        on_ui(move |ui| {
            let tr = super::tr(ui);
            let app = ui.global::<App>();
            match saved {
                Ok(Ok(path)) => {
                    app.set_doc_error(ss(""));
                    platform::get().open_file(&path, mime_for(&a.name));
                }
                Ok(Err(e)) => app.set_doc_error(ss(e.to_string())),
                Err(e) => app.set_doc_error(ss(unsupported_text(&e, &tr))),
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Grade calculator
// ---------------------------------------------------------------------------

/// The grading scale for these grades: the one picked in the calculator, else a guess
/// from the marks and the app's language.
pub fn grade_scale(grades: &[GradeEntry]) -> views::GradeScale {
    store().settings().grade_scale.unwrap_or_else(|| {
        let marks: Vec<f64> = grades
            .iter()
            .filter_map(|g| g.grade.mark.as_ref())
            .map(|m| m.mark_display_value)
            .filter(|v| *v > 0.0)
            .collect();
        views::GradeScale::guess(&marks, crate::locale::current())
    })
}

fn refresh_calc(ui: &AppWindow) {
    let tr = tr(ui);
    let app = ui.global::<App>();
    let scale = st(|s| grade_scale(&s.grades));
    app.set_calc_scales(model(views::GradeScale::ALL.iter().map(|s| ss(s.label())).collect()));
    app.set_calc_scale(
        views::GradeScale::ALL.iter().position(|s| *s == scale).unwrap_or(0) as i32,
    );
    let buttons = scale.buttons();
    app.set_calc_buttons(model(buttons.iter().map(|b| ss(format!("{b}"))).collect()));
    app.set_calc_button_values(model(buttons.iter().map(|b| *b as f32).collect()));
    // A target in the middle of the good range as the example ("2,0" on 1–6).
    let (best, worst) = scale.ends();
    app.set_calc_target_hint(ss(tr.number(((best + (worst - best) * 0.2) * 2.0).round() / 2.0)));
    let idx = app.get_calc_subject().max(0) as usize;
    let (marks, hypo) = st(|s| {
        let by = views::marks_by_subject(&s.grades);
        let marks = by.values().nth(idx).cloned().unwrap_or_default();
        (marks, s.calc_hypo.clone())
    });
    let target = app
        .get_calc_target()
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok();
    let pairs: Vec<(f64, f64)> = marks.iter().map(|(m, w, _, _)| (*m, *w)).collect();
    let r = views::calc(&pairs, &hypo, target);
    app.set_calc_average(ss(r
        .average
        .map(|a| tr.number(a))
        .unwrap_or_else(|| "–".into())));
    app.set_calc_needed(ss(match (target, r.needed) {
        // Needing better than the best mark is out of reach; if even the worst mark
        // keeps the target, it's already reached.
        (Some(_), Some(n)) if scale.better(n, best) => tr.target_unreachable.clone(),
        (Some(_), Some(n)) if scale.better(worst, n) || n == worst => tr.target_reached.clone(),
        (Some(_), Some(n)) => Tr::x(&tr.needed_mark, &tr.number(n)),
        _ => String::new(),
    }));
    app.set_calc_hypo(model(
        hypo.iter()
            .map(|h| ss(format!("{h} ({})", tr.possible)))
            .collect(),
    ));
    let rows: Vec<Row> = if marks.is_empty() {
        let mut r = blank_row();
        r.title = ss(&tr.no_marks);
        r.muted = true;
        vec![r]
    } else {
        marks
            .iter()
            .map(|(v, _, label, date)| {
                let (mark, name) = label.split_once('|').unwrap_or((label, ""));
                let mut r = blank_row();
                r.title = ss(if name.is_empty() { mark } else { name });
                r.meta = ss(tr.date(*date));
                r.badge = ss(if mark.is_empty() {
                    tr.number(*v)
                } else {
                    mark.to_string()
                });
                r.tone = scale.tone(*v);
                r
            })
            .collect()
    };
    app.set_calc_rows(model(rows));
}

// ---------------------------------------------------------------------------
// Calendar export
// ---------------------------------------------------------------------------

fn export_calendar() {
    let school = st(|s| {
        s.account
            .as_ref()
            .map(|a| a.school_name().to_string())
            .unwrap_or_default()
    });
    with_ui_now(|ui| ui.global::<App>().set_export_status(ss("…")));
    let start = monday_of(today());
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = async {
            let c: &mut Client = ensure(&mut guard).await?;
            let (kind, id) = own_element(c);
            let mut entries = Vec::new();
            for w in 0..8u64 {
                let m = start + Days::new(7 * w);
                let tt = c.timetable(kind, id, m, m + Days::new(6)).await?;
                entries.extend(tt.days.into_iter().flat_map(|d| d.grid_entries));
            }
            let exams = c
                .exams(start, start + Days::new(120))
                .await
                .unwrap_or_default();
            Ok::<_, Error>((entries, exams))
        }
        .await;
        drop(guard);
        let file = result.map(|(entries, exams)| {
            let text = views::ics(&entries, &exams, &school);
            let dir = platform::get().export_dir();
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join("stundo.ics");
            let n = entries.len() + exams.len();
            std::fs::write(&path, text).map(|_| (path, n))
        });
        on_ui(move |ui| {
            let tr = tr(ui);
            let app = ui.global::<App>();
            match file {
                Ok(Ok((path, n))) => {
                    app.set_export_status(ss(Tr::x(&tr.export_done, &n.to_string())));
                    platform::get().share_file(&path, "text/calendar", "Stundo");
                }
                _ => app.set_export_status(ss(&tr.export_failed)),
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Sign in with Microsoft 365
// ---------------------------------------------------------------------------

/// Checks in the background whether the chosen school offers Microsoft 365 sign-in.
pub fn detect_sso(ui: &AppWindow, school: &SchoolInfo) {
    let app = ui.global::<App>();
    app.set_sso_available(false);
    app.set_sso_hide_password(false);
    app.set_sso_hint(ss(""));
    st(|s| s.sso = None);
    let (server, name) = (school.server.clone(), school.login_name.clone());
    runtime().spawn(async move {
        let info = untis_core::sso_info(&server, &name).await;
        if let Err(e) = &info {
            log::info!("SSO detection failed: {e}");
        }
        on_ui(move |ui| {
            let Ok(info) = info else { return };
            // Still the same school?
            if st(|s| s.chosen.as_ref().map(|c| c.login_name.clone())) != Some(name) {
                return;
            }
            log::info!(
                "SSO: office365={} hide_password={}",
                info.office365,
                info.hide_password_login
            );
            let app = ui.global::<App>();
            app.set_sso_available(info.office365);
            app.set_sso_hide_password(info.office365 && info.hide_password_login);
            st(|s| s.sso = Some(info));
        });
    });
}

fn start_sso(ui: &AppWindow) {
    let app = ui.global::<App>();
    let Some((school, info)) = st(|s| Some((s.chosen.clone()?, s.sso.clone()?))) else {
        return;
    };
    let start = untis_core::SsoInfo::school_url(&school.server, &school.login_name);
    let prefix = format!("https://{}/WebUntis/", school.server);
    let login = serde_json::to_string(&info.login_url(&school.server)).unwrap_or_default();
    let mut script = platform::SSO_SCRIPT.replace("__LOGIN__", &login);
    if cfg!(feature = "demo") && dev_setting("STUNDO_SSO_FAKE", "debug.stundo.sso_fake").is_some() {
        // Developer hook: answer at once with a fake link, to test the bridge and the
        // QR login path without a Microsoft account.
        log::info!("SSO: developer fake result enabled");
        script = script.replace(
            "/*FAKE*/",
            "send('ok:untis://setschool?url=invalid.example&school=fake&user=fake&key=JBSWY3DPEHPK3PXP'); return;",
        );
    }
    app.set_login_error(ss(""));
    app.set_sso_hint(ss(""));
    let school_name = school.display_name.clone();
    let started = platform::get().sso_login(
        start,
        prefix,
        script,
        Box::new(move |result| {
            log::info!(
                "SSO result: {}",
                match &result {
                    Ok(_) => "credentials",
                    Err(e) => e.as_str(),
                }
            );
            on_ui(move |ui| finish_sso(ui, result, school_name));
        }),
    );
    if started {
        app.set_login_busy(true);
    } else {
        app.set_sso_hint(ss(&tr(ui).sso_unsupported));
    }
}

fn finish_sso(ui: &AppWindow, result: Result<String, String>, school_name: String) {
    let app = ui.global::<App>();
    let tr = tr(ui);
    let error = match result {
        Ok(link) => match QrLogin::parse(&link) {
            Ok(q) => {
                sign_in(Account::Secret {
                    server: q.server,
                    school_name,
                    school: q.school,
                    user: q.user,
                    secret: q.secret,
                });
                return;
            }
            Err(_) => tr.invalid_qr,
        },
        Err(code) => match code.as_str() {
            "cancelled" => String::new(),
            "access-disabled" => tr.sso_access_disabled,
            _ => tr.network_error,
        },
    };
    app.set_login_busy(false);
    app.set_login_error(ss(error));
}

/// Developer builds only, for checking the sign-in on devices without typing:
/// `STUNDO_SSO_TEST=<server>|<school login name>` opens that school's login page;
/// `STUNDO_SSO_TEST_OPEN=1` then taps "Sign in with Microsoft 365" once detection is in.
pub fn sso_test(ui: &AppWindow) -> bool {
    if !cfg!(feature = "demo") {
        return false;
    }
    let Some(v) = dev_setting("STUNDO_SSO_TEST", "debug.stundo.sso_test") else {
        return false;
    };
    let Some((server, school)) = v.split_once('|') else {
        return false;
    };
    let info = SchoolInfo {
        server: server.into(),
        login_name: school.into(),
        display_name: school.into(),
        address: server.into(),
        school_id: 0,
    };
    let app = ui.global::<App>();
    app.set_chosen_school(ss(school));
    app.set_chosen_address(ss(server));
    app.set_screen(Screen::Login);
    detect_sso(ui, &info);
    st(|s| s.chosen = Some(info));
    if dev_setting("STUNDO_SSO_TEST_OPEN", "debug.stundo.sso_test_open").is_some() {
        let weak = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_secs(4), move || {
            if let Some(ui) = weak.upgrade() {
                ui.global::<App>().invoke_login_sso();
            }
        });
    }
    true
}

// ---------------------------------------------------------------------------
// Store screenshots (developer builds only)
// ---------------------------------------------------------------------------

/// Reads a developer setting from the environment (desktop, iOS Simulator via
/// `SIMCTL_CHILD_…`) or, on Android, from a `debug.*` system property (`adb shell setprop`).
pub fn dev_setting(env: &str, prop: &str) -> Option<String> {
    if let Ok(v) = std::env::var(env)
        && !v.is_empty()
    {
        return Some(v);
    }
    #[cfg(target_os = "android")]
    {
        let out = std::process::Command::new("getprop")
            .arg(prop)
            .output()
            .ok()?;
        let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !v.is_empty() {
            return Some(v);
        }
    }
    let _ = prop;
    None
}

/// `STUNDO_SCREEN=home|week|day|lesson|homework|classreg|grades|calc|settings|exams`:
/// opens the demo account on that screen, for reproducible store screenshots. Only in
/// builds with the `demo` feature. Returns true if it took over start-up.
pub fn screenshot_mode(ui: &AppWindow) -> bool {
    if !cfg!(feature = "demo") {
        return false;
    }
    let Some(screen) = dev_setting("STUNDO_SCREEN", "debug.stundo.screen") else {
        return false;
    };
    // Desktop: `STUNDO_SIZE=1366x1024` (logical pixels) to capture tablet layouts.
    if let Some((w, h)) = dev_setting("STUNDO_SIZE", "debug.stundo.size")
        .and_then(|v| {
            v.split_once('x')
                .map(|(w, h)| (w.parse::<f32>(), h.parse::<f32>()))
        })
        .and_then(|(w, h)| Some((w.ok()?, h.ok()?)))
    {
        ui.window().set_size(slint::LogicalSize::new(w, h));
    }
    // `STUNDO_DEMO=teacher|parent` picks the demo account (default: student).
    let account = match dev_setting("STUNDO_DEMO", "debug.stundo.demo").as_deref() {
        Some("teacher") => Account::DemoTeacher,
        Some("parent") => Account::DemoParent,
        _ => Account::Demo,
    };
    store().save_account(&account);
    enter_main(ui, account);
    let weak = ui.as_weak();
    // Give the demo data a moment to load, then navigate.
    slint::Timer::single_shot(std::time::Duration::from_millis(1200), move || {
        let Some(ui) = weak.upgrade() else { return };
        let app = ui.global::<App>();
        match screen.as_str() {
            "week" => app.invoke_select_tab(1),
            "day" | "lesson" | "register" | "register-lesson" | "register-entries" | "register-grades" | "register-absence" => {
                app.invoke_select_tab(1);
                let t = app.get_today_index().max(0);
                app.set_sel_day(t);
                app.set_day_mode(screen == "day");
            }
            "homework" => app.invoke_open_list(ListKind::Homework),
            "classreg" => app.invoke_open_list(ListKind::Classreg),
            "exams" => app.invoke_open_list(ListKind::Exams),
            "grades" => app.invoke_open_list(ListKind::Grades),
            "topics" => app.invoke_open_list(ListKind::Topics),
            "calc" => {
                app.invoke_open_list(ListKind::Grades);
            }
            "excuses" => app.invoke_open_excuses(),
            "class-entries" => {
                app.invoke_open_excuses();
                app.set_excuses_tab(1);
            }
            "settings" => {
                app.set_set_notifications(true);
                app.set_set_reminders(true);
                app.set_set_exam_reminders(true);
                app.set_screen(Screen::Settings);
            }
            _ => {}
        }
        // Second step once lists/weeks are in.
        let weak = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(1500), move || {
            let Some(ui) = weak.upgrade() else { return };
            let app = ui.global::<App>();
            match screen.as_str() {
                "register" | "register-lesson" | "register-entries" | "register-grades" | "register-absence" => {
                    // A lesson of this week that has begun (attendance can be taken).
                    let now = app_now().naive_local();
                    let key = st(|s| {
                        s.week_entries
                            .iter()
                            .enumerate()
                            .filter(|(_, e)| e.duration.as_ref().is_some_and(|d| d.start <= now))
                            .map(|(i, _)| i as i32)
                            .last()
                    });
                    if let Some(k) = key {
                        app.invoke_open_lesson(k);
                        let weak = ui.as_weak();
                        slint::Timer::single_shot(std::time::Duration::from_millis(800), move || {
                            if let Some(ui) = weak.upgrade() {
                                let app = ui.global::<App>();
                                app.invoke_open_register();
                                app.set_reg_tab(match screen.as_str() {
                                    "register-lesson" => 1,
                                    "register-entries" => 2,
                                    "register-grades" => 3,
                                    _ => 0,
                                });
                                // The absence editor of the first absent or late student.
                                if screen == "register-absence" {
                                    let weak = ui.as_weak();
                                    slint::Timer::single_shot(std::time::Duration::from_millis(1500), move || {
                                        let Some(ui) = weak.upgrade() else { return };
                                        let i = st(|s| {
                                            let r = s.register.as_ref()?;
                                            r.students.iter().position(|x| r.absences_of(x.id).next().is_some())
                                        });
                                        if let Some(i) = i {
                                            ui.global::<App>().invoke_reg_student_clicked(i as i32);
                                        }
                                    });
                                }
                                // Grades: show the mark picker of one student.
                                if screen == "register-grades" {
                                    let weak = ui.as_weak();
                                    slint::Timer::single_shot(std::time::Duration::from_millis(1500), move || {
                                        if let Some(ui) = weak.upgrade() {
                                            ui.global::<App>().invoke_reg_grade_student_clicked(1);
                                        }
                                    });
                                }
                            }
                        });
                    }
                }
                "lesson" => {
                    // A lesson today with a topic, preferably one that already started.
                    let t = app.get_today_index();
                    let key = st(|s| {
                        s.week_entries
                            .iter()
                            .enumerate()
                            .filter(|(_, e)| {
                                e.duration.as_ref().is_some_and(|d| {
                                    (d.start.date() - s.monday.unwrap_or(d.start.date())).num_days()
                                        == t as i64
                                })
                            })
                            .map(|(i, _)| i as i32)
                            .next()
                    });
                    if let Some(k) = key {
                        app.invoke_open_lesson(k);
                    }
                }
                "calc" => {
                    app.invoke_open_calc();
                    app.invoke_calc_add(2.0);
                    app.set_calc_target("2,5".into());
                    app.invoke_calc_target_changed("2,5".into());
                }
                _ => {}
            }
        });
    });
    true
}
