//! Class register of a lesson for teachers: attendance (present / absent / late on each
//! student's row), Lehrstoff, homework given in the lesson and Klassenbuch entries.
//!
//! Every change goes to the server (or the demo) right away and the register is
//! reloaded afterwards, so the page always shows what the server stored.

use super::*;
use crate::offline::{self, Op};
use untis_core::teacher::{AbsenceEdit, EventDraft, LessonHomework, LessonRegister, TeacherData, ymd};
use untis_core::teacher_web::{ExamWizard, GradeDraft, TeacherExam};

/// The lesson (Unterricht) id of the open lesson, from its detail.
fn lesson_id() -> Option<i64> {
    st(|s| {
        let (_, detail) = s.lesson.as_ref()?;
        let l = detail.as_ref()?.calendar_entries.first()?.lesson.as_ref()?.lesson_id;
        (l > 0).then_some(l)
    })
}

/// What a student's row shows; the order of the row's choices.
#[derive(Clone, Copy, PartialEq)]
enum Attendance {
    Present = 0,
    Absent = 1,
    Late = 2,
}

/// The line under a student's name: how late / why absent, exemptions, activities.
fn student_note(reg: &LessonRegister, student: i64, a: Attendance, lesson_end: chrono::NaiveDateTime, tr: &Tr) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(x) = reg.absences_of(student).last() {
        match (a, x.start(), x.end()) {
            (Attendance::Late, Some(s), Some(e)) => parts.push(Tr::x(&tr.reg_late_by, &(e - s).num_minutes().to_string())),
            (Attendance::Absent, _, Some(e)) if e > lesson_end => parts.push(Tr::x(&tr.reg_until, &views::hm(e.time()))),
            _ => {}
        }
        if a == Attendance::Absent && !x.absence_reason.is_empty() {
            parts.push(x.absence_reason.clone());
        }
        if !x.text.is_empty() {
            parts.push(x.text.clone());
        }
    }
    for x in reg.exemptions.iter().filter(|x| x.student_id == student) {
        let why = [x.exemption_reason.as_str(), x.text.as_str()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(": ");
        parts.push(if why.is_empty() { tr.reg_exempt.to_string() } else { format!("{} ({why})", tr.reg_exempt) });
    }
    for x in reg.away.iter().filter(|x| x.student_id == student) {
        parts.push(if x.activity_type == "EXAM" { tr.reg_away_exam.to_string() } else { tr.reg_away_activity.to_string() });
    }
    parts.join(" · ")
}

/// Where an absence marked "until end of day" ends: the school's custom end time, else
/// the last lesson of that weekday in the time grid, else the lesson's end.
fn day_end(date: chrono::NaiveDate, lesson_end: chrono::NaiveDateTime) -> chrono::NaiveDateTime {
    let custom = st(|s| s.teacher_data.as_ref().map(|t| t.custom_absence_end.clone())).unwrap_or_default();
    if let Ok(t) = chrono::NaiveTime::parse_from_str(&custom, "%H:%M") {
        return date.and_time(t).max(lesson_end);
    }
    let weekday = date.weekday().number_from_sunday() as i64;
    st(|s| {
        s.timegrid
            .iter()
            .find(|d| d.day == weekday)
            .and_then(|d| d.time_units.iter().map(|u| u.end_time).max())
    })
    .map(|t| date.and_time(t).max(lesson_end))
    .unwrap_or(lesson_end)
}

/// Minutes a late student can be marked with, within the lesson.
const LATE_MINUTES: [i64; 6] = [5, 10, 15, 20, 30, 45];

/// A row with its choices (see `PickRow` in types.slint).
fn pick_row(title: String, choices: &[String], tones: &[Tone], selected: i32, index: usize) -> PickRow {
    PickRow {
        title: ss(title),
        choices: model(choices.iter().map(ss).collect()),
        tones: model(tones.to_vec()),
        selected,
        index: index as i32,
        open: true,
        enabled: true,
        ..Default::default()
    }
}

/// Shows a picked choice right away; the reload after the change confirms it.
fn show_picked(rows: slint::ModelRc<PickRow>, index: i32, choice: i32) {
    use slint::Model;
    for r in 0..rows.row_count() {
        if let Some(mut row) = rows.row_data(r)
            && row.index == index
        {
            row.selected = choice;
            rows.set_row_data(r, row);
        }
    }
}

/// The lesson the detail page shows: (period ids, start, end).
fn lesson() -> Option<(Vec<i64>, chrono::NaiveDateTime, chrono::NaiveDateTime)> {
    st(|s| {
        let (entry, _) = s.lesson.as_ref()?;
        let d = entry.duration.as_ref()?;
        (!entry.ids.is_empty()).then(|| (entry.ids.clone(), d.start, d.end))
    })
}

fn attendance(reg: &LessonRegister, td: Option<&TeacherData>, student: i64, lesson_end: chrono::NaiveDateTime) -> (Attendance, Vec<i64>) {
    let mut status = Attendance::Present;
    let mut ids = Vec::new();
    for a in reg.absences_of(student) {
        ids.push(a.id);
        let late_reason = td.is_some_and(|t| t.default_lateness_reason_id != 0 && a.absence_reason_id == t.default_lateness_reason_id);
        // Late: the lateness reason, or an absence that ends before the lesson does.
        let short = a.end().is_some_and(|e| e + chrono::Duration::minutes(5) < lesson_end);
        status = if late_reason || short { Attendance::Late } else { Attendance::Absent };
    }
    (status, ids)
}

/// Fills the page from the stored register.
fn refresh(ui: &AppWindow) {
    let tr = tr(ui);
    let app = ui.global::<App>();
    let Some((_, _, end)) = lesson() else { return };
    let (reg, td) = st(|s| (s.register.clone(), s.teacher_data.clone()));
    let Some(reg) = reg else { return };
    let choices = [tr.reg_present.to_string(), tr.reg_absent.to_string(), tr.reg_late.to_string()];
    let tones = [Tone::Good, Tone::Bad, Tone::Warn];
    let can = reg.can(untis_core::teacher::right::WRITE_ABSENCES);
    let can_events = reg.can(untis_core::teacher::right::WRITE_EVENTS);
    let statuses: Vec<Attendance> = reg.students.iter().map(|s| attendance(&reg, td.as_ref(), s.id, end).0).collect();
    let missing = statuses.iter().filter(|a| **a != Attendance::Present).count();
    let filter = app.get_reg_filter();
    let students: Vec<PickRow> = reg
        .students
        .iter()
        .zip(&statuses)
        .enumerate()
        .filter(|(_, (_, a))| match filter {
            1 => **a != Attendance::Present,
            2 => **a == Attendance::Present,
            _ => true,
        })
        .map(|(i, (s, a))| {
            let mut r = pick_row(format!("{}, {}", s.last_name, s.first_name), &choices, &tones, *a as i32, i);
            r.subtitle = ss(student_note(&reg, s.id, *a, end, &tr));
            r.enabled = can;
            if can_events {
                r.extra = ss(&tr.reg_add_entry);
            }
            r
        })
        .collect();
    app.set_reg_filter_labels(model(vec![
        ss(Tr::x(&tr.reg_filter_all, &reg.students.len().to_string())),
        ss(Tr::x(&tr.reg_filter_missing, &missing.to_string())),
        ss(Tr::x(&tr.reg_filter_present, &(reg.students.len() - missing).to_string())),
    ]));
    app.set_reg_students(model(students));
    use untis_core::teacher::right;
    app.set_reg_can_absences(reg.can(right::WRITE_ABSENCES));
    app.set_reg_checked(reg.absence_checked);
    app.set_reg_can_topic(reg.can(right::WRITE_TOPIC));
    app.set_reg_can_homework(reg.can(right::WRITE_HOMEWORK));
    app.set_reg_can_events(reg.can(right::WRITE_EVENTS));
    app.set_reg_topic(ss(&reg.topic));
    // Class services: "Tafeldienst: Anna Berg".
    let duty = |id: i64| {
        td.as_ref()
            .and_then(|t| t.duties.iter().find(|d| d.id == id))
            .map(|d| if d.long_name.is_empty() { d.name.clone() } else { d.long_name.clone() })
            .unwrap_or_default()
    };
    app.set_reg_services(model(
        reg.class_roles
            .iter()
            .filter_map(|r| {
                let s = reg.students.iter().find(|s| s.id == r.student_id)?;
                let what = duty(r.duty_id);
                let what = if what.is_empty() { r.text.clone() } else { what };
                Some(ss(format!("{what}: {} {}", s.first_name, s.last_name)))
            })
            .collect(),
    ));
    app.set_reg_homework(model(
        reg.homework
            .iter()
            .map(|h| {
                let mut r = features::blank_row();
                let due = chrono::NaiveDate::parse_from_str(&h.end_date, "%Y-%m-%d")
                    .map(|d| tr.date(d))
                    .unwrap_or_else(|_| h.end_date.clone());
                r.meta = ss(Tr::x(&tr.due_on, &due));
                r.title = ss(&h.text);
                r.subtitle = ss(&h.remark);
                r
            })
            .collect(),
    ));
    let name = |id: i64| {
        reg.students
            .iter()
            .find(|s| s.id == id)
            .map(|s| format!("{} {}", s.first_name, s.last_name))
            .unwrap_or_default()
    };
    let reason = |id: i64| {
        td.as_ref()
            .and_then(|t| t.event_reasons.iter().find(|r| r.id == id))
            .map(|r| r.long_name.clone())
            .unwrap_or_default()
    };
    app.set_reg_events(model(
        reg.events
            .iter()
            .map(|e| {
                let mut r = features::blank_row();
                let time = untis_core::teacher::parse_dt(&e.date_time).map(|t| views::hm(t.time())).unwrap_or_default();
                let who = if e.element_type == "CLASS" { tr.reg_whole_class.to_string() } else { name(e.element_id) };
                r.meta = ss(format!("{who} · {time}"));
                let reason = reason(e.event_reason_id);
                r.title = ss(if reason.is_empty() { e.text.clone() } else { reason.clone() });
                r.subtitle = ss(if reason.is_empty() || e.text == reason { String::new() } else { e.text.clone() });
                r.checkable = e.delete;
                r
            })
            .collect(),
    ));
    refresh_entry_form(ui, &reg, td.as_ref());
}

/// The entry form's targets: one "whole class" chip per class of the lesson, then the
/// students. Keeps the selection while the targets stay the same.
fn refresh_entry_form(ui: &AppWindow, reg: &LessonRegister, td: Option<&TeacherData>) {
    let tr = tr(ui);
    let app = ui.global::<App>();
    let mut classes: Vec<i64> = Vec::new();
    for s in &reg.students {
        if s.klasse_id > 0 && !classes.contains(&s.klasse_id) {
            classes.push(s.klasse_id);
        }
    }
    let class_name = |id: i64| {
        td.and_then(|t| t.classes.iter().find(|c| c.id == id))
            .map(|c| c.name.clone())
            .unwrap_or_default()
    };
    let mut labels: Vec<slint::SharedString> = classes
        .iter()
        .map(|c| {
            ss(if classes.len() == 1 || class_name(*c).is_empty() {
                tr.reg_whole_class.to_string()
            } else {
                format!("{} {}", tr.reg_whole_class, class_name(*c))
            })
        })
        .collect();
    labels.extend(
        reg.students
            .iter()
            .map(|s| ss(format!("{} {}.", s.first_name, s.last_name.chars().next().unwrap_or(' ')))),
    );
    let targets: Vec<(bool, i64)> = classes
        .iter()
        .map(|c| (true, *c))
        .chain(reg.students.iter().map(|s| (false, s.id)))
        .collect();
    let selected = st(|s| {
        if s.ev_targets != targets {
            s.ev_targets = targets.clone();
            s.ev_selected = vec![false; targets.len()];
        }
        s.ev_selected.clone()
    });
    app.set_reg_ev_targets(model(labels));
    show_entry_selection(ui, &targets, &selected, td);
}

/// Shows which targets are on, and the categories that fit them.
fn show_entry_selection(ui: &AppWindow, targets: &[(bool, i64)], selected: &[bool], td: Option<&TeacherData>) {
    let app = ui.global::<App>();
    let whole_class = targets.iter().zip(selected).any(|(t, on)| *on && t.0);
    app.set_reg_ev_selected(model(selected.to_vec()));
    app.set_reg_ev_whole_class(whole_class);
    app.set_reg_ev_any(selected.iter().any(|x| *x));
    let reasons = event_reasons(td, whole_class);
    app.set_reg_reasons(model(reasons.iter().map(|r| ss(&r.1)).collect()));
    if app.get_reg_ev_reason() as usize >= reasons.len() {
        app.set_reg_ev_reason(0);
    }
}

fn clear_entry_form(ui: &AppWindow) {
    let app = ui.global::<App>();
    let (targets, td) = st(|s| {
        s.ev_selected = vec![false; s.ev_targets.len()];
        s.ev_edit = None;
        (s.ev_targets.clone(), s.teacher_data.clone())
    });
    app.set_reg_ev_editing(false);
    app.set_reg_ev_text(ss(""));
    app.set_reg_ev_reason(0);
    show_entry_selection(ui, &targets, &vec![false; targets.len()], td.as_ref());
}

/// Entry categories for students, or for the whole class: (id, name). Id 0 = none.
fn event_reasons(td: Option<&TeacherData>, class: bool) -> Vec<(i64, String)> {
    let mut v: Vec<(i64, String)> = td
        .map(|t| {
            t.event_reasons
                .iter()
                .filter(|r| r.active && (r.element_type == "CLASS") == class)
                .map(|r| (r.id, if r.long_name.is_empty() { r.name.clone() } else { r.long_name.clone() }))
                .collect()
        })
        .unwrap_or_default();
    if v.is_empty() {
        v.push((0, "–".into()));
    }
    v
}

/// Loads master data (once) and the register of the open lesson.
fn load() {
    offline::simulate_from_settings();
    let Some((ids, ..)) = lesson() else { return };
    with_ui_now(|ui| {
        let app = ui.global::<App>();
        let mut s = app.get_reg_state();
        s.loading = true;
        s.error = ss("");
        app.set_reg_state(s);
    });
    // Show the saved register (with queued changes) right away, e.g. without a connection.
    if st(|s| s.register.is_none()) {
        let td = st(|s| s.teacher_data.clone());
        if let Some(reg) = offline::cached_register(&ids, td.as_ref()) {
            st(|s| s.register = Some(reg));
            with_ui_now(refresh);
        }
    }
    let need_td = st(|s| s.teacher_data.is_none());
    // UI state is per thread (the UI thread): read it before going to the runtime.
    let lesson_id = lesson_id();
    let span = lesson().map(|(_, s, e)| (s, e));
    let can_room = entry_permission("EDIT_ROOM");
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => {
                // Send what was queued while offline first.
                let _ = offline::flush(c).await;
                let td = if need_td { c.teacher_data().await.ok() } else { None };
                match c.lesson_register(&ids).await {
                    Ok(r) => {
                        // Grade book, exams and the exam form are optional extras: a
                        // school without them (or a right missing) leaves them empty.
                        // The lesson id is in the lesson detail; a cached detail from an
                        // older version may lack it, so fetch it then.
                        let mut lid = lesson_id.or_else(|| r.homework.first().map(|h| h.lesson_id)).filter(|l| *l > 0);
                        if let (None, Some((s, e))) = (lid, span) {
                            let (kind, id) = tt_element(c);
                            lid = c
                                .lesson_detail(kind, id, s, e)
                                .await
                                .ok()
                                .and_then(|d| d.calendar_entries.first()?.lesson.as_ref().map(|l| l.lesson_id))
                                .filter(|l| *l > 0);
                        }
                        let book = match lid {
                            Some(l) => c.grade_book(l).await.ok(),
                            None => None,
                        };
                        let (exams, wizard) = match span {
                            Some((s, e)) => (
                                c.teacher_exams(s.date(), s.date())
                                    .await
                                    .unwrap_or_default()
                                    .into_iter()
                                    .filter(|x| x.start.is_some_and(|xs| xs < e) && x.end.is_some_and(|xe| xe > s))
                                    .collect(),
                                c.exam_wizard(ids[0], s, e).await.ok(),
                            ),
                            None => (Vec::new(), None),
                        };
                        let prev = c.previous_topics(ids[0]).await.unwrap_or_default();
                        let rooms = match (can_room, span) {
                            (true, Some((s, e))) => c.lesson_rooms(s, e).await.unwrap_or_default(),
                            _ => Vec::new(),
                        };
                        Ok((td, r, book, exams, wizard, prev, rooms))
                    }
                    Err(e) => Err(e),
                }
            }
            Err(e) => Err(e),
        };
        drop(guard);
        on_ui(move |ui| {
            let app = ui.global::<App>();
            let mut s = app.get_reg_state();
            s.loading = false;
            match result {
                Ok((td, mut reg, book, exams, wizard, prev, rooms)) => {
                    offline::cache_register(&reg);
                    // Changes still queued (the connection dropped again) stay visible.
                    let tdr = td.clone().or_else(|| st(|s| s.teacher_data.clone()));
                    for (i, op) in offline::queue().iter().enumerate() {
                        if op.applies_to(&reg.tt_ids) {
                            op.apply(&mut reg, tdr.as_ref(), i as i64 + 1);
                        }
                    }
                    show_offline(ui, false);
                    s.note = ss("");
                    st(|s| s.lesson_rooms = rooms);
                    refresh_lesson_fields(ui);
                    app.set_reg_prev_topics(model(prev.iter().filter(|t| **t != reg.topic).map(ss).collect()));
                    st(|s| {
                        if td.is_some() {
                            s.teacher_data = td;
                        }
                        s.register = Some(reg);
                        if s.grade_book.as_ref().map(|b| b.lesson_id) != book.as_ref().map(|b| b.lesson_id) {
                            s.grade_col = 0;
                        }
                        // Newest columns first: the ones teachers work on, and a new
                        // column (today) shows up at the start of the chips.
                        let mut book = book;
                        if let Some(b) = book.as_mut() {
                            b.columns.sort_by(|x, y| y.date.cmp(&x.date));
                        }
                        s.grade_book = book;
                        s.lesson_exams = exams;
                        s.exam_wizard = wizard;
                    });
                    refresh(ui);
                    refresh_grades(ui);
                    refresh_exams(ui);
                }
                // Offline with a saved register: say so instead of an error.
                Err(e) if e.is_network() && st(|s| s.register.is_some()) => {
                    app.set_reg_state(s);
                    show_offline(ui, true);
                    return;
                }
                Err(e) => s.error = ss(error_text(&e, &tr(ui))),
            }
            app.set_reg_state(s);
        });
    });
}

/// Whether the open lesson's calendar entry grants a permission (`EDIT_ROOM`, …).
fn entry_permission(p: &str) -> bool {
    st(|s| {
        s.lesson
            .as_ref()
            .and_then(|(_, d)| d.as_ref()?.calendar_entries.first().map(|c| c.permissions.iter().any(|x| x == p)))
            .unwrap_or(false)
    })
}

/// Notes, video link and room of the open lesson, from its detail.
fn refresh_lesson_fields(ui: &AppWindow) {
    let app = ui.global::<App>();
    let (entry, rooms) = st(|s| {
        (
            s.lesson.as_ref().and_then(|(_, d)| d.as_ref()?.calendar_entries.first().cloned()),
            s.lesson_rooms.clone(),
        )
    });
    let Some(c) = entry else {
        app.set_reg_can_notes_all(false);
        app.set_reg_can_notes_staff(false);
        app.set_reg_can_video(false);
        app.set_reg_can_room(false);
        return;
    };
    let can = |p: &str| c.permissions.iter().any(|x| x == p);
    app.set_reg_can_notes_all(can("WRITE_NOTES_ALL"));
    app.set_reg_can_notes_staff(can("WRITE_NOTES_STAFF"));
    app.set_reg_can_video(can("WRITE_VIDEO_CALL"));
    app.set_reg_can_room(can("EDIT_ROOM"));
    app.set_reg_notes_all(ss(c.notes_all.as_deref().map(views::strip_html).unwrap_or_default()));
    app.set_reg_notes_staff(ss(c.notes_staff.as_deref().map(views::strip_html).unwrap_or_default()));
    app.set_reg_video(ss(c.video_call.as_ref().filter(|v| v.is_active).map(|v| v.video_call_url.clone()).unwrap_or_default()));
    // The free rooms, plus the lesson's own room.
    let current = c.rooms.first().map(|r| r.id).unwrap_or(0);
    let shown: Vec<&untis_core::teacher_web::RoomOption> = rooms.iter().filter(|r| r.available || r.id == current).collect();
    app.set_reg_rooms(model(shown.iter().map(|r| ss(&r.name)).collect()));
    app.set_reg_room(shown.iter().position(|r| r.id == current).map_or(-1, |p| p as i32));
}

/// Phone keyboards capitalise the first letter: "Https://…" → "https://…".
fn normalize_url(u: &str) -> String {
    let u = u.trim();
    match u.split_once("://") {
        Some((scheme, rest)) => format!("{}://{rest}", scheme.to_ascii_lowercase()),
        None => u.to_string(),
    }
}

/// Sends a change of notes, video link or room, then shows it in the lesson's detail.
fn update_lesson(u: untis_core::teacher_web::LessonUpdate) {
    let Some(entry_id) = st(|s| s.lesson.as_ref().and_then(|(_, d)| d.as_ref()?.calendar_entries.first().map(|c| c.id))) else {
        return;
    };
    with_ui_now(|ui| ui.global::<App>().set_reg_busy(true));
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => c.update_lesson(entry_id, &u).await,
            Err(e) => Err(e),
        };
        drop(guard);
        on_ui(move |ui| {
            let app = ui.global::<App>();
            app.set_reg_busy(false);
            if let Err(e) = result {
                let mut s = app.get_reg_state();
                s.error = ss(error_text(&e, &tr(ui)));
                app.set_reg_state(s);
                return;
            }
            let rooms = st(|s| s.lesson_rooms.clone());
            let updated = st(|s| {
                let (entry, detail) = s.lesson.as_mut()?;
                let c = detail.as_mut()?.calendar_entries.first_mut()?;
                if let Some(n) = &u.notes_all {
                    c.notes_all = Some(n.trim().to_string());
                }
                if let Some(n) = &u.notes_staff {
                    c.notes_staff = Some(n.trim().to_string());
                }
                if let Some(url) = &u.video_url {
                    c.video_call = Some(untis_core::VideoCall { is_active: !url.trim().is_empty(), video_call_url: url.trim().to_string() });
                }
                if let Some(ids) = &u.room_ids {
                    c.rooms = rooms
                        .iter()
                        .filter(|r| ids.contains(&r.id))
                        .map(|r| untis_core::NamedElement { id: r.id, display_name: r.name.clone(), short_name: r.name.clone(), long_name: r.name.clone(), ..Default::default() })
                        .collect();
                }
                Some((entry.clone(), detail.clone()))
            });
            if let Some((entry, detail)) = updated {
                app.set_detail(views::detail_vm(&entry, detail.as_ref(), &tr(ui)));
            }
            refresh_lesson_fields(ui);
        });
    });
}

fn clear_exam_form(ui: &AppWindow) {
    let app = ui.global::<App>();
    app.set_reg_exam_name(ss(""));
    app.set_reg_exam_text(ss(""));
    app.set_reg_exam_editing(false);
}

/// Sends register changes. Without a connection they are queued (shown at once, sent
/// later); see [`offline`].
fn submit(ops: Vec<Op>) {
    offline::simulate_from_settings();
    with_ui_now(|ui| ui.global::<App>().set_reg_busy(true));
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let mut failed: Vec<Op> = Vec::new();
        let mut error = None;
        match ensure(&mut guard).await {
            Ok(c) => {
                for (i, op) in ops.iter().enumerate() {
                    match op.run(c).await {
                        Ok(()) => {}
                        Err(e) if e.is_network() => {
                            failed.extend(ops[i..].iter().cloned());
                            break;
                        }
                        Err(e) => {
                            error = Some(e);
                            break;
                        }
                    }
                }
            }
            Err(e) if e.is_network() => failed = ops.clone(),
            Err(e) => error = Some(e),
        }
        drop(guard);
        on_ui(move |ui| {
            let app = ui.global::<App>();
            app.set_reg_busy(false);
            if let Some(e) = error {
                let mut s = app.get_reg_state();
                s.error = ss(error_text(&e, &tr(ui)));
                app.set_reg_state(s);
            }
            if failed.is_empty() {
                load();
                crate::refresh_detail();
                return;
            }
            // Offline: keep the changes and show them in the register now.
            let td = st(|s| s.teacher_data.clone());
            for op in failed {
                offline::enqueue(op.clone());
                let n = offline::queue().len() as i64;
                st(|s| {
                    if let Some(reg) = s.register.as_mut() {
                        op.apply(reg, td.as_ref(), n);
                    }
                });
            }
            refresh(ui);
            show_offline(ui, true);
        });
    });
}

/// The "waiting to be sent" banner and, when offline, a note on the page.
fn show_offline(ui: &AppWindow, offline_now: bool) {
    let app = ui.global::<App>();
    let n = offline::queue().len();
    app.set_reg_pending(ss(if n == 0 { String::new() } else { Tr::x(&tr(ui).reg_pending, &n.to_string()) }));
    let mut s = app.get_reg_state();
    s.note = ss(if offline_now { tr(ui).reg_offline.to_string() } else { String::new() });
    app.set_reg_state(s);
}

/// Runs a change against the server, then reloads the register.
fn change<F>(f: F)
where
    F: for<'a> FnOnce(&'a mut Client) -> std::pin::Pin<Box<dyn std::future::Future<Output = untis_core::Result<()>> + Send + 'a>>
        + Send
        + 'static,
{
    with_ui_now(|ui| ui.global::<App>().set_reg_busy(true));
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => f(c).await,
            Err(e) => Err(e),
        };
        drop(guard);
        on_ui(move |ui| {
            let app = ui.global::<App>();
            app.set_reg_busy(false);
            if let Err(e) = result {
                let mut s = app.get_reg_state();
                s.error = ss(error_text(&e, &tr(ui)));
                app.set_reg_state(s);
            }
        });
        // Show what the server stored (also after an error).
        let _ = slint::invoke_from_event_loop(|| {
            load();
            crate::refresh_detail();
        });
    });
}

pub fn wire(ui: &AppWindow) {
    let app = ui.global::<App>();
    app.on_open_register(|| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            // "M · 10b", then the detail's date and time.
            let d = app.get_detail();
            let title = st(|s| {
                s.lesson.as_ref().map(|(e, _)| {
                    [views::subject_short(e), views::names(e, "CLASS")]
                        .into_iter()
                        .filter(|x| !x.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ")
                })
            });
            app.set_reg_title(ss(title.filter(|t| !t.is_empty()).unwrap_or_else(|| d.title.to_string())));
            app.set_reg_subtitle(ss(format!("{} · {}", d.title, d.subtitle)));
            app.set_reg_tab(0);
            st(|s| {
                s.ev_targets.clear();
                s.ev_selected.clear();
                s.ev_edit = None;
            });
            app.set_reg_ev_editing(false);
            app.set_reg_ev_text(ss(""));
            st(|s| s.exam_edit = None);
            clear_exam_form(ui);
            app.set_reg_ev_reason(0);
            app.set_reg_students(model(vec![]));
            app.set_reg_filter(0);
            st(|s| s.register = None);
            app.set_screen(Screen::Register);
        });
        load();
    });
    app.on_reg_reload(load);
    app.on_reg_set_attendance(|i, choice| {
        let Some((ids, start, end)) = lesson() else { return };
        let (reg, td) = st(|s| (s.register.clone(), s.teacher_data.clone()));
        let Some(reg) = reg else { return };
        let Some(student) = reg.students.get(i as usize).map(|s| s.id) else { return };
        let (status, existing) = attendance(&reg, td.as_ref(), student, end);
        if status as i32 == choice {
            return;
        }
        let _ = existing;
        with_ui_now(|ui| show_picked(ui.global::<App>().get_reg_students(), i, choice));
        submit(vec![Op::Attendance { tt_ids: ids, student, choice, start, end }]);
    });
    app.on_reg_student_clicked(|i| {
        let Some((_, start, end)) = lesson() else { return };
        let (reg, td) = st(|s| (s.register.clone(), s.teacher_data.clone()));
        let Some(reg) = reg else { return };
        let Some(student) = reg.students.get(i as usize) else { return };
        let (status, _) = attendance(&reg, td.as_ref(), student.id, end);
        // Only absences have details to edit.
        let Some(a) = reg.absences_of(student.id).last().cloned() else { return };
        if status == Attendance::Present || !reg.can(untis_core::teacher::right::WRITE_ABSENCES) {
            return;
        }
        st(|s| s.abs_student = Some(i as usize));
        with_ui_now(|ui| {
            let tr = tr(ui);
            let app = ui.global::<App>();
            let late = status == Attendance::Late;
            app.set_abs_title(ss(format!("{} {}", student.first_name, student.last_name)));
            app.set_abs_subtitle(ss(match (a.start(), a.end()) {
                (Some(s), Some(e)) => format!(
                    "{} · {}–{}",
                    if late { &tr.reg_late } else { &tr.reg_absent },
                    views::hm(s.time()),
                    views::hm(e.time())
                ),
                _ => String::new(),
            }));
            app.set_abs_late(late);
            let lesson_min = (end - start).num_minutes();
            let minutes: Vec<i64> = LATE_MINUTES.iter().copied().filter(|m| *m < lesson_min).collect();
            app.set_abs_minutes_labels(model(minutes.iter().map(|m| ss(Tr::x(&tr.reg_minutes, &m.to_string()))).collect()));
            let current = match (a.start(), a.end()) {
                (Some(s), Some(e)) => (e - s).num_minutes(),
                _ => 0,
            };
            app.set_abs_minutes(minutes.iter().position(|m| *m == current).map_or(-1, |p| p as i32));
            app.set_abs_until(if a.end().is_some_and(|e| e > end) { 1 } else { 0 });
            let reasons: Vec<_> = td.as_ref().map(|t| t.absence_reasons.iter().filter(|r| r.active).cloned().collect()).unwrap_or_default();
            app.set_abs_show_reason(td.as_ref().is_none_or(|t| t.show_absence_reason) && !reasons.is_empty());
            app.set_abs_reasons(model(
                reasons
                    .iter()
                    .map(|r| ss(if r.long_name.is_empty() { &r.name } else { &r.long_name }))
                    .collect(),
            ));
            app.set_abs_reason(reasons.iter().position(|r| r.id == a.absence_reason_id).map_or(-1, |p| p as i32));
            app.set_abs_show_text(td.as_ref().is_none_or(|t| t.show_absence_text));
            app.set_abs_text(ss(&a.text));
            app.set_screen(Screen::Absence);
        });
    });
    app.on_abs_save(|| {
        let Some((ids, start, end)) = lesson() else { return };
        let (reg, td, i) = st(|s| (s.register.clone(), s.teacher_data.clone(), s.abs_student));
        let (Some(reg), Some(i)) = (reg, i) else { return };
        let Some(student) = reg.students.get(i) else { return };
        let Some(a) = reg.absences_of(student.id).last().cloned() else { return };
        let Some((late, minutes, until, reason, text)) = with_ui_now(|ui| {
            let app = ui.global::<App>();
            (app.get_abs_late(), app.get_abs_minutes(), app.get_abs_until(), app.get_abs_reason(), app.get_abs_text().to_string())
        }) else {
            return;
        };
        let from = a.start().unwrap_or(start);
        let lesson_min = (end - start).num_minutes();
        let choices: Vec<i64> = LATE_MINUTES.iter().copied().filter(|m| *m < lesson_min).collect();
        let to = if late {
            // Late by the picked minutes; unchanged when none is picked.
            usize::try_from(minutes)
                .ok()
                .and_then(|m| choices.get(m))
                .map(|m| from + chrono::Duration::minutes(*m))
                .unwrap_or_else(|| a.end().unwrap_or(end))
        } else if until == 1 {
            day_end(start.date(), end)
        } else {
            end
        };
        let reasons: Vec<i64> = td
            .as_ref()
            .map(|t| t.absence_reasons.iter().filter(|r| r.active).map(|r| r.id).collect())
            .unwrap_or_default();
        let reason_id = usize::try_from(reason).ok().and_then(|r| reasons.get(r).copied()).unwrap_or(a.absence_reason_id);
        let edit = AbsenceEdit {
            id: a.id,
            period_id: ids[0],
            start: from,
            end: to,
            reason_id,
            text,
            excuse_status_id: a.excuse.as_ref().map_or(0, |x| x.excuse_status_id),
            excuse_text: a.excuse.as_ref().map(|x| x.text.clone()).unwrap_or_default(),
        };
        change(move |c| Box::pin(async move { c.edit_absence(&edit).await }));
    });
    app.on_abs_remove(|| {
        let (reg, i) = st(|s| (s.register.clone(), s.abs_student));
        let (Some(reg), Some(i)) = (reg, i) else { return };
        let Some(student) = reg.students.get(i).map(|s| s.id) else { return };
        let ids: Vec<i64> = reg.absences_of(student).map(|a| a.id).collect();
        change(move |c| {
            Box::pin(async move {
                for id in &ids {
                    c.delete_absence(*id).await?;
                }
                Ok(())
            })
        });
    });
    app.on_reg_save_notes(|| {
        let Some(u) = with_ui_now(|ui| {
            let app = ui.global::<App>();
            untis_core::teacher_web::LessonUpdate {
                notes_all: app.get_reg_can_notes_all().then(|| app.get_reg_notes_all().to_string()),
                notes_staff: app.get_reg_can_notes_staff().then(|| app.get_reg_notes_staff().to_string()),
                video_url: app.get_reg_can_video().then(|| normalize_url(&app.get_reg_video())),
                room_ids: None,
            }
        }) else {
            return;
        };
        update_lesson(u);
    });
    app.on_reg_set_room(|i| {
        let current = st(|s| s.lesson.as_ref().and_then(|(_, d)| d.as_ref()?.calendar_entries.first()?.rooms.first().map(|r| r.id)));
        let rooms = st(|s| s.lesson_rooms.clone());
        let shown: Vec<_> = rooms.iter().filter(|r| r.available || Some(r.id) == current).collect();
        let Some(room) = shown.get(i.max(0) as usize) else { return };
        if Some(room.id) == current {
            return;
        }
        update_lesson(untis_core::teacher_web::LessonUpdate { room_ids: Some(vec![room.id]), ..Default::default() });
    });
    app.on_reg_filter_changed(|i| {
        with_ui_now(|ui| {
            ui.global::<App>().set_reg_filter(i);
            refresh(ui);
        });
    });
    app.on_reg_student_entry(|i| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            // Just this student (after the "whole class" chips).
            let (targets, td) = st(|s| (s.ev_targets.clone(), s.teacher_data.clone()));
            let student = st(|s| s.register.as_ref().and_then(|r| r.students.get(i as usize).map(|x| x.id)));
            let selected: Vec<bool> = targets.iter().map(|t| !t.0 && Some(t.1) == student).collect();
            st(|s| s.ev_selected = selected.clone());
            show_entry_selection(ui, &targets, &selected, td.as_ref());
            app.set_reg_tab(2);
        });
    });
    app.on_reg_confirm_checked(|| {
        let Some((ids, ..)) = lesson() else { return };
        submit(vec![Op::Checked { tt_ids: ids }]);
    });
    app.on_reg_save_topic(|text| {
        let Some((ids, ..)) = lesson() else { return };
        let text = text.to_string();
        submit(vec![Op::Topic { tt_ids: ids, text }]);
    });
    app.on_reg_add_homework(|text, due| {
        let Some((ids, start, _)) = lesson() else { return };
        let days = match due {
            0 => 1,
            2 => 14,
            _ => 7,
        };
        // The lesson (Unterricht) id: from the lesson detail, else from homework already
        // given in this lesson.
        let lesson_id = lesson_id()
            .or_else(|| st(|s| s.register.as_ref().and_then(|r| r.homework.first()).map(|h| h.lesson_id)))
            .unwrap_or(0);
        let hw = LessonHomework {
            lesson_id,
            start_date: ymd(start.date()),
            end_date: ymd(start.date() + chrono::Days::new(days)),
            text: text.trim().to_string(),
            ..Default::default()
        };
        submit(vec![Op::Homework { tt_ids: ids, homework: hw }]);
    });
    app.on_reg_delete_homework(|i| {
        let Some(hw) = st(|s| s.register.as_ref().and_then(|r| r.homework.get(i as usize).cloned())) else { return };
        change(move |c| Box::pin(async move { c.delete_homework(&hw).await }));
    });
    app.on_reg_ev_toggle(|i| {
        let i = i as usize;
        with_ui_now(|ui| {
            let (targets, selected, td) = st(|s| {
                let Some(t) = s.ev_targets.get(i).copied() else { return (Vec::new(), Vec::new(), None) };
                if s.ev_edit.is_some() {
                    // An edited entry keeps its target.
                    return (s.ev_targets.clone(), s.ev_selected.clone(), s.teacher_data.clone());
                }
                let on = !s.ev_selected[i];
                // The whole class or students, not both.
                for (j, x) in s.ev_targets.clone().iter().enumerate() {
                    if on && x.0 != t.0 {
                        s.ev_selected[j] = false;
                    }
                }
                s.ev_selected[i] = on;
                (s.ev_targets.clone(), s.ev_selected.clone(), s.teacher_data.clone())
            });
            show_entry_selection(ui, &targets, &selected, td.as_ref());
        });
    });
    app.on_reg_ev_cancel(|| with_ui_now(clear_entry_form).unwrap_or_default());
    app.on_reg_edit_event(|i| {
        let (reg, td, targets) = st(|s| (s.register.clone(), s.teacher_data.clone(), s.ev_targets.clone()));
        let Some(e) = reg.and_then(|r| r.events.get(i as usize).cloned()) else { return };
        if !e.write {
            return;
        }
        let class = e.element_type == "CLASS";
        let selected: Vec<bool> = targets.iter().map(|t| t.0 == class && t.1 == e.element_id).collect();
        let reason = event_reasons(td.as_ref(), class).iter().position(|r| r.0 == e.event_reason_id).unwrap_or(0);
        st(|s| {
            s.ev_selected = selected.clone();
            s.ev_edit = Some(e.clone());
        });
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            show_entry_selection(ui, &targets, &selected, td.as_ref());
            app.set_reg_ev_reason(reason as i32);
            app.set_reg_ev_text(ss(&e.text));
            app.set_reg_ev_editing(true);
        });
    });
    app.on_reg_ev_submit(|| {
        let Some((ids, start, end)) = lesson() else { return };
        let (td, targets, selected, edit) = st(|s| (s.teacher_data.clone(), s.ev_targets.clone(), s.ev_selected.clone(), s.ev_edit.clone()));
        let Some((reason, text)) = with_ui_now(|ui| {
            let app = ui.global::<App>();
            (app.get_reg_ev_reason(), app.get_reg_ev_text().trim().to_string())
        }) else {
            return;
        };
        let chosen: Vec<(bool, i64)> = targets.iter().zip(&selected).filter(|(_, on)| **on).map(|(t, _)| *t).collect();
        let class = chosen.first().is_some_and(|t| t.0);
        let reason_id = event_reasons(td.as_ref(), class).get(reason.max(0) as usize).map(|r| r.0).unwrap_or(0);
        // Now, if the lesson is running; otherwise its start.
        let now = app_now().naive_local();
        let at = if now >= start && now <= end { now } else { start };
        let drafts: Vec<EventDraft> = match edit {
            Some(e) => vec![EventDraft {
                id: e.id,
                reason_id,
                element_id: e.element_id,
                for_class: e.element_type == "CLASS",
                at: untis_core::teacher::parse_dt(&e.date_time).unwrap_or(at),
                text: text.clone(),
            }],
            // One entry per student, like the official app.
            None => chosen
                .iter()
                .map(|(for_class, id)| EventDraft { id: 0, reason_id, element_id: *id, for_class: *for_class, at, text: text.clone() })
                .collect(),
        };
        if drafts.is_empty() {
            return;
        }
        with_ui_now(clear_entry_form);
        if drafts.iter().all(|d| d.id == 0) {
            // New entries can wait for a connection; changes to existing ones cannot.
            submit(drafts.into_iter().map(|draft| Op::Entry { tt_ids: ids.clone(), draft }).collect());
        } else {
            change(move |c| {
                Box::pin(async move {
                    for d in &drafts {
                        c.save_event(ids[0], d).await?;
                    }
                    Ok(())
                })
            });
        }
    });
    app.on_reg_delete_event(|i| {
        let Some((reg, ..)) = lesson().and(st(|s| s.register.clone())).map(|r| (r,)) else { return };
        let Some(e) = reg.events.get(i as usize) else { return };
        let draft = EventDraft {
            id: e.id,
            reason_id: e.event_reason_id,
            element_id: e.element_id,
            for_class: e.element_type == "CLASS",
            at: untis_core::teacher::parse_dt(&e.date_time).unwrap_or_default(),
            text: e.text.clone(),
        };
        change(move |c| Box::pin(async move { c.delete_event(&draft).await }));
    });
}

// ---------------------------------------------------------------------------
// Grades
// ---------------------------------------------------------------------------

fn refresh_grades(ui: &AppWindow) {
    let app = ui.global::<App>();
    let (book, col, student) = st(|s| (s.grade_book.clone(), s.grade_col, s.grade_student));
    let Some(book) = book else {
        app.set_reg_can_grade(false);
        app.set_reg_grade_columns(model(vec![]));
        app.set_reg_grade_rows(model(vec![]));
        return;
    };
    app.set_reg_can_grade(book.can_create || book.can_write);
    let tr = tr(ui);
    app.set_reg_grade_columns(model(
        book.columns
            .iter()
            .map(|c| {
                let date = chrono::NaiveDate::parse_from_str(&c.date.to_string(), "%Y%m%d").map(|d| tr.date(d)).unwrap_or_default();
                ss(if date.is_empty() { c.name.clone() } else { format!("{} · {}", c.name, date) })
            })
            .collect(),
    ));
    let col = col.min(book.columns.len().saturating_sub(1));
    app.set_reg_grade_column(col as i32);
    let column = book.columns.get(col);
    let schema = column.and_then(|c| book.schema(c.mark_schema_id)).or_else(|| book.schema(book.default_mark_schema_id));
    let marks: Vec<String> = schema.map(|s| s.marks.iter().map(|m| m.name.clone()).collect()).unwrap_or_default();
    let can = book.can_write || book.can_create;
    app.set_reg_grade_rows(model(
        book.students
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let cell = column.and_then(|c| book.cell(s.id, &c.key));
                let selected = cell
                    .and_then(|c| schema?.marks.iter().position(|m| m.id == c.mark_id || m.name == c.mark))
                    .map_or(-1, |p| p as i32);
                let mut r = pick_row(s.name.clone(), &marks, &[], selected, i);
                r.enabled = can;
                r.open = can && student == Some(i);
                if let Some(cell) = cell {
                    r.badge = ss(&cell.mark);
                    r.badge_tone = Tone::Info;
                    if r.open {
                        r.extra = ss(&tr.reg_remove_mark);
                    }
                }
                r
            })
            .collect(),
    ));
    app.set_reg_grade_types(model(book.exam_types.iter().map(|t| ss(&t.name)).collect()));
}

/// Saves the chosen mark for the selected student in the selected column.
fn save_mark(mark_index: usize) {
    let Some((ids, start, _)) = lesson() else { return };
    let (book, col, student) = st(|s| (s.grade_book.clone(), s.grade_col, s.grade_student));
    let (Some(book), Some(si)) = (book, student) else { return };
    let (Some(st_), Some(column)) = (book.students.get(si), book.columns.get(col)) else { return };
    let Some(schema) = book.schema(column.mark_schema_id) else { return };
    let Some(mark) = schema.marks.get(mark_index) else { return };
    let existing = book.cell(st_.id, &column.key).map(|c| c.grade_id).unwrap_or(-1);
    let date = chrono::NaiveDate::parse_from_str(&column.date.to_string(), "%Y%m%d").unwrap_or(start.date());
    let draft = GradeDraft {
        grade_id: existing,
        lesson_id: book.lesson_id,
        period_id: ids[0],
        student_id: st_.id,
        exam_id: column.exam_id,
        exam_type_id: column.exam_type_id,
        mark_schema_id: schema.id,
        mark_id: mark.id,
        text: String::new(),
        date,
    };
    st(|s| s.grade_student = None);
    change(move |c| Box::pin(async move { c.save_grade(&draft).await }));
}

// ---------------------------------------------------------------------------
// Exams
// ---------------------------------------------------------------------------

fn refresh_exams(ui: &AppWindow) {
    let app = ui.global::<App>();
    let (exams, wizard) = st(|s| (s.lesson_exams.clone(), s.exam_wizard.clone()));
    app.set_reg_exams(model(
        exams
            .iter()
            .map(|e: &TeacherExam| {
                let mut r = features::blank_row();
                r.meta = ss(match (e.start, e.end) {
                    (Some(s), Some(x)) => format!("{} · {}–{}", e.type_name, views::hm(s.time()), views::hm(x.time())),
                    _ => e.type_name.clone(),
                });
                r.title = ss(&e.name);
                r.subtitle = ss(&e.text);
                r.checkable = e.can_delete && !e.from_untis;
                r
            })
            .collect(),
    ));
    let types: Vec<slint::SharedString> = wizard.as_ref().map(|w: &ExamWizard| w.exam_types.iter().map(|t| ss(&t.name)).collect()).unwrap_or_default();
    app.set_reg_can_exam(!types.is_empty());
    app.set_reg_exam_types(model(types));
}

// ---------------------------------------------------------------------------
// Excuses (class teachers)
// ---------------------------------------------------------------------------

/// Teacher master data, loaded once after sign-in (class teacher: excuses menu item).
pub fn load_teacher_data() {
    if st(|s| s.teacher_data.is_some()) {
        with_ui_now(|ui| {
            let (ct, pd) = st(|s| {
                let t = s.teacher_data.as_ref();
                (t.is_some_and(|t| !t.class_ids.is_empty()), t.is_some_and(|t| t.rights.iter().any(|r| r == "R_PARENTSDAY")))
            });
            ui.global::<App>().set_class_teacher(ct);
            ui.global::<App>().set_has_parents_day(pd);
        });
        return;
    }
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let td = match ensure(&mut guard).await {
            Ok(c) => c.teacher_data().await.ok(),
            Err(_) => None,
        };
        drop(guard);
        on_ui(move |ui| {
            let ct = td.as_ref().is_some_and(|t| !t.class_ids.is_empty());
            let pd = td.as_ref().is_some_and(|t| t.rights.iter().any(|r| r == "R_PARENTSDAY"));
            ui.global::<App>().set_has_parents_day(pd);
            if let Some(t) = &td {
                let person = st(|s| {
                    s.app_data.as_ref().and_then(|a| a.user.as_ref()).and_then(|u| u.person.as_ref()).map(|p| p.display_name.clone())
                });
                views::set_own_teacher([Some(t.display_name.clone()), person].into_iter().flatten().collect());
                // Redraw the timetable cells with classes instead of the own name.
                crate::show_view("today", false);
            }
            if td.is_some() {
                st(|s| s.teacher_data = td);
            }
            ui.global::<App>().set_class_teacher(ct);
        });
    });
}

/// The teacher's parents' day appointments, by time.
pub fn load_parents_day() {
    load!(
        untis_core::teacher::ParentsDay,
        "parentsday".into(),
        set_pday_state,
        |c| c.parents_day(),
        |ui: &AppWindow, d: &untis_core::teacher::ParentsDay| {
            let tr = tr(ui);
            let rooms = st(|s| s.teacher_data.as_ref().map(|t| t.rooms.clone())).unwrap_or_default();
            let head = [
                d.name.clone(),
                d.start.map(|s| tr.date(s.date())).unwrap_or_default(),
                match (d.start, d.end) {
                    (Some(s), Some(e)) => format!("{}–{}", views::hm(s.time()), views::hm(e.time())),
                    _ => String::new(),
                },
            ]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            let rows: Vec<Row> = d
                .appointments
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let mut r = features::blank_row();
                    if i == 0 {
                        r.section = ss(&head);
                    }
                    r.meta = ss(match (a.start, a.end) {
                        (Some(s), Some(e)) => format!("{}–{}", views::hm(s.time()), views::hm(e.time())),
                        _ => String::new(),
                    });
                    r.title = ss(if a.students.is_empty() { "–".to_string() } else { a.students.join(", ") });
                    r.subtitle = ss(rooms.iter().find(|x| x.id == a.room_id).map(|x| x.name.clone()).unwrap_or_default());
                    if a.cancelled {
                        r.muted = true;
                        r.badge = ss(&tr.cancelled);
                        r.tone = Tone::Bad;
                    }
                    r
                })
                .collect();
            ui.global::<App>().set_pday_rows(model(rows));
        }
    );
}

/// Days the class page shows, per range chip (1 week, 4 weeks, 3 months).
const CLASS_RANGE_DAYS: [u64; 3] = [7, 28, 91];

fn load_excuses() {
    let Some(class) = st(|s| s.teacher_data.as_ref().and_then(|t| t.class_ids.first().copied())) else { return };
    with_ui_now(|ui| {
        let app = ui.global::<App>();
        let mut s = app.get_excuses_state();
        s.loading = true;
        s.error = ss("");
        app.set_excuses_state(s);
    });
    let end = today();
    let range = with_ui_now(|ui| ui.global::<App>().get_excuses_range()).unwrap_or(1);
    let start = end - chrono::Days::new(CLASS_RANGE_DAYS[range.clamp(0, 2) as usize]);
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => c.class_absences(class, start, end).await,
            Err(e) => Err(e),
        };
        drop(guard);
        on_ui(move |ui| {
            let app = ui.global::<App>();
            let mut s = app.get_excuses_state();
            s.loading = false;
            match result {
                Ok(c) => {
                    st(|s| s.class_absences = Some(c));
                    refresh_excuses(ui);
                }
                Err(e) => s.error = ss(error_text(&e, &tr(ui))),
            }
            app.set_excuses_state(s);
        });
    });
}

/// Whether an excuse status still needs the class teacher ("offen"; no status yet).
fn is_open(status: Option<&untis_core::teacher::ExcuseStatus>) -> bool {
    status.is_none_or(|x| !x.excused && (x.name.to_lowercase().contains("offen") || x.long_name.to_lowercase().contains("open") || x.long_name.to_lowercase().contains("offen")))
}

/// The statuses a class teacher picks from, in the school's order.
fn excuse_statuses(td: Option<&TeacherData>) -> Vec<untis_core::teacher::ExcuseStatus> {
    td.map(|t| t.excuse_statuses.iter().filter(|s| s.active).cloned().collect()).unwrap_or_default()
}

fn refresh_excuses(ui: &AppWindow) {
    let tr = tr(ui);
    let app = ui.global::<App>();
    let (data, td) = st(|s| (s.class_absences.clone(), s.teacher_data.clone()));
    let Some(data) = data else { return };
    let statuses = excuse_statuses(td.as_ref());
    let names: Vec<String> = statuses.iter().map(|x| if x.long_name.is_empty() { x.name.clone() } else { x.long_name.clone() }).collect();
    let tones: Vec<Tone> = statuses
        .iter()
        .map(|x| if x.excused { Tone::Good } else if is_open(Some(x)) { Tone::Info } else { Tone::Bad })
        .collect();
    let status_of = |a: &untis_core::teacher::StudentAbsence| {
        let id = a.excuse.as_ref().map(|x| x.excuse_status_id).unwrap_or(0);
        statuses.iter().position(|x| x.id == id)
    };
    let open = data.absences.iter().filter(|a| !a.excused && is_open(status_of(a).map(|p| &statuses[p]))).count();
    let filter = app.get_excuse_filter();
    let mut last_day = String::new();
    let rows: Vec<PickRow> = data
        .absences
        .iter()
        .enumerate()
        .filter(|(_, a)| filter != 0 || (!a.excused && is_open(status_of(a).map(|p| &statuses[p]))))
        .map(|(i, a)| {
            let name = data
                .students
                .iter()
                .find(|x| x.id == a.student_id)
                .map(|x| format!("{} {}", x.first_name, x.last_name))
                .unwrap_or_default();
            let mut r = pick_row(name, &names, &tones, status_of(a).map_or(-1, |p| p as i32), i);
            let (s, e) = (a.start(), a.end());
            let day = s.map(|s| tr.date(s.date())).unwrap_or_default();
            if day != last_day {
                r.section = ss(&day);
                last_day = day;
            }
            r.meta = ss(match (s, e) {
                (Some(s), Some(e)) => format!("{}–{}", views::hm(s.time()), views::hm(e.time())),
                _ => String::new(),
            });
            r.subtitle = ss(&a.absence_reason);
            r
        })
        .collect();
    // Entries of the class, by day.
    let reasons = td_reasons();
    let mut last = String::new();
    let student = |id: i64| {
        data.students
            .iter()
            .find(|x| x.id == id)
            .map(|x| format!("{} {}", x.first_name, x.last_name))
            .unwrap_or_default()
    };
    app.set_class_event_rows(model(
        data.events
            .iter()
            .map(|e| {
                let mut r = features::blank_row();
                let at = untis_core::teacher::parse_dt(&e.date_time);
                let day = at.map(|t| tr.date(t.date())).unwrap_or_default();
                if day != last {
                    r.section = ss(&day);
                    last = day;
                }
                let reason = reasons.iter().find(|x| x.0 == e.event_reason_id).map(|x| x.1.clone()).unwrap_or_default();
                let who = if e.element_type == "CLASS" { tr.reg_whole_class.to_string() } else { student(e.element_id) };
                r.meta = ss([who, at.map(|t| views::hm(t.time())).unwrap_or_default()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · "));
                r.title = ss(if reason.is_empty() { e.text.clone() } else { reason.clone() });
                r.subtitle = ss(if reason.is_empty() || e.text == reason { String::new() } else { e.text.clone() });
                r
            })
            .collect(),
    ));
    app.set_excuse_filter_labels(model(vec![
        ss(Tr::x(&tr.excuse_filter_open, &open.to_string())),
        ss(Tr::x(&tr.reg_filter_all, &data.absences.len().to_string())),
    ]));
    app.set_excuse_rows(model(rows));
}

/// All entry categories: (id, name).
fn td_reasons() -> Vec<(i64, String)> {
    st(|s| {
        s.teacher_data
            .as_ref()
            .map(|t| t.event_reasons.iter().map(|r| (r.id, if r.long_name.is_empty() { r.name.clone() } else { r.long_name.clone() })).collect())
            .unwrap_or_default()
    })
}

pub fn wire_more(ui: &AppWindow) {
    let app = ui.global::<App>();
    app.on_reg_grade_select_column(|i| {
        st(|s| {
            s.grade_col = i.max(0) as usize;
            s.grade_student = None;
        });
        with_ui_now(refresh_grades);
    });
    app.on_reg_grade_student_clicked(|i| {
        st(|s| s.grade_student = if s.grade_student == Some(i as usize) { None } else { Some(i as usize) });
        with_ui_now(refresh_grades);
    });
    app.on_reg_grade_set_mark(|student, mark| {
        st(|s| s.grade_student = Some(student.max(0) as usize));
        with_ui_now(|ui| show_picked(ui.global::<App>().get_reg_grade_rows(), student, mark));
        save_mark(mark.max(0) as usize);
    });
    app.on_reg_grade_remove(|student| {
        st(|s| s.grade_student = Some(student.max(0) as usize));
        let (book, col, student) = st(|s| (s.grade_book.clone(), s.grade_col, s.grade_student));
        let Some(id) = book.and_then(|b| {
            let s = b.students.get(student?)?;
            Some(b.cell(s.id, &b.columns.get(col)?.key)?.grade_id)
        }) else { return };
        st(|s| s.grade_student = None);
        change(move |c| Box::pin(async move { c.delete_grade(id).await }));
    });
    app.on_reg_grade_new_column(|i| {
        // A column persists with its first grade: add it locally until then.
        let Some((_, start, _)) = lesson() else { return };
        st(|s| {
            let Some(b) = s.grade_book.as_mut() else { return };
            let Some(t) = b.exam_types.get(i.max(0) as usize).cloned() else { return };
            let schema = if t.mark_schema_id > 0 { t.mark_schema_id } else { b.default_mark_schema_id };
            let date: i64 = start.date().format("%Y%m%d").to_string().parse().unwrap_or(0);
            b.columns.insert(0, untis_core::teacher_web::GradeColumn {
                key: format!("0_{}_{}_{}", t.id, schema, b.columns.len()),
                name: t.name.clone(),
                exam_id: -1,
                exam_type_id: t.id,
                mark_schema_id: schema,
                date,
            });
            s.grade_col = 0;
            s.grade_student = None;
        });
        with_ui_now(refresh_grades);
    });
    app.on_reg_create_exam(|name, text| {
        let Some(wizard) = st(|s| s.exam_wizard.clone()) else { return };
        let idx = with_ui_now(|ui| ui.global::<App>().get_reg_exam_type()).unwrap_or(0).max(0) as usize;
        let exam_type = wizard.exam_types.get(idx).cloned();
        let type_id = exam_type.as_ref().map(|t| t.id).unwrap_or(-1);
        let (name, text) = (name.to_string(), text.to_string());
        let editing = st(|s| s.exam_edit.take());
        with_ui_now(clear_exam_form);
        match editing {
            Some(id) => change(move |c| Box::pin(async move { c.update_exam(id, &name, exam_type.as_ref(), &text).await })),
            None => change(move |c| Box::pin(async move { c.create_exam(&wizard, &name, type_id, &text).await })),
        }
    });
    app.on_reg_edit_exam(|i| {
        let (exam, wizard) = st(|s| (s.lesson_exams.get(i as usize).cloned(), s.exam_wizard.clone()));
        let Some(e) = exam.filter(|e| e.can_edit && !e.from_untis) else { return };
        st(|s| s.exam_edit = Some(e.id));
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            app.set_reg_exam_name(ss(&e.name));
            app.set_reg_exam_text(ss(&e.text));
            let t = wizard.and_then(|w| w.exam_types.iter().position(|t| t.name == e.type_name)).unwrap_or(0);
            app.set_reg_exam_type(t as i32);
            app.set_reg_exam_editing(true);
        });
    });
    app.on_reg_exam_cancel(|| {
        st(|s| s.exam_edit = None);
        with_ui_now(clear_exam_form);
    });
    app.on_reg_delete_exam(|i| {
        let Some(id) = st(|s| s.lesson_exams.get(i as usize).map(|e| e.id)) else { return };
        change(move |c| Box::pin(async move { c.delete_exam(id).await }));
    });
    app.on_open_excuses(|| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            app.set_excuses_title(ss(&tr(ui).class_absences_title));
            app.set_excuse_rows(model(vec![]));
            app.set_excuse_filter(0);
            app.set_excuses_tab(0);
            app.set_class_event_rows(model(vec![]));
            app.set_screen(Screen::Excuses);
        });
        load_excuses();
    });
    app.on_excuses_reload(load_excuses);
    app.on_excuses_range_changed(|i| {
        with_ui_now(|ui| ui.global::<App>().set_excuses_range(i));
        load_excuses();
    });
    app.on_excuse_filter_changed(|i| {
        with_ui_now(|ui| {
            ui.global::<App>().set_excuse_filter(i);
            refresh_excuses(ui);
        });
    });
    app.on_excuse_set(|i, choice| {
        let (data, td) = st(|s| (s.class_absences.clone(), s.teacher_data.clone()));
        let Some(data) = data else { return };
        let Some(a) = data.absences.get(i as usize) else { return };
        let Some(next) = excuse_statuses(td.as_ref()).get(choice.max(0) as usize).map(|s| s.id) else { return };
        if a.excuse.as_ref().is_some_and(|x| x.excuse_status_id == next) {
            return;
        }
        with_ui_now(|ui| show_picked(ui.global::<App>().get_excuse_rows(), i, choice));
        let id = a.id;
        let text = a.excuse.as_ref().map(|x| x.text.clone()).unwrap_or_default();
        runtime().spawn(async move {
            let handle = client();
            let mut guard = handle.lock().await;
            let r = match ensure(&mut guard).await {
                Ok(c) => c.excuse_absence(id, next, &text).await,
                Err(e) => Err(e),
            };
            drop(guard);
            on_ui(move |ui| {
                if let Err(e) = r {
                    let app = ui.global::<App>();
                    let mut s = app.get_excuses_state();
                    s.error = ss(error_text(&e, &tr(ui)));
                    app.set_excuses_state(s);
                }
            });
            let _ = slint::invoke_from_event_loop(load_excuses);
        });
    });
}

/// The exams list: a teacher's own exams (as the list's `Exam` rows), else the
/// student's.
pub async fn exams_for(
    c: &mut Client,
    teacher: bool,
    start: chrono::NaiveDate,
    end: chrono::NaiveDate,
) -> untis_core::Result<Vec<untis_core::Exam>> {
    if !teacher {
        return c.exams(start, end).await;
    }
    Ok(c.teacher_exams(start, end)
        .await?
        .into_iter()
        .filter_map(|e| {
            let (s, x) = (e.start?, e.end?);
            Some(untis_core::Exam {
                id: e.id,
                exam_date: s.date(),
                start_time: s.time(),
                end_time: x.time(),
                exam_type: e.type_name,
                name: e.name,
                subject: e.subject,
                text: e.text,
                grade: String::new(),
                teachers: Vec::new(),
                rooms: Vec::new(),
                student_class: e.classes,
            })
        })
        .collect())
}
