//! The demo teacher: "Schneider" (Mathematik), class teacher of 10b, who teaches maths
//! in 10a, 10b, 10c and 9a. Class registers are generated deterministically per lesson;
//! what the user changes (attendance, Lehrstoff, homework, entries) is kept in memory
//! for the session.

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, Timelike};
use serde_json::{Value, json};

use super::{
    KIDS, Kid, Lesson, OTHER_CLASSES, actual_teacher, days, dt, holiday_on, lessons_on,
    pick, roll,
};
use crate::teacher::{
    AbsenceEdit, AwayAttendance, EventDraft, EventReason, ExcuseStatus, Exemption, LessonClassRole,
    LessonHomework, LessonRegister, Reason, RegisterEvent, RegisterStudent, StudentAbsence,
    TeacherData, right, ymd,
};
use crate::{Error, Result};

/// `yyyymmdd` → date.
fn from_untis_date(n: i64) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt((n / 10000) as i32, (n / 100 % 100) as u32, (n % 100) as u32)
}

/// Developer builds: the class register behaves as if there were no connection, to try
/// the offline queue in the Teacher demo.
pub static SIMULATE_OFFLINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub const TEACHER_ID: i64 = 101;
pub const TEACHER_SHORT: &str = "Sch";
pub const TEACHER_NAME: &str = "Schneider";

/// Classes the demo teacher teaches; 10b (`KIDS[0]`) is the own class.
fn classes() -> impl Iterator<Item = &'static Kid> {
    std::iter::once(&KIDS[0]).chain(OTHER_CLASSES.iter())
}

/// The teacher's lessons on a day, across classes. Where two classes' plans would put
/// the teacher in two rooms at once, the first class wins.
pub(super) fn lessons_of_teacher(date: NaiveDate) -> Vec<Lesson> {
    let mut out: Vec<Lesson> = Vec::new();
    for kid in classes() {
        for l in lessons_on(date, kid) {
            if actual_teacher(&l) != TEACHER_SHORT {
                continue;
            }
            let clash = out
                .iter()
                .any(|o| l.first_period <= o.last_period && o.first_period <= l.last_period);
            if !clash {
                out.push(l);
            }
        }
    }
    out.sort_by_key(|l| l.first_period);
    out
}

/// The lesson a period id belongs to (ids encode date, class slot and period).
pub(super) fn lesson_by_period(id: i64) -> Option<Lesson> {
    let date = from_untis_date(id / 1000)?;
    let slot = (id % 1000) / 100;
    let period = (id % 100) as usize;
    let kid = KIDS.iter().chain(OTHER_CLASSES.iter()).find(|k| k.slot == slot)?;
    lessons_on(date, kid)
        .into_iter()
        .find(|l| l.first_period <= period && period <= l.last_period)
}

/// `timetable/entries` of the teacher.
pub(super) fn timetable_json(start: NaiveDate, end: NaiveDate) -> Value {
    let days: Vec<Value> = days(start, end)
        .map(|d| {
            let back = match holiday_on(d) {
                Some((name, ..)) => json!([{
                    "ids": [], "type": "HOLIDAY", "status": "REGULAR", "statusDetail": "NOT_BOOKABLE",
                    "color": "bfc8cf", "name": name,
                    "duration": { "start": dt(d, 0), "end": dt(d, 2359) },
                }]),
                None => json!([]),
            };
            let lessons = lessons_of_teacher(d);
            json!({
                "date": d.format("%Y-%m-%d").to_string(),
                "status": if lessons.is_empty() && holiday_on(d).is_none() { "NO_DATA" } else { "REGULAR" },
                "gridEntries": lessons.iter().map(super::grid_entry).collect::<Vec<_>>(),
                "dayEntries": [],
                "backEntries": back,
            })
        })
        .collect();
    json!({ "format": 1, "days": days, "errors": [] })
}

const FIRST: [&str; 26] = [
    "Ben", "Clara", "David", "Elif", "Finn", "Greta", "Hannah", "Ilias", "Jana", "Karim",
    "Lea", "Max", "Nina", "Oskar", "Paula", "Quentin", "Romy", "Samuel", "Tara", "Umut",
    "Vera", "Wim", "Yara", "Zoe", "Luis", "Mira",
];
const LAST: [&str; 26] = [
    "Albrecht", "Bauer", "Celik", "Dietrich", "Engel", "Fischer", "Graf", "Hoffmann", "Imhof",
    "Jansen", "Keller", "Lang", "Meyer", "Neumann", "Ott", "Peters", "Quast", "Richter",
    "Schulz", "Thiel", "Ulrich", "Vogel", "Winter", "Yilmaz", "Zander", "Krause",
];

/// The invented students of a class: 22–26, stable ids `20000 + slot·100 + n`.
fn students(kid: &Kid) -> Vec<RegisterStudent> {
    let n = 22 + (kid.slot as usize * 3) % 5;
    let mut v: Vec<RegisterStudent> = (0..n)
        .map(|i| {
            let f = (i * 7 + kid.slot as usize * 3) % FIRST.len();
            let l = (i * 11 + kid.slot as usize * 5) % LAST.len();
            RegisterStudent {
                id: 20000 + kid.slot * 100 + i as i64,
                first_name: FIRST[f].into(),
                last_name: LAST[l].into(),
                klasse_id: kid.class_id,
            }
        })
        .collect();
    v.sort_by(|a, b| (&a.last_name, &a.first_name).cmp(&(&b.last_name, &b.first_name)));
    v
}

const ABSENCE_REASONS: [(i64, &str, &str); 5] = [
    (1, "krank", "Krankheit"),
    (2, "Arzt", "Arzttermin"),
    (3, "unent.", "Unentschuldigt"),
    (4, "verspätet", "Verspätung"),
    (5, "Schulv.", "Schulveranstaltung"),
];
const EVENT_GROUPS: [(i64, &str); 4] = [(1, "Verhalten"), (2, "Arbeitsverhalten"), (3, "Lob"), (4, "Klasse")];
/// Student entries.
const EVENT_REASONS: [(i64, &str, i64); 7] = [
    (11, "Störung des Unterrichts", 1),
    (12, "Handy im Unterricht", 1),
    (21, "Hausaufgaben vergessen", 2),
    (22, "Material vergessen", 2),
    (23, "Arbeitsauftrag nicht erledigt", 2),
    (31, "Positive Mitarbeit", 3),
    (32, "Hilfsbereitschaft", 3),
];
/// Entries about the whole class.
const CLASS_EVENT_REASONS: [(i64, &str, i64); 3] = [
    (41, "Klasse unruhig", 4),
    (42, "Klasse gut mitgearbeitet", 4),
    (43, "Unterlagen ausgeteilt", 4),
];
const DUTIES: [(i64, &str, &str); 3] = [
    (1, "KB", "Klassenbuchführung"),
    (2, "Tafel", "Tafeldienst"),
    (3, "Ordner", "Ordnungsdienst"),
];

/// The next parents' day: two Thursdays ahead, 16:00–19:00, ten-minute slots, most of
/// them booked for students of the teacher's classes.
pub(super) fn parents_day(today: NaiveDate) -> crate::teacher::ParentsDay {
    let mut day = today + chrono::Days::new(14);
    while day.weekday() != chrono::Weekday::Thu {
        day = day + chrono::Days::new(1);
    }
    let start = at(day, 1600);
    let all: Vec<RegisterStudent> = classes().flat_map(students).collect();
    let appointments = (0..18)
        .map(|i| {
            let s = start + chrono::Duration::minutes(10 * i);
            let booked = roll(day, 300 + i as u64) < 0.7;
            let st = pick(&all, day, 320 + i as u64);
            crate::teacher::ParentsDayAppointment {
                start: Some(s),
                end: Some(s + chrono::Duration::minutes(10)),
                room_id: 304,
                cancelled: booked && roll(day, 340 + i as u64) < 0.1,
                student_ids: if booked { vec![st.id] } else { vec![] },
                students: if booked { vec![format!("{} {}", st.first_name, st.last_name)] } else { vec![] },
            }
        })
        .filter(|a| !a.student_ids.is_empty())
        .collect();
    crate::teacher::ParentsDay {
        name: "Elternsprechtag".into(),
        start: Some(start),
        end: Some(at(day, 1900)),
        appointments,
    }
}

/// Message recipients of the teacher's classes: one group per class, and the students.
pub(super) fn class_recipients() -> crate::compose::RecipientList {
    let mut out = crate::compose::RecipientList::default();
    for kid in classes() {
        let st = students(kid);
        out.groups.push(crate::compose::RecipientGroup {
            title: kid.class_name.into(),
            subtitle: st.len().to_string(),
            person_ids: st.iter().map(|s| s.id).collect(),
        });
        out.people.extend(st.into_iter().map(|s| crate::compose::Recipient {
            person_id: s.id,
            user_id: s.id + 100_000,
            name: format!("{} {}", s.first_name, s.last_name),
            detail: kid.class_name.into(),
        }));
    }
    out
}

pub(super) fn teacher_data() -> TeacherData {
    TeacherData {
        teacher_id: TEACHER_ID,
        display_name: TEACHER_NAME.into(),
        class_ids: vec![KIDS[0].class_id],
        rights: ["CLASSREGISTER", "R_OFFICEHOURS", "R_EXCUSE", "W_EXCUSE", "R_PARENTSDAY"]
            .map(String::from)
            .to_vec(),
        absence_reasons: ABSENCE_REASONS
            .iter()
            .map(|(id, n, l)| Reason { id: *id, name: (*n).into(), long_name: (*l).into(), active: true })
            .collect(),
        excuse_statuses: vec![
            ExcuseStatus { id: 1, name: "entsch.".into(), long_name: "Entschuldigt".into(), excused: true, active: true },
            ExcuseStatus { id: 2, name: "n. entsch.".into(), long_name: "Nicht entschuldigt".into(), excused: false, active: true },
            ExcuseStatus { id: 3, name: "offen".into(), long_name: "Offen".into(), excused: false, active: true },
        ],
        event_reasons: EVENT_REASONS
            .iter()
            .map(|r| (r, "STUDENT"))
            .chain(CLASS_EVENT_REASONS.iter().map(|r| (r, "CLASS")))
            .map(|((id, n, g), kind)| EventReason {
                id: *id,
                name: (*n).into(),
                long_name: (*n).into(),
                element_type: kind.into(),
                group_id: *g,
                active: true,
            })
            .collect(),
        event_reason_groups: EVENT_GROUPS
            .iter()
            .map(|(id, n)| Reason { id: *id, name: (*n).into(), long_name: (*n).into(), active: true })
            .collect(),
        absence_check_required: true,
        default_absence_reason_id: 1,
        default_lateness_reason_id: 4,
        show_absence_reason: true,
        show_absence_text: true,
        default_absence_end: "END_OF_PERIOD".into(),
        custom_absence_end: String::new(),
        rooms: vec![Reason { id: 304, name: "204".into(), long_name: "Raum 204".into(), active: true }],
        classes: classes()
            .map(|k| Reason { id: k.class_id, name: k.class_name.into(), long_name: k.class_name.into(), active: true })
            .collect(),
        duties: DUTIES
            .iter()
            .map(|(id, n, l)| Reason { id: *id, name: (*n).into(), long_name: (*l).into(), active: true })
            .collect(),
    }
}

fn now() -> NaiveDateTime {
    Local::now().naive_local().with_second(0).unwrap_or_default()
}

fn at(date: NaiveDate, hhmm: u32) -> NaiveDateTime {
    date.and_time(super::t(hhmm))
}

fn dt_minutes(d: NaiveDateTime) -> String {
    d.format("%Y-%m-%dT%H:%M").to_string()
}

/// The register as the server would have it before the user changed anything.
pub(super) fn base_register(l: &Lesson) -> LessonRegister {
    let start = at(l.date, l.start());
    let end = at(l.date, l.end());
    let now = now();
    let started = now >= start;
    let over = now >= end;
    let cancelled = matches!(l.change(), super::Change::Cancelled);
    let students = students(l.kid);
    let tt_ids: Vec<i64> = (l.first_period..=l.last_period).map(|p| l.id(p)).collect();
    let mut absences = Vec::new();
    let mut events = Vec::new();
    if started && !cancelled {
        // 0–2 students absent, sometimes one late (deterministic per lesson).
        let n_absent = (roll(l.date, l.salt() + 11) * 3.0) as usize;
        for i in 0..n_absent {
            let s = pick(&students, l.date, l.salt() + 20 + i as u64);
            if absences.iter().any(|a: &StudentAbsence| a.student_id == s.id) {
                continue;
            }
            absences.push(StudentAbsence {
                id: 500_000 + tt_ids[0] % 100_000 * 10 + i as i64,
                student_id: s.id,
                start_date_time: dt_minutes(start),
                end_date_time: dt_minutes(end),
                absence_reason_id: 1,
                absence_reason: "krank".into(),
                excused: over && roll(l.date, l.salt() + 30) < 0.6,
                text: String::new(),
                excuse: None,
            });
        }
        if roll(l.date, l.salt() + 12) < 0.3 {
            let s = pick(&students, l.date, l.salt() + 40);
            if !absences.iter().any(|a| a.student_id == s.id) {
                absences.push(StudentAbsence {
                    id: 600_000 + tt_ids[0] % 100_000,
                    student_id: s.id,
                    start_date_time: dt_minutes(start),
                    end_date_time: dt_minutes(start + chrono::Duration::minutes(10)),
                    absence_reason_id: 4,
                    absence_reason: "verspätet".into(),
                    excused: false,
                    text: String::new(),
                    excuse: None,
                });
            }
        }
        if over && roll(l.date, l.salt() + 13) < 0.35 {
            let s = pick(&students, l.date, l.salt() + 50);
            let (rid, reason, _) = *pick(&EVENT_REASONS, l.date, l.salt() + 51);
            events.push(RegisterEvent {
                id: 700_000 + tt_ids[0] % 100_000,
                event_reason_id: rid,
                element_id: s.id,
                element_type: "STUDENT".into(),
                text: reason.into(),
                date_time: dt_minutes(start + chrono::Duration::minutes(20)),
                write: true,
                delete: true,
            });
        }
    }
    let homework = l
        .homework()
        .map(|(id, text, due)| LessonHomework {
            id,
            lesson_id: l.lesson_id(),
            start_date: ymd(l.date),
            end_date: ymd(due),
            text,
            remark: String::new(),
            completed: false,
        })
        .into_iter()
        .collect();
    let mut can = vec![
        right::READ_ABSENCES,
        right::READ_TOPIC,
        right::READ_HOMEWORK,
        right::READ_EVENTS,
    ];
    if !cancelled {
        can.extend([right::WRITE_TOPIC, right::WRITE_HOMEWORK, right::WRITE_EVENTS, right::DELETE_EVENTS]);
        // Like WebUntis: attendance only once the lesson has begun.
        if started {
            can.push(right::WRITE_ABSENCES);
        }
    }
    // Class services rotate weekly; now and then a student is exempt or away.
    let week = l.date.iso_week().week() as usize;
    let class_roles = DUTIES
        .iter()
        .enumerate()
        .map(|(i, (id, _, _))| LessonClassRole {
            duty_id: *id,
            student_id: students[(week * 3 + i * 7) % students.len()].id,
            text: String::new(),
        })
        .collect();
    let mut exemptions = Vec::new();
    if roll(l.date, l.salt() + 14) < 0.15 {
        let s = pick(&students, l.date, l.salt() + 60);
        exemptions.push(Exemption {
            id: 1,
            student_id: s.id,
            exemption_reason: "Befreiung".into(),
            text: "Förderkurs".into(),
        });
    }
    let mut away = Vec::new();
    if roll(l.date, l.salt() + 15) < 0.2 {
        let s = pick(&students, l.date, l.salt() + 61);
        if !absences.iter().any(|a: &StudentAbsence| a.student_id == s.id) {
            away.push(AwayAttendance {
                student_id: s.id,
                activity_type: "ACTIVITY".into(),
                start_date_time: dt_minutes(start),
                end_date_time: dt_minutes(end),
            });
        }
    }
    LessonRegister {
        exemptions,
        class_roles,
        away,
        tt_ids,
        students,
        absences,
        // Earlier lessons were checked; today's open ones wait for the teacher.
        absence_checked: over && l.date < now.date(),
        topic: if started && !cancelled { l.topic().into() } else { String::new() },
        homework,
        events,
        can: can.into_iter().map(String::from).collect(),
    }
}

impl super::Demo {
    /// The register of the lesson `tt_id` belongs to, generated on first use and then
    /// kept (with the user's changes) for the session.
    fn register_mut(&mut self, tt_id: i64) -> Result<&mut LessonRegister> {
        if !self.teacher {
            return Err(Error::Unsupported);
        }
        if SIMULATE_OFFLINE.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Error::Offline);
        }
        let l = lesson_by_period(tt_id).ok_or_else(|| Error::Unexpected(format!("no lesson {tt_id}")))?;
        let key = l.id(l.first_period);
        Ok(self.registers.entry(key).or_insert_with(|| base_register(&l)))
    }

    fn next_id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }

    pub(super) fn register(&mut self, tt_ids: &[i64]) -> Result<LessonRegister> {
        let first = *tt_ids.first().ok_or(Error::Unsupported)?;
        Ok(self.register_mut(first)?.clone())
    }

    pub(super) fn absent(&mut self, period_id: i64, student_id: i64, start: chrono::NaiveTime, end: chrono::NaiveTime) -> Result<Vec<StudentAbsence>> {
        let id = self.next_id();
        let l = lesson_by_period(period_id).ok_or(Error::Unsupported)?;
        let reg = self.register_mut(period_id)?;
        if !reg.can(right::WRITE_ABSENCES) {
            return Err(Error::Rpc { code: -8509, message: "no right".into() });
        }
        let a = StudentAbsence {
            id,
            student_id,
            start_date_time: dt_minutes(l.date.and_time(start)),
            end_date_time: dt_minutes(l.date.and_time(end)),
            absence_reason_id: 1,
            absence_reason: "krank".into(),
            excused: false,
            text: String::new(),
            excuse: None,
        };
        reg.absences.retain(|x| x.student_id != student_id);
        reg.absences.push(a.clone());
        Ok(vec![a])
    }

    pub(super) fn late(&mut self, period_id: i64, student_id: i64) -> Result<Vec<StudentAbsence>> {
        let id = self.next_id();
        let l = lesson_by_period(period_id).ok_or(Error::Unsupported)?;
        let start = at(l.date, l.start());
        let end = now().clamp(start + chrono::Duration::minutes(1), at(l.date, l.end()));
        let reg = self.register_mut(period_id)?;
        if !reg.can(right::WRITE_ABSENCES) {
            return Err(Error::Rpc { code: -8509, message: "no right".into() });
        }
        let a = StudentAbsence {
            id,
            student_id,
            start_date_time: dt_minutes(start),
            end_date_time: dt_minutes(end),
            absence_reason_id: 4,
            absence_reason: "verspätet".into(),
            excused: false,
            text: String::new(),
            excuse: None,
        };
        reg.absences.retain(|x| x.student_id != student_id);
        reg.absences.push(a.clone());
        Ok(vec![a])
    }

    pub(super) fn absence_edit(&mut self, e: &AbsenceEdit) -> Result<()> {
        let reason = ABSENCE_REASONS.iter().find(|r| r.0 == e.reason_id).map(|r| r.1).unwrap_or_default();
        let reg = self.register_mut(e.period_id)?;
        if !reg.can(right::WRITE_ABSENCES) {
            return Err(Error::Rpc { code: -8509, message: "no right".into() });
        }
        let a = reg
            .absences
            .iter_mut()
            .find(|a| a.id == e.id)
            .ok_or_else(|| Error::Unexpected(format!("no absence {}", e.id)))?;
        a.start_date_time = dt_minutes(e.start);
        a.end_date_time = dt_minutes(e.end);
        a.absence_reason_id = e.reason_id;
        a.absence_reason = reason.into();
        a.text = e.text.trim().into();
        Ok(())
    }

    /// Lehrstoff of the same class's earlier maths lessons (three weeks back), newest first.
    pub(super) fn topics_before(&mut self, period_id: i64) -> Result<Vec<String>> {
        if !self.teacher {
            return Err(Error::Unsupported);
        }
        let l = lesson_by_period(period_id).ok_or(Error::Unsupported)?;
        let mut out: Vec<String> = Vec::new();
        for back in 1..=21 {
            let d = l.date - chrono::Days::new(back);
            for p in lessons_of_teacher(d) {
                if p.kid.slot != l.kid.slot || p.subject != l.subject {
                    continue;
                }
                let key = p.id(p.first_period);
                let topic = self.registers.get(&key).map(|r| r.topic.clone()).unwrap_or_else(|| p.topic().into());
                if !topic.is_empty() && !out.contains(&topic) {
                    out.push(topic);
                }
            }
        }
        out.truncate(5);
        Ok(out)
    }

    pub(super) fn remove_absence(&mut self, absence_id: i64) -> Result<()> {
        for reg in self.registers.values_mut() {
            reg.absences.retain(|a| a.id != absence_id);
        }
        Ok(())
    }

    pub(super) fn check(&mut self, tt_ids: &[i64]) -> Result<()> {
        let first = *tt_ids.first().ok_or(Error::Unsupported)?;
        self.register_mut(first)?.absence_checked = true;
        Ok(())
    }

    pub(super) fn topic(&mut self, tt_id: i64, text: &str) -> Result<()> {
        // The server cuts the Lehrstoff at 250 characters.
        self.register_mut(tt_id)?.topic = text.trim().chars().take(250).collect();
        Ok(())
    }

    pub(super) fn homework_save(&mut self, tt_id: i64, hw: &LessonHomework) -> Result<i64> {
        let id = if hw.id == 0 { 90_000 + self.next_id() } else { hw.id };
        let reg = self.register_mut(tt_id)?;
        let mut hw = hw.clone();
        hw.id = id;
        match reg.homework.iter_mut().find(|h| h.id == id) {
            Some(h) => *h = hw,
            None => reg.homework.push(hw),
        }
        Ok(id)
    }

    pub(super) fn homework_delete(&mut self, hw: &LessonHomework) -> Result<()> {
        for reg in self.registers.values_mut() {
            reg.homework.retain(|h| h.id != hw.id);
        }
        Ok(())
    }

    pub(super) fn event_save(&mut self, tt_id: i64, e: &EventDraft) -> Result<Option<RegisterEvent>> {
        let id = if e.id == 0 { 800_000 + self.next_id() } else { e.id };
        let reg = self.register_mut(tt_id)?;
        let ev = RegisterEvent {
            id,
            event_reason_id: e.reason_id,
            element_id: e.element_id,
            element_type: if e.for_class { "CLASS" } else { "STUDENT" }.into(),
            text: e.text.trim().into(),
            date_time: dt_minutes(e.at),
            write: true,
            delete: true,
        };
        match reg.events.iter_mut().find(|x| x.id == id) {
            Some(x) => *x = ev.clone(),
            None => reg.events.push(ev.clone()),
        }
        Ok(Some(ev))
    }

    pub(super) fn event_delete(&mut self, e: &EventDraft) -> Result<()> {
        for reg in self.registers.values_mut() {
            reg.events.retain(|x| x.id != e.id);
        }
        Ok(())
    }
}


// ---------------------------------------------------------------------------
// Grade book, exams, excuses
// ---------------------------------------------------------------------------

use crate::teacher::{ClassAbsences, Excuse};
use crate::teacher_web::{
    ExamTypeRef, ExamWizard, GradeBook, GradeCell, GradeColumn, GradeDraft, GradeStudent, MarkRef,
    MarkSchema, TeacherExam,
};

/// What the user changed in this session (grade books, exams, excuses).
#[derive(Default)]
pub(super) struct TeacherState {
    books: std::collections::HashMap<i64, GradeBook>,
    created_exams: Vec<TeacherExam>,
    deleted_exams: Vec<i64>,
    /// absence id -> (excuse status id, text)
    excuses: std::collections::HashMap<i64, (i64, String)>,
    /// calendar entry id -> notes, video link and room the teacher set
    pub(super) lessons: std::collections::HashMap<i64, crate::teacher_web::LessonUpdate>,
    /// exam id -> (name, type name, text) the teacher changed
    exam_edits: std::collections::HashMap<i64, (String, String, String)>,
}

const EXAM_TYPES: [(i64, &str); 3] = [(1, "Schularbeit"), (2, "Test"), (3, "Mitarbeit")];

fn mark_schema() -> MarkSchema {
    MarkSchema {
        id: 1,
        name: "Noten 1–6".into(),
        marks: (1..=6).map(|m| MarkRef { id: m, name: m.to_string() }).collect(),
    }
}

fn kid_of_lesson(lesson_id: i64) -> Option<&'static Kid> {
    let slot = lesson_id / 100;
    KIDS.iter().chain(OTHER_CLASSES.iter()).find(|k| k.slot == slot)
}

fn yyyymmdd(d: NaiveDate) -> i64 {
    d.format("%Y%m%d").to_string().parse().unwrap_or(0)
}

/// The grade book as the school year so far would have it.
fn base_book(lesson_id: i64, today: NaiveDate) -> Option<GradeBook> {
    let kid = kid_of_lesson(lesson_id)?;
    let students = students(kid);
    // School days: back to Friday from a weekend.
    let weekday = |d: NaiveDate| match d.weekday() {
        chrono::Weekday::Sat => d - chrono::Days::new(1),
        chrono::Weekday::Sun => d - chrono::Days::new(2),
        _ => d,
    };
    let d1 = weekday(today - chrono::Days::new(40));
    let d2 = weekday(today - chrono::Days::new(18));
    let columns = vec![
        GradeColumn { key: format!("e{lesson_id}1"), name: "Schularbeit 1".into(), exam_id: lesson_id * 10 + 1, exam_type_id: 1, mark_schema_id: 1, date: yyyymmdd(d1) },
        GradeColumn { key: format!("t{lesson_id}2"), name: "Test".into(), exam_id: -1, exam_type_id: 2, mark_schema_id: 1, date: yyyymmdd(d2) },
        GradeColumn { key: format!("m{lesson_id}3"), name: "Mitarbeit".into(), exam_id: -1, exam_type_id: 3, mark_schema_id: 1, date: yyyymmdd(today) },
    ];
    let mut cells = Vec::new();
    for (si, st) in students.iter().enumerate() {
        for (ci, c) in columns.iter().enumerate() {
            // The newest column is still being filled in.
            if ci == 2 && si % 3 != 0 {
                continue;
            }
            let r = roll(d1, (lesson_id as u64) * 131 + si as u64 * 17 + ci as u64);
            let mark = 1 + (r * r * 5.0) as i64 % 6 + (si as i64 % 2);
            let mark = mark.clamp(1, 6);
            cells.push(GradeCell {
                student_id: st.id,
                column: c.key.clone(),
                grade_id: 400_000 + lesson_id * 1000 + si as i64 * 10 + ci as i64,
                mark_id: mark,
                mark: mark.to_string(),
            });
        }
    }
    Some(GradeBook {
        lesson_id,
        period_id: super::school_year(today).0.format("%Y").to_string().parse().unwrap_or(0),
        columns,
        students: students
            .iter()
            .map(|s| GradeStudent { id: s.id, name: format!("{}, {}", s.last_name, s.first_name) })
            .collect(),
        cells,
        mark_schemas: vec![mark_schema()],
        exam_types: EXAM_TYPES.iter().map(|(id, n)| ExamTypeRef { id: *id, name: (*n).into(), mark_schema_id: 1 }).collect(),
        default_mark_schema_id: 1,
        can_create: true,
        can_write: true,
        can_delete: true,
    })
}

/// Demo absences of 10b: one or two a school day, older ones mostly excused.
fn class_absences_base(start: NaiveDate, end: NaiveDate, today: NaiveDate) -> ClassAbsences {
    let kid = &KIDS[0];
    let students = students(kid);
    let mut absences = Vec::new();
    for d in days(start, end) {
        let lessons = lessons_on(d, kid);
        let (Some(first), Some(last)) = (lessons.first(), lessons.last()) else { continue };
        if d > today {
            continue;
        }
        for n in 0..(1 + (roll(d, 71) * 2.0) as u64) {
            let st = pick(&students, d, 80 + n);
            if absences.iter().any(|a: &StudentAbsence| a.student_id == st.id && a.start_date_time.starts_with(&ymd(d))) {
                continue;
            }
            let old = (today - d).num_days() > 7;
            let excused = old && roll(d, 90 + n) < 0.8;
            absences.push(StudentAbsence {
                id: 900_000 + yyyymmdd(d) % 1_000_000 * 10 + n as i64,
                student_id: st.id,
                start_date_time: dt_minutes(at(d, first.start())),
                end_date_time: dt_minutes(at(d, last.end())),
                absence_reason_id: 1,
                absence_reason: "krank".into(),
                excused,
                text: String::new(),
                excuse: Some(Excuse { excuse_status_id: if excused { 1 } else if old { 2 } else { 3 }, text: String::new() }),
            });
        }
    }
    absences.sort_by(|a, b| b.start_date_time.cmp(&a.start_date_time));
    ClassAbsences { students, absences, events: Vec::new() }
}

impl super::Demo {
    pub(super) fn book(&mut self, lesson_id: i64) -> Result<GradeBook> {
        if !self.teacher {
            return Err(Error::Unsupported);
        }
        let today = self.today;
        if !self.tstate.books.contains_key(&lesson_id) {
            let b = base_book(lesson_id, today).ok_or(Error::Unsupported)?;
            self.tstate.books.insert(lesson_id, b);
        }
        Ok(self.tstate.books[&lesson_id].clone())
    }

    pub(super) fn grade_save(&mut self, g: &GradeDraft) -> Result<()> {
        self.book(g.lesson_id)?;
        let new_id = 800_000 + self.next_id();
        let book = self.tstate.books.get_mut(&g.lesson_id).ok_or(Error::Unsupported)?;
        let mark = book.schema(g.mark_schema_id).and_then(|s| s.marks.iter().find(|m| m.id == g.mark_id)).map(|m| m.name.clone()).unwrap_or_default();
        let date = yyyymmdd(g.date);
        // Like the server: a grade goes into its exam's column, else the column of its
        // type and date; a new combination makes a new column.
        let key = match book.columns.iter().find(|c| if g.exam_id > 0 { c.exam_id == g.exam_id } else { c.exam_id <= 0 && c.exam_type_id == g.exam_type_id && c.date == date }) {
            Some(c) => c.key.clone(),
            None => {
                let key = format!("n{}", new_id);
                let name = EXAM_TYPES.iter().find(|t| t.0 == g.exam_type_id).map(|t| t.1).unwrap_or("Note").to_string();
                book.columns.push(GradeColumn { key: key.clone(), name, exam_id: -1, exam_type_id: g.exam_type_id, mark_schema_id: g.mark_schema_id, date });
                key
            }
        };
        book.cells.retain(|c| !(c.grade_id == g.grade_id && g.grade_id > 0) && !(c.student_id == g.student_id && c.column == key));
        book.cells.push(GradeCell { student_id: g.student_id, column: key, grade_id: if g.grade_id > 0 { g.grade_id } else { new_id }, mark_id: g.mark_id, mark });
        Ok(())
    }

    pub(super) fn grade_delete(&mut self, grade_id: i64) -> Result<()> {
        for b in self.tstate.books.values_mut() {
            b.cells.retain(|c| c.grade_id != grade_id);
        }
        Ok(())
    }

    pub(super) fn exams_of_teacher(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<TeacherExam>> {
        if !self.teacher {
            return Err(Error::Unsupported);
        }
        let mut v: Vec<TeacherExam> = days(start, end)
            .flat_map(lessons_of_teacher)
            .filter(|l| l.is_exam())
            .map(|l| TeacherExam {
                id: l.id(l.first_period),
                name: format!("Klassenarbeit {}", l.subj().long),
                text: l.topic().into(),
                start: Some(at(l.date, l.start())),
                end: Some(at(l.date, l.end())),
                type_name: "Schularbeit".into(),
                subject: l.subj().short.into(),
                classes: vec![l.kid.class_name.into()],
                can_edit: true,
                can_delete: true,
                from_untis: false,
            })
            .collect();
        v.extend(self.tstate.created_exams.iter().filter(|e| e.start.is_some_and(|s| s.date() >= start && s.date() <= end)).cloned());
        v.retain(|e| !self.tstate.deleted_exams.contains(&e.id));
        for e in &mut v {
            if let Some((name, kind, text)) = self.tstate.exam_edits.get(&e.id) {
                e.name = name.clone();
                e.type_name = kind.clone();
                e.text = text.clone();
            }
        }
        v.sort_by_key(|e| e.start);
        Ok(v)
    }

    pub(super) fn wizard(&mut self, period_id: i64) -> Result<ExamWizard> {
        if !self.teacher {
            return Err(Error::Unsupported);
        }
        let l = lesson_by_period(period_id).ok_or(Error::Unsupported)?;
        Ok(ExamWizard {
            exam: json!({
                "examId": -1, "examName": "", "examText": "",
                "examStart": at(l.date, l.start()).format("%Y-%m-%dT%H:%M:%S").to_string(),
                "examEnd": at(l.date, l.end()).format("%Y-%m-%dT%H:%M:%S").to_string(),
                "subject": { "shortName": l.subj().short, "displayName": l.subj().long },
                "classes": [{ "shortName": l.kid.class_name }],
            }),
            exam_types: EXAM_TYPES.iter().map(|(id, n)| ExamTypeRef { id: *id, name: (*n).into(), mark_schema_id: 1 }).collect(),
        })
    }

    pub(super) fn exam_create(&mut self, w: &ExamWizard, name: &str, type_id: i64, text: &str) -> Result<()> {
        let id = 950_000 + self.next_id();
        let mut e = crate::teacher_web::exam_from(&w.exam);
        e.id = id;
        e.name = name.trim().into();
        e.text = text.trim().into();
        e.type_name = EXAM_TYPES.iter().find(|t| t.0 == type_id).map(|t| t.1.to_string()).unwrap_or_default();
        e.can_edit = true;
        e.can_delete = true;
        self.tstate.created_exams.push(e);
        Ok(())
    }

    pub(super) fn exam_update(&mut self, id: i64, name: &str, kind: Option<&str>, text: &str) -> Result<()> {
        if !self.teacher {
            return Err(Error::Unsupported);
        }
        let old = self.tstate.exam_edits.get(&id).map(|e| e.1.clone()).unwrap_or_else(|| "Schularbeit".into());
        let kind = kind.map(String::from).unwrap_or(old);
        self.tstate.exam_edits.insert(id, (name.trim().into(), kind, text.trim().into()));
        Ok(())
    }

    pub(super) fn exam_delete(&mut self, id: i64) -> Result<()> {
        self.tstate.created_exams.retain(|e| e.id != id);
        self.tstate.deleted_exams.push(id);
        Ok(())
    }

    pub(super) fn absences_of_class(&mut self, class_id: i64, start: NaiveDate, end: NaiveDate) -> Result<ClassAbsences> {
        if !self.teacher || class_id != KIDS[0].class_id {
            return Err(Error::Unsupported);
        }
        let mut c = class_absences_base(start, end, self.today);
        // Entries: those of the class's lessons (with this session's changes).
        for d in days(start, end) {
            for l in lessons_on(d, &KIDS[0]) {
                let key = l.id(l.first_period);
                let reg = self.registers.get(&key).cloned().unwrap_or_else(|| base_register(&l));
                c.events.extend(reg.events);
            }
        }
        c.events.sort_by(|a, b| b.date_time.cmp(&a.date_time));
        for a in &mut c.absences {
            if let Some((status, text)) = self.tstate.excuses.get(&a.id) {
                a.excuse = Some(Excuse { excuse_status_id: *status, text: text.clone() });
                a.excused = *status == 1;
            }
        }
        Ok(c)
    }

    pub(super) fn lesson_update(&mut self, entry_id: i64, u: &crate::teacher_web::LessonUpdate) -> Result<()> {
        if !self.teacher {
            return Err(Error::Unsupported);
        }
        let cur = self.tstate.lessons.entry(entry_id).or_default();
        if u.notes_all.is_some() {
            cur.notes_all = u.notes_all.clone();
        }
        if u.notes_staff.is_some() {
            cur.notes_staff = u.notes_staff.clone();
        }
        if u.video_url.is_some() {
            cur.video_url = u.video_url.clone();
        }
        if u.room_ids.is_some() {
            cur.room_ids = u.room_ids.clone();
        }
        Ok(())
    }

    pub(super) fn excuse(&mut self, absence_id: i64, status: i64, text: &str) -> Result<()> {
        if !self.teacher {
            return Err(Error::Unsupported);
        }
        self.tstate.excuses.insert(absence_id, (status, text.trim().into()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Backend, Demo, ElementType};
    use chrono::NaiveTime;

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
    }

    #[test]
    fn teacher_week_has_no_double_bookings() {
        // A school week in term time.
        let monday = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let mut total = 0;
        for d in days(monday, monday + chrono::Days::new(4)) {
            let ls = lessons_of_teacher(d);
            total += ls.len();
            for (i, a) in ls.iter().enumerate() {
                for b in &ls[i + 1..] {
                    assert!(a.last_period < b.first_period || b.last_period < a.first_period);
                }
                assert_eq!(actual_teacher(a), TEACHER_SHORT);
            }
        }
        assert!(total >= 4, "the teacher teaches several lessons a week ({total})");
        let mut demo = Demo::teacher(monday);
        let tt = rt().block_on(demo.timetable(ElementType::Teacher, TEACHER_ID, monday, monday + chrono::Days::new(4))).unwrap();
        let classes: std::collections::HashSet<String> = tt
            .days
            .iter()
            .flat_map(|d| d.grid_entries.iter())
            .filter_map(|e| e.position4.as_ref()?.first()?.current.as_ref().map(|c| c.short_name.clone()))
            .collect();
        assert!(classes.len() >= 2, "lessons in several classes: {classes:?}");
    }

    #[test]
    fn register_round_trip() {
        // A past lesson: attendance can be written, writes stick for the session.
        let past = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let l = (0..10)
            .map(|i| past + chrono::Days::new(i))
            .flat_map(lessons_of_teacher)
            .find(|l| !matches!(l.change(), super::super::Change::Cancelled))
            .expect("a lesson");
        let ids: Vec<i64> = (l.first_period..=l.last_period).map(|p| l.id(p)).collect();
        let mut demo = Demo::teacher(past);
        let rt = rt();
        let reg = rt.block_on(demo.lesson_register(&ids)).unwrap();
        assert!((22..=26).contains(&reg.students.len()));
        assert!(reg.can(right::WRITE_ABSENCES), "past lessons have begun");
        let s = reg.students.iter().find(|s| reg.absences_of(s.id).next().is_none()).unwrap().id;
        let a = rt
            .block_on(demo.mark_absent(ids[0], s, NaiveTime::from_hms_opt(8, 0, 0).unwrap(), NaiveTime::from_hms_opt(8, 45, 0).unwrap()))
            .unwrap();
        rt.block_on(demo.save_topic(ids[0], "Satz des Pythagoras")).unwrap();
        let hw = LessonHomework { text: "S. 12 Nr. 4".into(), start_date: ymd(l.date), end_date: ymd(l.date + chrono::Days::new(7)), ..Default::default() };
        let hw_id = rt.block_on(demo.save_homework(ids[0], &hw)).unwrap();
        let ev = EventDraft { reason_id: 31, element_id: s, at: l.date.and_hms_opt(9, 0, 0).unwrap(), text: "Toll".into(), ..Default::default() };
        let ev = rt.block_on(demo.save_event(ids[0], &ev)).unwrap().unwrap();
        rt.block_on(demo.set_absences_checked(&ids)).unwrap();
        let reg = rt.block_on(demo.lesson_register(&ids)).unwrap();
        assert!(reg.absences_of(s).any(|x| x.id == a[0].id));
        assert_eq!(reg.topic, "Satz des Pythagoras");
        assert!(reg.homework.iter().any(|h| h.id == hw_id && h.text == "S. 12 Nr. 4"));
        assert!(reg.events.iter().any(|e| e.id == ev.id));
        assert!(reg.absence_checked);
        // Undo everything.
        rt.block_on(demo.delete_absence(a[0].id)).unwrap();
        rt.block_on(demo.delete_homework(&LessonHomework { id: hw_id, ..Default::default() })).unwrap();
        rt.block_on(demo.delete_event(&EventDraft { id: ev.id, ..Default::default() })).unwrap();
        let reg = rt.block_on(demo.lesson_register(&ids)).unwrap();
        assert!(reg.absences_of(s).next().is_none());
        assert!(!reg.homework.iter().any(|h| h.id == hw_id));
        assert!(!reg.events.iter().any(|e| e.id == ev.id));
    }

    #[test]
    fn absence_edits_class_entries_and_lesson_extras() {
        let past = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let l = (0..10)
            .map(|i| past + chrono::Days::new(i))
            .flat_map(lessons_of_teacher)
            .find(|l| l.kid.slot == KIDS[0].slot && !matches!(l.change(), super::super::Change::Cancelled))
            .expect("a 10b lesson");
        let ids: Vec<i64> = (l.first_period..=l.last_period).map(|p| l.id(p)).collect();
        let mut demo = Demo::teacher(past);
        let rt = rt();
        let reg = rt.block_on(demo.lesson_register(&ids)).unwrap();
        assert_eq!(reg.class_roles.len(), DUTIES.len(), "every duty has a student");
        // Late, then 15 minutes with a reason and a note.
        let s = reg.students.iter().find(|s| reg.absences_of(s.id).next().is_none()).unwrap().id;
        let a = rt.block_on(demo.mark_late(ids[0], s)).unwrap().remove(0);
        let start = a.start().unwrap();
        let edit = AbsenceEdit {
            id: a.id,
            period_id: ids[0],
            start,
            end: start + chrono::Duration::minutes(15),
            reason_id: 2,
            text: "Bus".into(),
            ..Default::default()
        };
        rt.block_on(demo.edit_absence(&edit)).unwrap();
        let reg = rt.block_on(demo.lesson_register(&ids)).unwrap();
        let a = reg.absences_of(s).next().unwrap();
        assert_eq!((a.end().unwrap() - a.start().unwrap()).num_minutes(), 15);
        assert_eq!((a.absence_reason_id, a.text.as_str()), (2, "Bus"));
        // An entry about the whole class shows in the class teacher's overview.
        let ev = EventDraft { reason_id: 41, element_id: KIDS[0].class_id, for_class: true, at: start, ..Default::default() };
        let ev = rt.block_on(demo.save_event(ids[0], &ev)).unwrap().unwrap();
        assert_eq!(ev.element_type, "CLASS");
        let c = rt.block_on(demo.class_absences(KIDS[0].class_id, l.date, l.date)).unwrap();
        assert!(c.events.iter().any(|e| e.id == ev.id));
        // Earlier topics of the same class, as suggestions.
        let topics = rt.block_on(demo.previous_topics(ids[0])).unwrap();
        assert!(!topics.is_empty() && topics.len() <= 5);
    }

    #[test]
    fn grade_book_exams_and_excuses() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let rt = rt();
        let mut demo = Demo::teacher(today);
        let l = lessons_of_teacher(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()).into_iter().next().unwrap();
        let book = rt.block_on(demo.grade_book(l.lesson_id())).unwrap();
        assert_eq!(book.columns.len(), 3);
        assert!(book.students.len() >= 22 && !book.cells.is_empty());
        let st = book.students[1].id;
        // A new oral grade today goes into the existing "Mitarbeit" column of today.
        let g = GradeDraft { grade_id: -1, lesson_id: l.lesson_id(), student_id: st, exam_id: -1, exam_type_id: 3, mark_schema_id: 1, mark_id: 2, date: today, ..Default::default() };
        rt.block_on(demo.save_grade(&g)).unwrap();
        let book = rt.block_on(demo.grade_book(l.lesson_id())).unwrap();
        let cell = book.cell(st, &book.columns[2].key).unwrap().clone();
        assert_eq!(cell.mark, "2");
        rt.block_on(demo.delete_grade(cell.grade_id)).unwrap();
        assert!(rt.block_on(demo.grade_book(l.lesson_id())).unwrap().cell(st, &book.columns[2].key).is_none());

        let w = rt.block_on(demo.exam_wizard(l.id(l.first_period), at(l.date, l.start()), at(l.date, l.end()))).unwrap();
        rt.block_on(demo.create_exam(&w, "Test 3", 2, "Kapitel 5")).unwrap();
        let exams = rt.block_on(demo.teacher_exams(l.date, l.date)).unwrap();
        let e = exams.iter().find(|e| e.name == "Test 3").unwrap().clone();
        assert_eq!(e.type_name, "Test");
        rt.block_on(demo.delete_exam(e.id)).unwrap();
        assert!(!rt.block_on(demo.teacher_exams(l.date, l.date)).unwrap().iter().any(|x| x.id == e.id));

        let c = rt.block_on(demo.class_absences(KIDS[0].class_id, today - chrono::Days::new(28), today)).unwrap();
        assert!(!c.absences.is_empty());
        let a = c.absences.iter().find(|a| a.excuse.as_ref().is_some_and(|e| e.excuse_status_id != 1)).unwrap();
        rt.block_on(demo.excuse_absence(a.id, 1, "Attest")).unwrap();
        let c = rt.block_on(demo.class_absences(KIDS[0].class_id, today - chrono::Days::new(28), today)).unwrap();
        let a = c.absences.iter().find(|x| x.id == a.id).unwrap();
        assert!(a.excused && a.excuse.as_ref().unwrap().text == "Attest");
    }

    #[test]
    fn future_lessons_take_no_attendance_and_students_get_nothing() {
        let future = Local::now().date_naive() + chrono::Days::new(30);
        if let Some(l) = (0..14).map(|i| future + chrono::Days::new(i)).flat_map(lessons_of_teacher).next() {
            let reg = base_register(&l);
            assert!(!reg.can(right::WRITE_ABSENCES));
            assert!(reg.absences.is_empty() && reg.topic.is_empty());
        }
        let mut student = Demo::new(future);
        assert!(rt().block_on(student.lesson_register(&[1])).is_err());
    }
}
