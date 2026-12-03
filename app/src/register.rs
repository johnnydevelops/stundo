//! Class register of a lesson for teachers: attendance (present / absent / late on each
//! student's row), Lehrstoff, homework given in the lesson and Klassenbuch entries.
//!
//! Every change goes to the server (or the demo) right away and the register is
//! reloaded afterwards, so the page always shows what the server stored.

use super::*;
use untis_core::teacher::{EventDraft, LessonHomework, LessonRegister, TeacherData, ymd};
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
                r.meta = ss(format!("{} · {}", name(e.element_id), time));
                let reason = reason(e.event_reason_id);
                r.title = ss(if reason.is_empty() { e.text.clone() } else { reason.clone() });
                r.subtitle = ss(if reason.is_empty() || e.text == reason { String::new() } else { e.text.clone() });
                r.checkable = e.delete;
                r
            })
            .collect(),
    ));
    app.set_reg_student_names(model(
        reg.students
            .iter()
            .map(|s| ss(format!("{} {}.", s.first_name, s.last_name.chars().next().unwrap_or(' '))))
            .collect(),
    ));
    app.set_reg_reasons(model(event_reasons(td.as_ref()).iter().map(|r| ss(&r.1)).collect()));
}

/// Entry categories offered for students: (id, name). Id 0 = no category.
fn event_reasons(td: Option<&TeacherData>) -> Vec<(i64, String)> {
    let mut v: Vec<(i64, String)> = td
        .map(|t| {
            t.event_reasons
                .iter()
                .filter(|r| r.active && r.element_type != "CLASS")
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
    let Some((ids, ..)) = lesson() else { return };
    with_ui_now(|ui| {
        let app = ui.global::<App>();
        let mut s = app.get_reg_state();
        s.loading = true;
        s.error = ss("");
        app.set_reg_state(s);
    });
    let need_td = st(|s| s.teacher_data.is_none());
    // UI state is per thread (the UI thread): read it before going to the runtime.
    let lesson_id = lesson_id();
    let span = lesson().map(|(_, s, e)| (s, e));
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => {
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
                        Ok((td, r, book, exams, wizard))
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
                Ok((td, reg, book, exams, wizard)) => {
                    st(|s| {
                        if td.is_some() {
                            s.teacher_data = td;
                        }
                        s.register = Some(reg);
                        if s.grade_book.as_ref().map(|b| b.lesson_id) != book.as_ref().map(|b| b.lesson_id) {
                            s.grade_col = 0;
                        }
                        s.grade_book = book;
                        s.lesson_exams = exams;
                        s.exam_wizard = wizard;
                    });
                    refresh(ui);
                    refresh_grades(ui);
                    refresh_exams(ui);
                }
                Err(e) => s.error = ss(error_text(&e, &tr(ui))),
            }
            app.set_reg_state(s);
        });
    });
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
        let _ = slint::invoke_from_event_loop(load);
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
            app.set_reg_ev_student(-1);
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
        with_ui_now(|ui| show_picked(ui.global::<App>().get_reg_students(), i, choice));
        let period = ids[0];
        change(move |c| {
            Box::pin(async move {
                for id in &existing {
                    c.delete_absence(*id).await?;
                }
                match choice {
                    1 => {
                        c.mark_absent(period, student, start.time(), end.time()).await?;
                    }
                    2 => {
                        c.mark_late(period, student).await?;
                    }
                    _ => {}
                }
                Ok(())
            })
        });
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
            app.set_reg_ev_student(i);
            app.set_reg_tab(2);
        });
    });
    app.on_reg_confirm_checked(|| {
        let Some((ids, ..)) = lesson() else { return };
        change(move |c| Box::pin(async move { c.set_absences_checked(&ids).await }));
    });
    app.on_reg_save_topic(|text| {
        let Some((ids, ..)) = lesson() else { return };
        let text = text.to_string();
        change(move |c| Box::pin(async move { c.save_topic(ids[0], &text).await }));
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
        change(move |c| Box::pin(async move { c.save_homework(ids[0], &hw).await.map(|_| ()) }));
    });
    app.on_reg_delete_homework(|i| {
        let Some(hw) = st(|s| s.register.as_ref().and_then(|r| r.homework.get(i as usize).cloned())) else { return };
        change(move |c| Box::pin(async move { c.delete_homework(&hw).await }));
    });
    app.on_reg_add_event(|student, reason, text| {
        let Some((ids, start, end)) = lesson() else { return };
        let (reg, td) = st(|s| (s.register.clone(), s.teacher_data.clone()));
        let Some(student) = reg.and_then(|r| r.students.get(student as usize).map(|s| s.id)) else { return };
        let reason_id = event_reasons(td.as_ref()).get(reason as usize).map(|r| r.0).unwrap_or(0);
        // Now, if the lesson is running; otherwise its start.
        let now = app_now().naive_local();
        let at = if now >= start && now <= end { now } else { start };
        let draft = EventDraft { id: 0, reason_id, student_id: student, at, text: text.trim().to_string() };
        change(move |c| Box::pin(async move { c.save_event(ids[0], &draft).await.map(|_| ()) }));
    });
    app.on_reg_delete_event(|i| {
        let Some((reg, ..)) = lesson().and(st(|s| s.register.clone())).map(|r| (r,)) else { return };
        let Some(e) = reg.events.get(i as usize) else { return };
        let draft = EventDraft {
            id: e.id,
            reason_id: e.event_reason_id,
            student_id: e.element_id,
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
            let ct = st(|s| s.teacher_data.as_ref().is_some_and(|t| !t.class_ids.is_empty()));
            ui.global::<App>().set_class_teacher(ct);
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

const EXCUSE_DAYS: u64 = 28;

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
    let start = end - chrono::Days::new(EXCUSE_DAYS);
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
    app.set_excuse_filter_labels(model(vec![
        ss(Tr::x(&tr.excuse_filter_open, &open.to_string())),
        ss(Tr::x(&tr.reg_filter_all, &data.absences.len().to_string())),
    ]));
    app.set_excuse_rows(model(rows));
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
            b.columns.push(untis_core::teacher_web::GradeColumn {
                key: format!("0_{}_{}_{}", t.id, schema, b.columns.len()),
                name: t.name.clone(),
                exam_id: -1,
                exam_type_id: t.id,
                mark_schema_id: schema,
                date,
            });
            s.grade_col = b.columns.len() - 1;
            s.grade_student = None;
        });
        with_ui_now(refresh_grades);
    });
    app.on_reg_create_exam(|name, text| {
        let Some(wizard) = st(|s| s.exam_wizard.clone()) else { return };
        let idx = with_ui_now(|ui| ui.global::<App>().get_reg_exam_type()).unwrap_or(0).max(0) as usize;
        let type_id = wizard.exam_types.get(idx).map(|t| t.id).unwrap_or(-1);
        let (name, text) = (name.to_string(), text.to_string());
        change(move |c| Box::pin(async move { c.create_exam(&wizard, &name, type_id, &text).await }));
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
            app.set_screen(Screen::Excuses);
        });
        load_excuses();
    });
    app.on_excuses_reload(load_excuses);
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
