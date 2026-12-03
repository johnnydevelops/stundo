//! Class register of a lesson for teachers: attendance (tap a student: absent → late →
//! present), Lehrstoff, homework given in the lesson and Klassenbuch entries.
//!
//! Every change goes to the server (or the demo) right away and the register is
//! reloaded afterwards, so the page always shows what the server stored.

use super::*;
use untis_core::teacher::{EventDraft, LessonHomework, LessonRegister, TeacherData, ymd};

/// What a student's row shows.
#[derive(Clone, Copy, PartialEq)]
enum Attendance {
    Present,
    Absent,
    Late,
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
    let (mut absent, mut late) = (0, 0);
    let students: Vec<Row> = reg
        .students
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let (status, _) = attendance(&reg, td.as_ref(), s.id, end);
            let mut r = features::blank_row();
            r.title = ss(format!("{}, {}", s.last_name, s.first_name));
            r.action = i as i32;
            match status {
                Attendance::Present => {}
                Attendance::Absent => {
                    absent += 1;
                    r.badge = ss(&tr.reg_absent);
                    r.tone = Tone::Bad;
                }
                Attendance::Late => {
                    late += 1;
                    r.badge = ss(&tr.reg_late);
                    r.tone = Tone::Warn;
                }
            }
            if !reg.can(untis_core::teacher::right::WRITE_ABSENCES) {
                r.action = -1;
            }
            r
        })
        .collect();
    let present = reg.students.len() - absent - late;
    app.set_reg_summary(ss(format!(
        "{} · {} · {}",
        Tr::x(&tr.reg_present_count, &present.to_string()),
        Tr::x(&tr.reg_absent_count, &absent.to_string()),
        Tr::x(&tr.reg_late_count, &late.to_string()),
    )));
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
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => {
                let td = if need_td { c.teacher_data().await.ok() } else { None };
                c.lesson_register(&ids).await.map(|r| (td, r))
            }
            Err(e) => Err(e),
        };
        drop(guard);
        on_ui(move |ui| {
            let app = ui.global::<App>();
            let mut s = app.get_reg_state();
            s.loading = false;
            match result {
                Ok((td, reg)) => {
                    st(|s| {
                        if td.is_some() {
                            s.teacher_data = td;
                        }
                        s.register = Some(reg);
                    });
                    refresh(ui);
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
            app.set_reg_summary(ss(""));
            st(|s| s.register = None);
            app.set_screen(Screen::Register);
        });
        load();
    });
    app.on_reg_reload(load);
    app.on_reg_student_clicked(|i| {
        let Some((ids, start, end)) = lesson() else { return };
        let (reg, td) = st(|s| (s.register.clone(), s.teacher_data.clone()));
        let Some(reg) = reg else { return };
        let Some(student) = reg.students.get(i as usize).map(|s| s.id) else { return };
        let (status, existing) = attendance(&reg, td.as_ref(), student, end);
        let period = ids[0];
        // Present → absent (whole lesson) → late → present.
        change(move |c| {
            Box::pin(async move {
                for id in &existing {
                    c.delete_absence(*id).await?;
                }
                match status {
                    Attendance::Present => {
                        c.mark_absent(period, student, start.time(), end.time()).await?;
                    }
                    Attendance::Absent => {
                        c.mark_late(period, student).await?;
                    }
                    Attendance::Late => {}
                }
                Ok(())
            })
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
        // The lesson (Unterricht) id comes with homework already given in it.
        let lesson_id = st(|s| s.register.as_ref().and_then(|r| r.homework.first()).map(|h| h.lesson_id)).unwrap_or(0);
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
