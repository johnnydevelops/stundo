//! Offline demo backend: a fictional student at a fictional school.
//!
//! Every method builds a response in the WebUntis *wire format* (as documented by the
//! `webuntis` Node library's `types.ts` and confirmed against a live server) and then runs
//! it through the same serde models as the live client. The demo therefore exercises the
//! real decoding path, and its data looks like what the server sends.
//!
//! Data is derived deterministically from dates, so a given week always looks the same
//! and the views agree with each other: an exam in the timetable is also in the exam
//! list, and homework shows up in both the homework list and the lesson detail.
//!
//! All names, schools and texts are invented.

use std::collections::HashMap;

mod teacher;
pub use teacher::SIMULATE_OFFLINE;
pub use teacher::{TEACHER_ID, TEACHER_NAME};

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{
    AbsenceData, AppData, Attachment, AttachmentSource, Backend, CalendarDetail, ClassRegEvent,
    ClassRegEventData, ClassRole, ClassServiceData, ElementType, Error, Exam, GradeEntry,
    HomeworkData, Inbox, LessonTopic, MessageDetail, NewsData, OfficeHour, Result, Session,
    StudentRef, TimegridDay, Timetable, TimetableElement,
    api::PARENT,
    de::{to_untis_date, to_untis_time},
    wire::{
        self, AvailableRoom, MessageWire, OfficeHourSettings, OfficeHourWire, PeriodTopics,
        TimetableFilter,
    },
};

pub const DEMO_SCHOOL: &str = "Demo-Gymnasium Musterstadt";

/// A demo student: the student account itself, or a child of the parent account.
/// `seed` varies the random events, `plan_shift` rotates the weekly plan.
struct Kid {
    id: i64,
    first: &'static str,
    name: &'static str,
    class_id: i64,
    class_name: &'static str,
    /// Keeps period ids of different classes apart.
    slot: i64,
    seed: u64,
    plan_shift: usize,
}

/// Kid 0 is the student account; the parent account has both.
static KIDS: [Kid; 2] = [
    Kid {
        id: 1001,
        first: "Alex",
        name: "Beispiel Alex",
        class_id: 501,
        class_name: "10b",
        slot: 0,
        seed: 0,
        plan_shift: 0,
    },
    Kid {
        id: 1002,
        first: "Sam",
        name: "Beispiel Sam",
        class_id: 504,
        class_name: "7a",
        slot: 1,
        seed: 0x5a5a_0000,
        plan_shift: 2,
    },
];

/// Stand-ins for the other classes, so their timetables differ from the own one.
static OTHER_CLASSES: [Kid; 3] = [
    Kid {
        id: 0,
        first: "",
        name: "",
        class_id: 500,
        class_name: "10a",
        slot: 2,
        seed: 0x1111_0000,
        plan_shift: 1,
    },
    Kid {
        id: 0,
        first: "",
        name: "",
        class_id: 502,
        class_name: "10c",
        slot: 3,
        seed: 0x2222_0000,
        plan_shift: 3,
    },
    Kid {
        id: 0,
        first: "",
        name: "",
        class_id: 503,
        class_name: "9a",
        slot: 4,
        seed: 0x3333_0000,
        plan_shift: 4,
    },
];

fn class_kid(class_id: i64) -> Option<&'static Kid> {
    KIDS.iter()
        .chain(OTHER_CLASSES.iter())
        .find(|k| k.class_id == class_id)
}
const STUDENT_ID: i64 = 1001;
const CLASS_ID: i64 = 501;

const STUDENT_NAME: &str = "Beispiel Alex";
const PARENT_ID: i64 = 3001;
const PARENT_NAME: &str = "Beispiel Kim";

/// Other classes in the picker: (id, name, class teacher index into `SUBJECTS`).
const CLASSES: [(i64, &str, usize); 5] = [
    (501, "10b", 1),
    (500, "10a", 0),
    (502, "10c", 6),
    (503, "9a", 3),
    (504, "7a", 2),
];

/// Rooms: (short, long). The first ones are those of `SUBJECTS`.
const ROOMS: [(&str, &str); 13] = [
    ("204", "Klassenraum 10b"),
    ("BIO1", "Biologie-Fachraum"),
    ("CH1", "Chemie-Fachraum"),
    ("PH1", "Physik-Fachraum"),
    ("KU", "Kunstraum"),
    ("MU", "Musikraum"),
    ("TH", "Turnhalle"),
    ("PC1", "Computerraum 1"),
    ("A12", "Ausweichraum"),
    ("101", "Klassenraum"),
    ("102", "Klassenraum"),
    ("205", "Klassenraum"),
    ("Aula", "Aula"),
];

fn room_id(short: &str) -> i64 {
    300 + ROOMS.iter().position(|r| r.0 == short).unwrap_or(0) as i64
}

fn teacher_id(short: &str) -> i64 {
    match SUBJECTS.iter().position(|s| s.teacher.0 == short) {
        Some(i) => 100 + i as i64,
        None => 200 + SUBSTITUTES.iter().position(|s| s.0 == short).unwrap_or(0) as i64,
    }
}

/// Period grid: (name, start HHMM, end HHMM). Period 7 follows a lunch break.
const GRID: [(&str, u32, u32); 8] = [
    ("1", 800, 845),
    ("2", 850, 935),
    ("3", 955, 1040),
    ("4", 1045, 1130),
    ("5", 1150, 1235),
    ("6", 1240, 1325),
    ("7", 1415, 1500),
    ("8", 1505, 1550),
];

struct Subject {
    short: &'static str,
    long: &'static str,
    teacher: (&'static str, &'static str),
    room: &'static str,
    color: &'static str,
    topics: &'static [&'static str],
}

const SUBJECTS: &[Subject] = &[
    Subject {
        short: "D",
        long: "Deutsch",
        teacher: ("Mül", "Müller"),
        room: "204",
        color: "ff6b6b",
        topics: &[
            "Erörterung: Aufbau und Argumentation",
            "Lyrik der Romantik",
            "Kurzgeschichte: Merkmale",
            "Dramenanalyse Szene 3",
            "Grammatik: Konjunktiv II",
        ],
    },
    Subject {
        short: "M",
        long: "Mathematik",
        teacher: ("Sch", "Schneider"),
        room: "204",
        color: "4dabf7",
        topics: &[
            "Quadratische Funktionen",
            "Scheitelpunktform",
            "Trigonometrie im rechtwinkligen Dreieck",
            "Exponentielles Wachstum",
            "Wahrscheinlichkeit: Baumdiagramme",
        ],
    },
    Subject {
        short: "E",
        long: "Englisch",
        teacher: ("Web", "Weber"),
        room: "204",
        color: "ffa94d",
        topics: &[
            "Reported speech",
            "Short story: The Lottery",
            "Debate: social media",
            "Conditional sentences type III",
            "Vocabulary unit 4",
        ],
    },
    Subject {
        short: "Bio",
        long: "Biologie",
        teacher: ("Fis", "Fischer"),
        room: "BIO1",
        color: "69db7c",
        topics: &[
            "Zellatmung",
            "Mitose und Meiose",
            "Genetik: Mendelsche Regeln",
            "Ökosystem See",
            "Hormonsystem",
        ],
    },
    Subject {
        short: "Ch",
        long: "Chemie",
        teacher: ("Wag", "Wagner"),
        room: "CH1",
        color: "da77f2",
        topics: &[
            "Redoxreaktionen",
            "Säuren und Basen",
            "Titration (Praktikum)",
            "Alkane und Alkene",
            "Periodensystem",
        ],
    },
    Subject {
        short: "Ph",
        long: "Physik",
        teacher: ("Bec", "Becker"),
        room: "PH1",
        color: "748ffc",
        topics: &[
            "Ohmsches Gesetz",
            "Elektrische Leistung",
            "Induktion",
            "Radioaktivität",
            "Gleichförmige Bewegung",
        ],
    },
    Subject {
        short: "G",
        long: "Geschichte",
        teacher: ("Hof", "Hoffmann"),
        room: "204",
        color: "e599f7",
        topics: &[
            "Weimarer Republik",
            "Industrialisierung",
            "Kalter Krieg",
            "Französische Revolution",
            "Quellenanalyse",
        ],
    },
    Subject {
        short: "Ek",
        long: "Erdkunde",
        teacher: ("Koc", "Koch"),
        room: "204",
        color: "38d9a9",
        topics: &[
            "Klimazonen",
            "Plattentektonik",
            "Stadtentwicklung",
            "Globalisierung",
        ],
    },
    Subject {
        short: "Ku",
        long: "Kunst",
        teacher: ("Ric", "Richter"),
        room: "KU",
        color: "ffd43b",
        topics: &[
            "Perspektive zeichnen",
            "Farbenlehre",
            "Collage",
            "Bildanalyse Expressionismus",
        ],
    },
    Subject {
        short: "Mu",
        long: "Musik",
        teacher: ("Kle", "Klein"),
        room: "MU",
        color: "f783ac",
        topics: &[
            "Rhythmus und Takt",
            "Filmmusik",
            "Bandprojekt",
            "Musikgeschichte: Barock",
        ],
    },
    Subject {
        short: "Sp",
        long: "Sport",
        teacher: ("Wol", "Wolf"),
        room: "TH",
        color: "a9e34b",
        topics: &["Basketball", "Leichtathletik", "Geräteturnen", "Volleyball"],
    },
    Subject {
        short: "Inf",
        long: "Informatik",
        teacher: ("Neu", "Neumann"),
        room: "PC1",
        color: "3bc9db",
        topics: &[
            "Schleifen in Python",
            "Sortieralgorithmen",
            "Datenbanken: SQL",
            "Netzwerke",
        ],
    },
    Subject {
        short: "F",
        long: "Französisch",
        teacher: ("Sch2", "Schwarz"),
        room: "204",
        color: "ff922b",
        topics: &[
            "Passé composé",
            "Vocabulaire: la ville",
            "Lecture: Le Petit Prince",
            "Subjonctif",
        ],
    },
];

/// Substitute teachers.
const SUBSTITUTES: [(&str, &str); 3] = [
    ("Zim", "Zimmermann"),
    ("Krü", "Krüger"),
    ("Har", "Hartmann"),
];

/// Weekly plan, Monday..Friday, periods 1..8. Indices into `SUBJECTS`.
const PLAN: [[Option<usize>; 8]; 5] = {
    const D: Option<usize> = Some(0);
    const M: Option<usize> = Some(1);
    const E: Option<usize> = Some(2);
    const BIO: Option<usize> = Some(3);
    const CH: Option<usize> = Some(4);
    const PH: Option<usize> = Some(5);
    const G: Option<usize> = Some(6);
    const EK: Option<usize> = Some(7);
    const KU: Option<usize> = Some(8);
    const MU: Option<usize> = Some(9);
    const SP: Option<usize> = Some(10);
    const INF: Option<usize> = Some(11);
    const F: Option<usize> = Some(12);
    [
        [D, D, M, E, BIO, CH, None, SP],
        [E, M, G, G, PH, KU, None, None],
        [M, M, D, INF, INF, EK, None, None],
        [F, F, BIO, E, D, MU, SP, SP],
        [CH, PH, M, G, F, None, None, None],
    ]
};

const CLASSREG_REASONS: &[(&str, &str)] = &[
    ("Hausaufgaben vergessen", ""),
    ("Material vergessen", "Kein Taschenrechner dabei."),
    ("Verspätung", "10 Minuten zu spät."),
    ("Störung des Unterrichts", "Mehrfach ermahnt."),
    ("Positive Mitarbeit", "Sehr gute Präsentation!"),
];

const CLASS_EVENTS: &[(&str, &str)] = &[
    (
        "Belehrung",
        "Belehrung zum Verhalten im Fachraum durchgeführt.",
    ),
    ("Hinweis", "Elternbrief zur Klassenfahrt ausgeteilt."),
    ("Belehrung", "Brandschutzübung besprochen."),
];

const CLASSMATES: [(&str, &str); 6] = [
    ("Lena", "Hartwig"),
    ("Jonas", "Brandt"),
    ("Mia", "Lorenz"),
    ("Paul", "Seidel"),
    ("Emma", "Vogt"),
    ("Alex", "Beispiel"),
];

const NEWS: &[(&str, &str)] = &[
    (
        "Willkommen im Demo-Modus",
        "<p>Das ist ein <b>Demo-Konto</b>. Alle Daten sind erfunden und werden lokal erzeugt.</p>",
    ),
    (
        "Projektwoche",
        "<p>Die Anmeldung für die Projektwoche ist bis Freitag im Sekretariat möglich.</p>",
    ),
    (
        "Mensa",
        "<p>Die Mensa bleibt am Mittwoch wegen Renovierung geschlossen.</p>",
    ),
];

// ---------------------------------------------------------------------------
// Deterministic randomness
// ---------------------------------------------------------------------------

fn mix(mut x: u64) -> u64 {
    // splitmix64
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

/// Uniform in [0, 1) from a date and a salt.
fn roll(date: NaiveDate, salt: u64) -> f64 {
    let seed = (date.num_days_from_ce() as u64) << 16 ^ salt;
    (mix(seed) >> 11) as f64 / (1u64 << 53) as f64
}

fn pick<T>(items: &[T], date: NaiveDate, salt: u64) -> &T {
    &items[(roll(date, salt) * items.len() as f64) as usize % items.len()]
}

fn t(hhmm: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(hhmm / 100, hhmm % 100, 0).unwrap()
}

fn dt(date: NaiveDate, hhmm: u32) -> String {
    date.and_time(t(hhmm)).format("%Y-%m-%dT%H:%M").to_string()
}

fn days(start: NaiveDate, end: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    start.iter_days().take_while(move |d| *d <= end)
}

fn decode<T: DeserializeOwned>(v: Value) -> Result<T> {
    Ok(serde_json::from_value(v)?)
}

fn decode_data<T: DeserializeOwned>(v: Value) -> Result<T> {
    decode(v.get("data").cloned().unwrap_or(Value::Null))
}

// ---------------------------------------------------------------------------
// The simulated school calendar
// ---------------------------------------------------------------------------

/// School year containing `d`: mid-August to mid-July.
fn school_year(d: NaiveDate) -> (NaiveDate, NaiveDate) {
    let y = if d.month() >= 8 {
        d.year()
    } else {
        d.year() - 1
    };
    (
        NaiveDate::from_ymd_opt(y, 8, 17).unwrap(),
        NaiveDate::from_ymd_opt(y + 1, 7, 16).unwrap(),
    )
}

/// Fictional holidays: autumn, Christmas, winter, Easter-ish, Pentecost-ish.
fn holidays_of_year(y: i32) -> Vec<(&'static str, NaiveDate, NaiveDate)> {
    let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
    vec![
        ("Herbstferien", d(y, 10, 19), d(y, 10, 30)),
        ("Weihnachtsferien", d(y, 12, 23), d(y + 1, 1, 6)),
        ("Winterferien", d(y + 1, 2, 15), d(y + 1, 2, 19)),
        ("Osterferien", d(y + 1, 3, 29), d(y + 1, 4, 9)),
        ("Pfingstferien", d(y + 1, 5, 25), d(y + 1, 5, 28)),
    ]
}

fn holiday_on(date: NaiveDate) -> Option<(&'static str, NaiveDate, NaiveDate)> {
    let (start, _) = school_year(date);
    holidays_of_year(start.year())
        .into_iter()
        .find(|(_, s, e)| *s <= date && date <= *e)
}

/// A (possibly double) lesson on a given day, after merging equal consecutive periods.
#[derive(Clone)]
struct Lesson {
    date: NaiveDate,
    subject: usize,
    first_period: usize,
    last_period: usize,
    kid: &'static Kid,
}

impl Lesson {
    /// Period id: unique per class, date and period.
    fn id(&self, period: usize) -> i64 {
        to_untis_date(self.date) * 1000 + self.kid.slot * 100 + period as i64
    }
    /// The lesson (Unterricht) id: one per class and subject.
    fn lesson_id(&self) -> i64 {
        self.kid.slot * 100 + self.subject as i64 + 1
    }
    fn start(&self) -> u32 {
        GRID[self.first_period].1
    }
    fn end(&self) -> u32 {
        GRID[self.last_period].2
    }
    fn salt(&self) -> u64 {
        self.first_period as u64 * 7919 + self.kid.seed
    }
    fn subj(&self) -> &'static Subject {
        &SUBJECTS[self.subject]
    }
    /// What happens to this lesson: deterministic per date + period.
    fn change(&self) -> Change {
        let r = roll(self.date, self.salt() + 1);
        if self.is_exam() {
            Change::Exam
        } else if r < 0.05 {
            Change::Cancelled
        } else if r < 0.10 {
            Change::Substitution(*pick(&SUBSTITUTES, self.date, self.salt() + 2))
        } else if r < 0.14 {
            Change::RoomChange("A12")
        } else {
            Change::None
        }
    }
    /// About one exam every two weeks, never in Sport.
    fn is_exam(&self) -> bool {
        self.subject != 10 && self.subject != 8 && roll(self.date, self.salt() + 3) < 0.025
    }
    fn topic(&self) -> &'static str {
        let topics = self.subj().topics;
        let week = self.date.iso_week().week() as usize;
        topics[(week + self.first_period) % topics.len()]
    }
    /// Homework given in this lesson, due a week later.
    fn homework(&self) -> Option<(i64, String, NaiveDate)> {
        if self.subject == 10 || roll(self.date, self.salt() + 4) > 0.18 {
            return None;
        }
        let text = match self.subject {
            1 => format!(
                "Buch S. {} Nr. {}a–d",
                40 + self.date.day(),
                2 + self.first_period
            ),
            2 => "Workbook p. 34, ex. 3 + learn vocabulary".to_string(),
            12 => "Cahier p. 18, ex. 2".to_string(),
            _ => format!("Zusammenfassung: {}", self.topic()),
        };
        Some((self.id(self.first_period), text, self.date + Days::new(7)))
    }
}

#[derive(Clone, Copy)]
enum Change {
    None,
    Cancelled,
    Substitution((&'static str, &'static str)),
    RoomChange(&'static str),
    Exam,
}

fn lessons_on(date: NaiveDate, kid: &'static Kid) -> Vec<Lesson> {
    let wd = date.weekday().num_days_from_monday() as usize;
    // No lessons on weekends, in holidays, or in the summer break between school years.
    if wd >= 5 || holiday_on(date).is_some() || date < school_year(date).0 {
        return vec![];
    }
    let mut out: Vec<Lesson> = Vec::new();
    for (p, subj) in PLAN[(wd + kid.plan_shift) % 5].iter().enumerate() {
        let Some(s) = *subj else { continue };
        match out.last_mut() {
            Some(l) if l.subject == s && l.last_period + 1 == p => l.last_period = p,
            _ => out.push(Lesson {
                date,
                subject: s,
                first_period: p,
                last_period: p,
                kid,
            }),
        }
    }
    out
}

fn element(kind: &str, short: &str, long: &str, status: &str) -> Value {
    json!({
        "displayName": short, "displayNameLabel": "NAME", "shortName": short,
        "longName": long, "status": status, "type": kind,
    })
}

/// One grid entry in `timetable/entries` format.
fn grid_entry(l: &Lesson) -> Value {
    let s = l.subj();
    let change = l.change();
    let teacher = match change {
        Change::Substitution((short, long)) => json!([{
            "current": element("TEACHER", short, long, "ADDED"),
            "removed": element("TEACHER", s.teacher.0, s.teacher.1, "REMOVED"),
        }]),
        _ => {
            json!([{ "current": element("TEACHER", s.teacher.0, s.teacher.1, "REGULAR"), "removed": null }])
        }
    };
    let room = match change {
        Change::RoomChange(new) => json!([{
            "current": element("ROOM", new, "Ausweichraum", "ADDED"),
            "removed": element("ROOM", s.room, s.room, "REMOVED"),
        }]),
        _ => json!([{ "current": element("ROOM", s.room, s.room, "REGULAR"), "removed": null }]),
    };
    let (status, kind, subst_text, info) = match change {
        Change::Cancelled => ("CANCELLED", "NORMAL_TEACHING_PERIOD", "Entfall", None),
        Change::Substitution(_) => ("CHANGED", "NORMAL_TEACHING_PERIOD", "Vertretung", None),
        Change::RoomChange(_) => ("CHANGED", "NORMAL_TEACHING_PERIOD", "Raumänderung", None),
        Change::Exam => (
            "REGULAR",
            "EXAM",
            "",
            Some(format!("Klassenarbeit {}", s.long)),
        ),
        Change::None => ("REGULAR", "NORMAL_TEACHING_PERIOD", "", None),
    };
    let ids: Vec<i64> = (l.first_period..=l.last_period).map(|p| l.id(p)).collect();
    let mut icons = vec![];
    if l.homework().is_some() {
        icons.push("HOMEWORK");
    }
    json!({
        "ids": ids,
        "duration": { "start": dt(l.date, l.start()), "end": dt(l.date, l.end()) },
        "type": kind,
        "status": status,
        "statusDetail": null,
        "color": s.color,
        "name": null,
        "lessonText": "",
        "lessonInfo": info,
        "substitutionText": subst_text,
        "notesAll": "",
        "icons": icons,
        "texts": [],
        "layoutStartPosition": 0,
        "layoutWidth": 1000,
        "layoutGroup": 1,
        "position1": teacher,
        "position2": [{ "current": element("SUBJECT", s.short, s.long, "REGULAR"), "removed": null }],
        "position3": room,
        "position4": [{ "current": element("CLASS", l.kid.class_name, l.kid.class_name, "REGULAR"), "removed": null }],
        "position5": null, "position6": null, "position7": null,
    })
}

/// `keep` selects lessons for teacher/room timetables; `None` is the whole class
/// (including all-day events).
fn timetable_json(
    start: NaiveDate,
    end: NaiveDate,
    kid: &'static Kid,
    keep: Option<&dyn Fn(&Lesson) -> bool>,
) -> Value {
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
            // A class trip once in a while as an all-day entry.
            let day_entries = if keep.is_none() && d.weekday() == Weekday::Fri && roll(d, 99 + kid.seed) < 0.15 && holiday_on(d).is_none() {
                json!([{
                    "ids": [to_untis_date(d) * 100 + 99], "type": "EVENT", "status": "REGULAR",
                    "color": "ffc078", "name": "Exkursion Naturkundemuseum", "lessonText": "",
                    "duration": { "start": dt(d, 800), "end": dt(d, 1325) },
                }])
            } else {
                json!([])
            };
            let mut lessons = lessons_on(d, kid);
            if let Some(keep) = keep {
                lessons.retain(|l| keep(l));
            }
            json!({
                "date": d.format("%Y-%m-%d").to_string(),
                "status": if lessons.is_empty() && holiday_on(d).is_none() { "NO_DATA" } else { "REGULAR" },
                "gridEntries": lessons.iter().map(grid_entry).collect::<Vec<_>>(),
                "dayEntries": day_entries,
                "backEntries": back,
            })
        })
        .collect();
    json!({ "format": 1, "days": days, "errors": [] })
}

fn all_lessons(
    start: NaiveDate,
    end: NaiveDate,
    kid: &'static Kid,
) -> impl Iterator<Item = Lesson> {
    days(start, end).flat_map(move |d| lessons_on(d, kid))
}

/// Teacher actually giving the lesson (after a substitution).
fn actual_teacher(l: &Lesson) -> &'static str {
    match l.change() {
        Change::Substitution((short, _)) => short,
        _ => l.subj().teacher.0,
    }
}

/// Room actually used (after a room change).
fn actual_room(l: &Lesson) -> &'static str {
    match l.change() {
        Change::RoomChange(room) => room,
        _ => l.subj().room,
    }
}

// ---------------------------------------------------------------------------
// Messages (the inbox list and the detail view share these)
// ---------------------------------------------------------------------------

struct DemoMessage {
    id: i64,
    subject: &'static str,
    sender: (i64, &'static str),
    /// Days before today, and time of day.
    sent: (u64, u32),
    read: bool,
    reply: bool,
    preview: &'static str,
    body: &'static str,
    /// Name of the inline (blob) attachment.
    attachment: Option<&'static str>,
}

const MESSAGES: [DemoMessage; 3] = [
    DemoMessage {
        id: 3,
        subject: "Exkursion Naturkundemuseum",
        sender: (11, "Fischer"),
        sent: (1, 1612),
        read: false,
        reply: false,
        preview: "Liebe Klasse 10b, für die Exkursion am Freitag treffen wir uns um 7:45 Uhr am Haupteingang …",
        body: "<p>Liebe Klasse 10b,</p>\
               <p>für die Exkursion am Freitag treffen wir uns um 7:45 Uhr am Haupteingang. \
               Wir fahren gemeinsam mit dem Bus und sind gegen 13:30 Uhr zurück.</p>\
               <p>Bitte denkt an festes Schuhwerk, etwas zu trinken und euer Biologieheft. \
               Der Elternbrief mit allen Details hängt an; bitte bis Mittwoch unterschrieben abgeben.</p>\
               <p>Viele Grüße<br>F. Fischer</p>",
        attachment: Some("Elternbrief_Exkursion.pdf"),
    },
    DemoMessage {
        id: 2,
        subject: "Nachschreibtermin Mathematik",
        sender: (12, "Schneider"),
        sent: (4, 945),
        read: true,
        reply: false,
        preview: "Der Nachschreibtermin für die Klassenarbeit findet am Dienstag in der 7. Stunde statt.",
        body: "<p>Hallo zusammen,</p>\
               <p>der Nachschreibtermin für die Klassenarbeit findet am Dienstag in der 7. Stunde statt, \
               Raum 204. Bitte bringt Taschenrechner und Geodreieck mit.</p>\
               <p>Wer fehlt, braucht ein ärztliches Attest.</p>\
               <p>Viele Grüße<br>S. Schneider</p>",
        attachment: None,
    },
    DemoMessage {
        id: 1,
        subject: "Re: Referat Thema",
        sender: (13, "Hoffmann"),
        sent: (9, 1830),
        read: true,
        reply: true,
        preview: "Das Thema passt gut. Bitte denk an die Quellenangaben.",
        body: "<p>Das Thema passt gut. Bitte denk an die Quellenangaben.</p>\
               <p>Für das Referat hast du 10 Minuten, danach gibt es Zeit für Fragen. \
               Schick mir die Folien bitte bis zum Vortag.</p>\
               <p>Viele Grüße<br>H. Hoffmann</p>",
        attachment: None,
    },
];

/// A minimal one-page PDF (Helvetica, WinAnsi) with a title and a few lines.
fn demo_pdf(title: &str, lines: &[&str]) -> Vec<u8> {
    fn esc(s: &str) -> String {
        s.chars()
            .map(|c| match c {
                '(' | ')' | '\\' => format!("\\{c}"),
                'ä' => "\\344".into(),
                'ö' => "\\366".into(),
                'ü' => "\\374".into(),
                'Ä' => "\\304".into(),
                'Ö' => "\\326".into(),
                'Ü' => "\\334".into(),
                'ß' => "\\337".into(),
                c if c.is_ascii() && !c.is_ascii_control() => c.to_string(),
                _ => "?".into(),
            })
            .collect()
    }
    let mut content = format!(
        "BT /F1 18 Tf 72 770 Td ({}) Tj /F1 11 Tf 16 TL 0 -12 Td",
        esc(title)
    );
    for l in lines {
        content += &format!(" ({}) '", esc(l));
    }
    content += " ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] \
         /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>"
            .to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_string(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = vec![];
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let xref = pdf.len();
    pdf += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for o in offsets {
        pdf += &format!("{o:010} 00000 n \n");
    }
    pdf += &format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    pdf.into_bytes()
}

// ---------------------------------------------------------------------------
// Backend
// ---------------------------------------------------------------------------

/// The demo account: a student ([`Demo::new`]), a parent with two children
/// ([`Demo::parent`]) or a teacher ([`Demo::teacher`]).
pub struct Demo {
    session: Session,
    today: NaiveDate,
    parent: bool,
    teacher: bool,
    /// Index into `KIDS` of the student whose data is shown.
    kid: usize,
    /// Teacher: class registers the session has opened, with the user's changes, keyed
    /// by the lesson's first period id.
    registers: HashMap<i64, crate::teacher::LessonRegister>,
    next_id: i64,
    /// Teacher: grade books, exams and excuses changed in this session.
    tstate: teacher::TeacherState,
}

impl Default for Demo {
    fn default() -> Self {
        Self::new(chrono::Local::now().date_naive())
    }
}

impl Demo {
    /// A student account. `today` anchors relative data (news, inbox dates).
    pub fn new(today: NaiveDate) -> Self {
        Self {
            session: Session {
                session_id: "demo".into(),
                person_type: ElementType::Student as i64,
                person_id: STUDENT_ID,
                klasse_id: CLASS_ID,
            },
            today,
            parent: false,
            teacher: false,
            kid: 0,
            registers: HashMap::new(),
            next_id: 0,
            tstate: Default::default(),
        }
    }

    /// A teacher account (person type 2): Schneider, who teaches maths in 10a, 10b,
    /// 10c and 9a and is the class teacher of 10b. Class registers can be edited; the
    /// changes last for the session.
    pub fn teacher(today: NaiveDate) -> Self {
        Self {
            session: Session {
                session_id: "demo".into(),
                person_type: ElementType::Teacher as i64,
                person_id: TEACHER_ID,
                klasse_id: CLASS_ID,
            },
            today,
            parent: false,
            teacher: true,
            kid: 0,
            registers: HashMap::new(),
            next_id: 0,
            tstate: Default::default(),
        }
    }

    /// A parent account (person type 12) with two children in different classes, to
    /// exercise [`Backend::students`] / [`Backend::set_active_student`]. The first child
    /// is active.
    pub fn parent(today: NaiveDate) -> Self {
        Self {
            session: Session {
                session_id: "demo".into(),
                person_type: PARENT,
                person_id: PARENT_ID,
                klasse_id: 0,
            },
            today,
            parent: true,
            teacher: false,
            kid: 0,
            registers: HashMap::new(),
            next_id: 0,
            tstate: Default::default(),
        }
    }

    fn kid(&self) -> &'static Kid {
        &KIDS[self.kid]
    }

    fn attachment_for(hw_id: i64, subject: usize) -> Value {
        if subject == 3 {
            json!([{ "id": hw_id, "name": "Arbeitsblatt_Biologie.pdf", "downloadUrl": format!("demo://homework/{hw_id}") }])
        } else {
            json!([])
        }
    }
}

impl Backend for Demo {
    fn session(&self) -> Option<&Session> {
        Some(&self.session)
    }

    /// `api/rest/view/v1/app/data`
    async fn app_data(&mut self) -> Result<AppData> {
        let (sy_start, sy_end) = school_year(self.today);
        let holidays: Vec<Value> = holidays_of_year(sy_start.year())
            .into_iter()
            .enumerate()
            .map(|(i, (name, s, e))| {
                json!({
                    "id": i + 1, "name": name, "bookable": false,
                    "start": format!("{}T00:00:00", s), "end": format!("{}T23:59:59", e),
                })
            })
            .collect();
        let (role, person, students) = if self.parent {
            let kids: Vec<Value> = KIDS
                .iter()
                .map(|k| json!({ "id": k.id, "displayName": k.name, "imageUrl": null }))
                .collect();
            (
                "LEGAL_GUARDIAN",
                json!({ "id": PARENT_ID, "displayName": PARENT_NAME, "imageUrl": null }),
                kids,
            )
        } else if self.teacher {
            (
                "TEACHER",
                json!({ "id": TEACHER_ID, "displayName": TEACHER_NAME, "imageUrl": null }),
                vec![],
            )
        } else {
            (
                "STUDENT",
                json!({ "id": STUDENT_ID, "displayName": STUDENT_NAME, "imageUrl": null }),
                vec![],
            )
        };
        decode(json!({
            "currentSchoolYear": {
                "id": sy_start.year(),
                "name": format!("{}/{}", sy_start.year(), sy_end.year()),
                "dateRange": { "start": sy_start.to_string(), "end": sy_end.to_string() },
            },
            "departments": [{ "id": 1, "displayName": "Gymnasium" }],
            "holidays": holidays,
            "permissions": [
                "TT_VIEW:R:1:ASSIGNED", "TT_VIEW:R:5:ASSIGNED", "TT_VIEW:R:2:ALL", "TT_VIEW:R:4:ALL",
                "LESSONTOPIC:R:0:ALL", "CLASSSERVICE:R:0:ASSIGNED", "EXAMINATION:R:0:ASSIGNED",
                "HOMEWORK:R:0:ALL", "PERFORMANCEASSESSMENT:R:0:ASSIGNED", "STUDABS:R:0:ALL",
                "CLASSEVENT:R:0:ASSIGNED", "OFFICEHOURS:R:0:ALL",
            ],
            "tenant": { "id": "0", "name": "demo", "displayName": DEMO_SCHOOL },
            "user": {
                "id": 1, "name": "demo", "email": "", "locale": "de",
                "roles": [role],
                "person": person,
                "students": students,
                "permissions": { "views": [
                    "TODAY", "TIMETABLE_NEW_STUDENTS_MY", "TIMETABLE_NEW_CLASSES", "TIMETABLE_TEACHERS",
                    "TIMETABLE_NEW_ROOMS", "STUDENT_EXAMS", "STUDENT_GRADES", "STUDENTABSENCES",
                    "STUDENT_CLASS_SERVICES", "STUDENT_HOMEWORK", "STUDENT_CLASSREG_ENTRIES",
                    "STUDENT_CONTACT_HOURS", "MESSAGES", "PROFILE",
                ]},
            },
        }))
    }

    /// JSON-RPC `getTimegridUnits`: same grid Monday to Friday.
    async fn timegrid(&mut self) -> Result<Vec<TimegridDay>> {
        let units: Vec<Value> = GRID
            .iter()
            .map(|(n, s, e)| json!({ "name": n, "startTime": s, "endTime": e }))
            .collect();
        decode(Value::Array(
            (2..=6)
                .map(|day| json!({ "day": day, "timeUnits": units }))
                .collect(),
        ))
    }

    /// `api/rest/view/v1/timetable/entries`. Own/child and class timetables are whole
    /// classes; teacher, room and subject timetables show the own class's lessons with
    /// that teacher/room/subject.
    async fn timetable(
        &mut self,
        kind: ElementType,
        id: i64,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Timetable> {
        let kid = self.kid();
        let json = match kind {
            ElementType::Teacher if self.teacher && id == TEACHER_ID => {
                teacher::timetable_json(start, end)
            }
            _ if id == self.session.person_id => timetable_json(start, end, kid, None),
            ElementType::Student => {
                let k = KIDS.iter().find(|k| k.id == id).unwrap_or(kid);
                timetable_json(start, end, k, None)
            }
            ElementType::Class => match class_kid(id) {
                Some(k) => timetable_json(start, end, k, None),
                None => timetable_json(start, end, kid, Some(&|_| false)),
            },
            ElementType::Teacher => timetable_json(
                start,
                end,
                kid,
                Some(&|l| teacher_id(actual_teacher(l)) == id),
            ),
            ElementType::Room => {
                timetable_json(start, end, kid, Some(&|l| room_id(actual_room(l)) == id))
            }
            ElementType::Subject => {
                timetable_json(start, end, kid, Some(&|l| l.subject as i64 == id))
            }
        };
        decode(json)
    }

    /// `api/rest/view/v2/calendar-entry/detail` with `homeworkOption=DUE`: like the
    /// server, homework due and homework given that day both arrive in `homeworks`.
    async fn lesson_detail(
        &mut self,
        _kind: ElementType,
        _id: i64,
        start: NaiveDateTime,
        _end: NaiveDateTime,
    ) -> Result<CalendarDetail> {
        let date = start.date();
        let hhmm = to_untis_time(start.time()) as u32;
        // The teacher's lessons are in several classes.
        let candidates = if self.teacher {
            teacher::lessons_of_teacher(date)
        } else {
            lessons_on(date, self.kid())
        };
        let Some(l) = candidates
            .into_iter()
            .find(|l| l.start() == hhmm)
        else {
            return decode(json!({ "calendarEntries": [] }));
        };
        let kid = l.kid;
        let s = l.subj();
        let change = l.change();
        let homework = |subject: usize, (id, text, due): (i64, String, NaiveDate)| {
            json!({
                "id": id, "text": text, "remark": null, "completed": due < self.today,
                "dateTime": format!("{}T00:00:00", due - Days::new(7)),
                "dueDateTime": format!("{due}T23:59:00"),
                "attachments": Demo::attachment_for(id, subject),
            })
        };
        let mut homeworks: Vec<Value> = all_lessons(date - Days::new(7), date - Days::new(1), kid)
            .filter(|p| p.subject == l.subject)
            .filter_map(|p| p.homework())
            .filter(|(_, _, due)| *due == date)
            .map(|h| homework(l.subject, h))
            .collect();
        homeworks.extend(l.homework().map(|h| homework(l.subject, h)));
        let teacher = match change {
            Change::Substitution((short, long)) => json!({
                "id": teacher_id(short), "displayName": short, "shortName": short, "longName": long, "status": "SUBSTITUTED",
            }),
            _ => json!({
                "id": teacher_id(s.teacher.0), "displayName": s.teacher.0, "shortName": s.teacher.0,
                "longName": s.teacher.1, "status": "REGULAR",
            }),
        };
        let room = actual_room(&l);
        let singles: Vec<Value> = (l.first_period..=l.last_period)
            .map(|p| json!({
                "id": l.id(p),
                "startDateTime": dt(date, GRID[p].1),
                "endDateTime": dt(date, GRID[p].2),
                "teachingContent": if matches!(change, Change::Cancelled) { Value::Null } else { l.topic().into() },
            }))
            .collect();
        let mut v = json!({ "calendarEntries": [{
            "id": l.id(l.first_period),
            "lesson": { "lessonId": l.lesson_id() },
            "startDateTime": dt(date, l.start()),
            "endDateTime": dt(date, l.end()),
            "type": if matches!(change, Change::Exam) { "EXAM" } else { "NORMAL_TEACHING_PERIOD" },
            "status": if matches!(change, Change::Cancelled) { "CANCELLED" } else { "TAKING_PLACE" },
            "color": s.color,
            "subject": { "id": l.subject, "displayName": s.short, "shortName": s.short, "longName": s.long },
            "teachers": [teacher],
            "rooms": [{ "id": room_id(room), "displayName": room, "shortName": room, "longName": room, "status": "REGULAR" }],
            "klasses": [{ "id": kid.class_id, "displayName": kid.class_name, "shortName": kid.class_name, "longName": kid.class_name }],
            "subType": { "id": 1, "displayName": "Unterricht" },
            "teachingContent": if matches!(change, Change::Cancelled) { Value::Null } else { l.topic().into() },
            "lessonInfo": if matches!(change, Change::Exam) { Value::from(format!("Klassenarbeit {}", s.long)) } else { Value::Null },
            "notesAll": if roll(date, l.salt() + 5) < 0.2 { Value::from("Bitte Atlas mitbringen.") } else { Value::Null },
            "substText": match change {
                Change::Substitution(_) => Value::from("Vertretung"),
                Change::Cancelled => Value::from("Entfall"),
                _ => Value::Null,
            },
            "homeworks": homeworks,
            "exam": if matches!(change, Change::Exam) { json!({ "name": format!("Klassenarbeit {}", s.long) }) } else { Value::Null },
            "singleEntries": singles,
            "previousId": null,
            "nextId": null,
        }]});
        // The teacher may change notes, the video link and the room; show their changes.
        if self.teacher && let Some(e) = v.pointer_mut("/calendarEntries/0") {
            e["permissions"] = json!(["ACCESS_CLASS_REGISTER", "WRITE_TEACHING_CONTENT", "WRITE_HOMEWORK",
                "WRITE_STUD_ABSENCE", "WRITE_NOTES_ALL", "WRITE_NOTES_STAFF", "WRITE_VIDEO_CALL", "EDIT_ROOM",
                "CREATE_EXAM", "EDIT_EXAM"]);
            // The register's Lehrstoff and the homework given in it this session.
            if let Some(reg) = self.registers.get(&l.id(l.first_period)) {
                e["teachingContent"] = json!(reg.topic);
                let list = e["homeworks"].as_array_mut().map(std::mem::take).unwrap_or_default();
                let mut list: Vec<Value> = list
                    .into_iter()
                    .filter(|h| {
                        let id = h["id"].as_i64().unwrap_or(0);
                        // Given in this lesson but deleted in the register: drop it.
                        let given_here = h["dateTime"].as_str().is_some_and(|d| d.starts_with(&date.to_string()));
                        !given_here || reg.homework.iter().any(|x| x.id == id)
                    })
                    .collect();
                for h in &reg.homework {
                    if !list.iter().any(|x| x["id"].as_i64() == Some(h.id)) {
                        list.push(json!({
                            "id": h.id, "text": h.text, "remark": null, "completed": false,
                            "dateTime": format!("{}T00:00:00", h.start_date),
                            "dueDateTime": format!("{}T23:59:00", h.end_date),
                            "attachments": [],
                        }));
                    }
                }
                e["homeworks"] = Value::Array(list);
            }
            if let Some(u) = self.tstate.lessons.get(&l.id(l.first_period)) {
                if let Some(n) = &u.notes_all {
                    e["notesAll"] = json!(n);
                }
                if let Some(n) = &u.notes_staff {
                    e["notesStaff"] = json!(n);
                }
                if let Some(url) = &u.video_url {
                    e["videoCall"] = json!({ "isActive": !url.is_empty(), "videoCallUrl": url });
                }
                if let Some(ids) = &u.room_ids {
                    e["rooms"] = ids
                        .iter()
                        .filter_map(|id| ROOMS.iter().find(|r| room_id(r.0) == *id))
                        .map(|(short, long)| json!({ "id": room_id(short), "displayName": short, "shortName": short, "longName": long, "status": "SUBSTITUTION" }))
                        .collect();
                }
            }
        }
        let mut detail: CalendarDetail = decode(v)?;
        detail.split_given_homework();
        Ok(detail)
    }

    /// `api/homeworks/lessons`
    async fn homework(&mut self, start: NaiveDate, end: NaiveDate) -> Result<HomeworkData> {
        let kid = self.kid();
        let mut homeworks = vec![];
        let mut lessons = vec![];
        let mut records = vec![];
        // Homework is listed if its due date falls within the range.
        for l in all_lessons(start - Days::new(7), end, kid) {
            let Some((id, text, due)) = l.homework() else {
                continue;
            };
            if due < start || due > end {
                continue;
            }
            let lesson_id = l.lesson_id();
            homeworks.push(json!({
                "id": id, "lessonId": lesson_id, "date": to_untis_date(l.date),
                "dueDate": to_untis_date(due), "text": text, "remark": "",
                "completed": due < self.today, "attachments": Demo::attachment_for(id, l.subject),
            }));
            records
                .push(json!({ "homeworkId": id, "teacherId": lesson_id, "elementIds": [kid.id] }));
        }
        for (i, s) in SUBJECTS.iter().enumerate() {
            lessons.push(json!({ "id": kid.slot * 100 + i as i64 + 1, "subject": s.short, "lessonType": "Unterricht" }));
        }
        let teachers: Vec<Value> = SUBJECTS
            .iter()
            .enumerate()
            .map(|(i, s)| json!({ "id": kid.slot * 100 + i as i64 + 1, "name": s.teacher.0 }))
            .collect();
        decode_data(json!({ "data": {
            "homeworks": homeworks, "lessons": lessons, "records": records, "teachers": teachers,
        }}))
    }

    /// `api/exams`
    async fn exams(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<Exam>> {
        let kid = self.kid();
        let exams: Vec<Value> = all_lessons(start, end, kid)
            .filter(|l| l.is_exam())
            .map(|l| {
                let s = l.subj();
                json!({
                    "id": l.id(l.first_period),
                    "examType": "KA",
                    "name": format!("{} Klassenarbeit", s.short),
                    "studentClass": [kid.class_name],
                    "assignedStudents": [{ "klasse": { "id": kid.class_id, "name": kid.class_name }, "displayName": kid.name, "id": kid.id }],
                    "examDate": to_untis_date(l.date),
                    "startTime": l.start(),
                    "endTime": l.end(),
                    "subject": s.short,
                    "teachers": [s.teacher.0],
                    "rooms": [s.room],
                    "text": format!("Thema: {}", l.topic()),
                    "grade": "",
                })
            })
            .collect();
        let v: Value = json!({ "data": { "exams": exams } });
        decode(v["data"]["exams"].clone())
    }

    /// `api/classreg/absences/students`
    async fn absences(&mut self, start: NaiveDate, end: NaiveDate) -> Result<AbsenceData> {
        let kid = self.kid();
        let absences: Vec<Value> = days(start, end.min(self.today))
            .filter(|d| !lessons_on(*d, kid).is_empty() && roll(*d, 501 + kid.seed) < 0.04)
            .enumerate()
            .map(|(i, d)| {
                let ls = lessons_on(d, kid);
                let whole_day = roll(d, 502) < 0.6;
                let (from, to) = if whole_day {
                    (ls[0].start(), ls.last().unwrap().end())
                } else {
                    let l = &ls[(roll(d, 503) * ls.len() as f64) as usize % ls.len()];
                    (l.start(), l.end())
                };
                let age = (self.today - d).num_days();
                let (excused, status) = match age {
                    a if a > 10 => (true, "entschuldigt"),
                    a if a > 3 && roll(d, 504) < 0.5 => (false, "nicht entschuldigt"),
                    _ => (false, "offen"),
                };
                json!({
                    "id": i + 1, "startDate": to_untis_date(d), "endDate": to_untis_date(d),
                    "startTime": from, "endTime": to,
                    "createDate": d.and_time(t(800)).and_utc().timestamp_millis(),
                    "lastUpdate": d.and_time(t(800)).and_utc().timestamp_millis(),
                    "createdUser": SUBJECTS[ls[0].subject].teacher.0, "updatedUser": "",
                    "reasonId": 0, "reason": if whole_day { "Krankheit" } else { "Arzttermin" },
                    "text": "", "interruptions": [], "canEdit": false, "studentName": kid.name,
                    "excuseStatus": status, "isExcused": excused,
                    "excuse": null,
                })
            })
            .collect();
        decode_data(json!({ "data": {
            "absences": absences, "absenceReasons": [], "excuseStatuses": null,
            "showAbsenceReasonChange": false, "showCreateAbsence": false,
        }}))
    }

    /// `api/classreg/classregevents`
    async fn classreg_events(
        &mut self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<ClassRegEvent>> {
        let kid = self.kid();
        let mut rows = vec![];
        for d in days(start, end.min(self.today)) {
            let ls = lessons_on(d, kid);
            if ls.is_empty() {
                continue;
            }
            let l = &ls[(roll(d, 601) * ls.len() as f64) as usize % ls.len()];
            let s = l.subj();
            if roll(d, 602 + kid.seed) < 0.07 {
                let (reason, text) = pick(CLASSREG_REASONS, d, 603);
                rows.push(json!({
                    "id": rows.len() + 1, "createDate": to_untis_date(d), "createTime": l.end(),
                    "creatorName": s.teacher.0, "elemType": "STUDENT", "elementName": kid.first,
                    "categoryName": null, "eventReasonName": reason, "subjectName": s.short,
                    "text": text, "canConfirm": false, "confirmedByUserName": null, "confirmedByDateTime": null,
                }));
            }
            if roll(d, 604 + kid.seed) < 0.04 {
                let (cat, text) = pick(CLASS_EVENTS, d, 605);
                rows.push(json!({
                    "id": rows.len() + 1, "createDate": to_untis_date(d), "createTime": l.start(),
                    "creatorName": s.teacher.0, "elemType": "CLASS", "elementName": kid.class_name,
                    "categoryName": cat, "eventReasonName": null, "subjectName": s.short,
                    "text": text, "canConfirm": false, "confirmedByUserName": null, "confirmedByDateTime": null,
                }));
            }
        }
        let data: ClassRegEventData = decode_data(json!({ "data": { "rows": rows } }))?;
        Ok(data.rows)
    }

    /// `api/classreg/classservices`
    async fn class_services(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<ClassRole>> {
        let kid = self.kid();
        let (sy_start, sy_end) = school_year(start);
        let mut roles = vec![];
        // The last classmate is the student themself.
        let person = |i: usize| match CLASSMATES[i % CLASSMATES.len()] {
            (_, long) if i % CLASSMATES.len() == 5 => (kid.first, long),
            p => p,
        };
        let klasse = json!({ "id": kid.class_id, "name": kid.class_name });
        for (i, label) in [(0, "Klassensprecher"), (1, "Stellv. Klassensprecher")] {
            let (fore, long) = person(i + kid.slot as usize);
            roles.push(json!({
                "id": roles.len() + 1, "personId": 2000 + i, "foreName": fore, "longName": long,
                "duty": { "id": i + 1, "label": label }, "klasse": klasse,
                "startDate": to_untis_date(sy_start), "endDate": to_untis_date(sy_end), "text": "",
            }));
        }
        // Weekly rotating duties.
        let mut week = start - Days::new(start.weekday().num_days_from_monday() as u64);
        while week <= end {
            let n = week.iso_week().week() as usize + kid.slot as usize;
            for (k, label) in [(0, "Tafeldienst"), (1, "Ordnungsdienst")] {
                let idx = (n * 2 + k) % CLASSMATES.len();
                let (fore, long) = person(idx);
                roles.push(json!({
                    "id": roles.len() + 1,
                    "personId": if idx == 5 { kid.id } else { 2000 + idx as i64 },
                    "foreName": fore, "longName": long,
                    "duty": { "id": 3 + k, "label": label }, "klasse": klasse,
                    "startDate": to_untis_date(week), "endDate": to_untis_date(week + Days::new(4)), "text": "",
                }));
            }
            week = week + Days::new(7);
        }
        let data: ClassServiceData = decode_data(json!({ "data": {
            "classRoles": roles, "personKlasseMap": { kid.id.to_string(): kid.class_id },
        }}))?;
        Ok(data.class_roles)
    }

    /// `api/classreg/grade/gradeList`: German 1–6 scale.
    async fn grades(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<GradeEntry>> {
        const MARKS: [(&str, f64); 9] = [
            ("1", 1.0),
            ("1-", 1.3),
            ("2+", 1.7),
            ("2", 2.0),
            ("2-", 2.3),
            ("3+", 2.7),
            ("3", 3.0),
            ("3-", 3.3),
            ("4", 4.0),
        ];
        let kid = self.kid();
        let rows: Vec<Value> = all_lessons(start, end.min(self.today), kid)
            .filter(|l| l.is_exam() || (l.subject != 10 && roll(l.date, l.salt() + 700) < 0.03))
            .enumerate()
            .map(|(i, l)| {
                let s = l.subj();
                let (name, value) = *pick(&MARKS, l.date, l.salt() + 701);
                let (ty, long) = if l.is_exam() { ("KA", "Klassenarbeit") } else { ("SM", "Sonstige Mitarbeit") };
                json!({
                    "subject": s.short, "personId": kid.id,
                    "grade": {
                        "id": i + 1, "date": to_untis_date(l.date + Days::new(10)), "text": "",
                        "mark": { "id": i + 1, "name": name, "markValue": (value * 100.0) as i64, "markDisplayValue": value },
                        "exam": { "id": i + 1, "name": format!("{} {}", long, s.short), "date": to_untis_date(l.date) },
                        "examType": { "id": 1, "name": ty, "longname": long },
                    },
                })
            })
            .collect();
        decode_data(json!({ "data": rows }))
    }

    /// `api/public/news/newsWidgetData`
    async fn news(&mut self, date: NaiveDate) -> Result<NewsData> {
        let n = 1 + (roll(date, 800) * (NEWS.len() - 1) as f64) as usize;
        let msgs: Vec<Value> = NEWS
            .iter()
            .take(n + 1)
            .enumerate()
            .map(|(i, (subject, text))| json!({
                "id": i + 1, "subject": subject, "text": text, "isExpanded": true, "attachments": [],
            }))
            .collect();
        decode_data(json!({ "data": {
            "messagesOfDay": msgs, "systemMessage": null, "rssUrl": "",
        }}))
    }

    /// `api/rest/view/v1/messages`
    async fn inbox(&mut self) -> Result<Inbox> {
        let msgs: Vec<Value> = MESSAGES
            .iter()
            .map(|m| {
                json!({
                    "id": m.id, "subject": m.subject, "isMessageRead": m.read,
                    "contentPreview": m.preview, "hasAttachments": m.attachment.is_some(),
                    "isReply": m.reply, "isReplyAllowed": true, "allowMessageDeletion": true,
                    "sender": { "userId": m.sender.0, "displayName": m.sender.1, "imageUrl": "", "className": "" },
                    "sentDateTime": self.sent_at(m),
                })
            })
            .collect();
        decode(json!({ "incomingMessages": msgs }))
    }

    /// `api/rest/view/v1/timetable/{menu,filter}`: four other classes, the subject and
    /// substitute teachers, and rooms (the demo allows rooms). Parents also get the children.
    async fn timetable_elements(&mut self) -> Result<Vec<TimetableElement>> {
        let kid = self.kid();
        let r = |id: i64, short: &str, long: &str| json!({ "id": id, "displayName": short, "shortName": short, "longName": long });
        let mut out = vec![];
        if self.parent {
            let students: TimetableFilter = decode(json!({
                "resourceType": "STUDENT", "preSelected": r(kid.id, kid.name, kid.name),
                "students": KIDS.iter().map(|k| json!({
                    "student": r(k.id, k.name, k.name), "imageUrl": null, "assignmentGroups": [],
                    "classes": [{ "class": r(k.class_id, k.class_name, k.class_name),
                                  "dateRange": { "start": school_year(self.today).0.to_string(),
                                                 "end": school_year(self.today).1.to_string() },
                                  "department": null }],
                })).collect::<Vec<_>>(),
            }))?;
            out.extend(students.students.iter().map(|s| {
                TimetableElement {
                    kind: ElementType::Student,
                    id: s.student.id,
                    short_name: s.student.display_name.clone(),
                    long_name: s.student.long_name.clone(),
                    extra: s
                        .class_on(self.today)
                        .map(|c| c.display_name.clone())
                        .unwrap_or_default(),
                }
            }));
        }
        let classes: TimetableFilter = decode(json!({
            "resourceType": "CLASS", "preSelected": r(kid.class_id, kid.class_name, kid.class_name),
            "classes": CLASSES.iter().map(|(id, name, teacher)| {
                let t = &SUBJECTS[*teacher].teacher;
                json!({ "class": r(*id, name, name), "classTeacher1": r(teacher_id(t.0), t.0, t.1),
                        "classTeacher2": null, "department": null })
            }).chain([json!({ "class": r(599, "---", "---") })]).collect::<Vec<_>>(),
        }))?;
        let mut teachers: Vec<(&str, &str)> = SUBJECTS.iter().map(|s| s.teacher).collect();
        teachers.extend(SUBSTITUTES);
        teachers.sort();
        teachers.dedup();
        let teachers: TimetableFilter = decode(json!({
            "resourceType": "TEACHER",
            "teachers": teachers.iter().map(|(short, long)| json!({
                "teacher": r(teacher_id(short), short, long), "departments": [], "imageUrl": null,
            })).collect::<Vec<_>>(),
        }))?;
        let rooms: TimetableFilter = decode(json!({
            "resourceType": "ROOM",
            "rooms": ROOMS.iter().map(|(short, long)| json!({
                "room": r(room_id(short), short, long),
                "capacity": if *short == "TH" || *short == "Aula" { 120 } else { 30 },
                "building": if *short == "TH" { r(2, "Sporthalle", "Sporthalle") } else { r(1, "Hauptgebäude", "Hauptgebäude") },
            })).collect::<Vec<_>>(),
        }))?;
        for f in [classes, teachers, rooms] {
            out.extend(f.elements(kid.class_id));
        }
        Ok(out)
    }

    /// `api/public/officehours/hours`: weekly office hours of six teachers in the week
    /// of `date` (none in holidays), plus one "by appointment".
    async fn office_hours(&mut self, date: NaiveDate) -> Result<Vec<OfficeHour>> {
        const HOURS: [(usize, u64, u32, u32, &str); 6] = [
            (0, 0, 1140, 1225, "Sprechzimmer 1"),
            (1, 1, 1330, 1415, "Sprechzimmer 1"),
            (2, 2, 940, 1025, "Sprechzimmer 2"),
            (3, 3, 1240, 1325, "BIO1"),
            (6, 1, 1500, 1545, "Sprechzimmer 2"),
            (11, 4, 1045, 1130, "PC1"),
        ];
        let settings: OfficeHourSettings = decode_data(json!({ "data": {
            "allowRegistration": true, "anonymous": false, "customText": "",
            "noAppointmentMsg": "Nach Vereinbarung!", "schoolPhone": "0123 456789",
            "showEmail": true, "showPhone": false, "showRoom": true, "showRegistrationStatus": true,
        }}))?;
        let monday = date - Days::new(date.weekday().num_days_from_monday() as u64);
        let mail = |long: &str| {
            let l = long
                .to_lowercase()
                .replace('ü', "ue")
                .replace('ö', "oe")
                .replace('ä', "ae");
            format!("{l}@demo-gymnasium.example")
        };
        let mut rows: Vec<Value> =
            HOURS
                .iter()
                .filter_map(|(subj, wd, from, to, room)| {
                    let d = monday + Days::new(*wd);
                    let (short, long) = SUBJECTS[*subj].teacher;
                    holiday_on(d).is_none().then(|| json!({
                    "teacher": short, "teacherFullName": long, "teacherId": teacher_id(short),
                    "date": to_untis_date(d), "startTime": from, "endTime": to, "hour": null,
                    "rooms": [room], "email": mail(long), "phone": "", "photoId": null,
                    "available": roll(d, *subj as u64 + 900) > 0.3, "registered": false,
                }))
                })
                .collect();
        let (short, long) = SUBJECTS[10].teacher;
        rows.push(json!({
            "teacher": short, "teacherFullName": long, "teacherId": teacher_id(short),
            "date": null, "startTime": null, "endTime": null, "rooms": null,
            "email": mail(long), "phone": "", "textByNoAppointment": "Nach Vereinbarung per E-Mail",
        }));
        let rows: Vec<OfficeHourWire> = decode_data(json!({ "data": rows }))?;
        Ok(rows.into_iter().map(|r| r.into_model(&settings)).collect())
    }

    /// `api/rest/view/v1/messages/{id}`; message 3 has an inline PDF.
    async fn message(&mut self, id: i64) -> Result<MessageDetail> {
        let Some(m) = MESSAGES.iter().find(|m| m.id == id) else {
            return Err(Error::Status {
                status: reqwest::StatusCode::NOT_FOUND,
                path: format!("/WebUntis/api/rest/view/v1/messages/{id}"),
                body: String::new(),
            });
        };
        let wire: MessageWire = decode(json!({
            "id": m.id, "subject": m.subject, "content": m.body,
            "sender": { "userId": m.sender.0, "displayName": m.sender.1, "imageUrl": "", "className": "" },
            "sentDateTime": self.sent_at(m),
            "attachments": [], "storageAttachments": [], "isReplyAllowed": true,
            "blobAttachment": m.attachment.map(|name| json!({ "name": name })),
            "isReplyAllowed": true, "history": [],
        }))?;
        Ok(wire.into())
    }

    /// Topics of past lessons, assembled like the live client: period topics
    /// (`classreg/lesson-topics/period/…` format) mapped onto the timetable.
    async fn lesson_topics(
        &mut self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<LessonTopic>> {
        let kid = self.kid();
        let tt: Timetable = decode(timetable_json(start, end, kid, None))?;
        let periods: Vec<Value> = all_lessons(start, end.min(self.today), kid)
            .flat_map(|l| {
                let topic = (!matches!(l.change(), Change::Cancelled))
                    .then(|| json!({ "id": l.id(l.first_period), "text": l.topic(), "attachments": [] }));
                (l.first_period..=l.last_period)
                    .map(|p| json!({
                        "period": { "id": l.id(p), "lsId": l.lesson_id(),
                                    "dtRange": { "start": dt(l.date, GRID[p].1), "end": dt(l.date, GRID[p].2) } },
                        "topic": topic,
                    }))
                    .collect::<Vec<_>>()
            })
            .collect();
        let pt: PeriodTopics = decode(json!({ "periodTopics": periods }))?;
        let topics: HashMap<i64, String> = pt
            .period_topics
            .into_iter()
            .map(|p| (p.period.id, p.topic.map(|t| t.text).unwrap_or_default()))
            .collect();
        Ok(wire::topics_for_entries(&tt.days, &topics, start, end))
    }

    /// A generated PDF (or text file for non-PDF names).
    async fn download(&mut self, attachment: &Attachment) -> Result<Vec<u8>> {
        let name = attachment.name.as_str();
        Ok(match &attachment.source {
            AttachmentSource::MessageBlob { message_id } => {
                let subject = MESSAGES
                    .iter()
                    .find(|m| m.id == *message_id)
                    .map_or("Elternbrief", |m| m.subject);
                demo_pdf(
                    subject,
                    &[
                        "Liebe Eltern,",
                        "",
                        "am Freitag besucht die Klasse 10b das Naturkundemuseum.",
                        "Treffpunkt: 7:45 Uhr am Haupteingang. Rückkehr gegen 13:30 Uhr.",
                        "Kosten: 8 Euro (Eintritt und Bus).",
                        "",
                        "Bitte geben Sie den Abschnitt bis Mittwoch unterschrieben zurück.",
                        "",
                        "Mit freundlichen Grüßen, F. Fischer",
                        "",
                        "(Demo-Dokument, alle Angaben erfunden.)",
                    ],
                )
            }
            _ if name.to_lowercase().ends_with(".pdf") => demo_pdf(
                name.trim_end_matches(".pdf"),
                &[
                    "1. Lies den Text im Buch auf S. 112.",
                    "2. Beschrifte die Abbildung.",
                    "3. Fasse die wichtigsten Punkte in fünf Sätzen zusammen.",
                    "",
                    "(Demo-Dokument, alle Angaben erfunden.)",
                ],
            ),
            _ => format!("{name}\n\nDemo-Datei, alle Angaben erfunden.\n").into_bytes(),
        })
    }

    /// `api/rest/view/v2/timetable/availableRooms`: rooms not used by the own class in
    /// the interval and not (pseudo-randomly) taken by another class.
    async fn free_rooms(
        &mut self,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<Vec<TimetableElement>> {
        let kid = self.kid();
        let date = start.date();
        let overlaps =
            |from: u32, to: u32| date.and_time(t(from)) < end && start < date.and_time(t(to));
        let lessons = lessons_on(date, kid);
        let busy_own: Vec<&str> = lessons
            .iter()
            .filter(|l| !matches!(l.change(), Change::Cancelled) && overlaps(l.start(), l.end()))
            .map(actual_room)
            .collect();
        let school_hours = !lessons.is_empty() && overlaps(GRID[0].1, GRID[7].2);
        let rooms: Vec<Value> = ROOMS
            .iter()
            .enumerate()
            .filter(|(i, (short, _))| {
                !busy_own.contains(short)
                    && !(school_hours && roll(date, 950 + *i as u64 + to_untis_time(start.time()) as u64) < 0.35)
            })
            .map(|(_, (short, long))| json!({ "id": room_id(short), "name": short, "displayName": short, "longName": long }))
            .collect();
        let rooms: Vec<AvailableRoom> = decode(Value::Array(rooms))?;
        Ok(rooms.into_iter().map(Into::into).collect())
    }

    fn students(&self) -> Vec<StudentRef> {
        if !self.parent {
            return vec![];
        }
        KIDS.iter()
            .map(|k| StudentRef {
                id: k.id,
                name: k.name.into(),
            })
            .collect()
    }

    fn set_active_student(&mut self, id: i64) {
        if let (true, Some(i)) = (self.parent, KIDS.iter().position(|k| k.id == id)) {
            self.kid = i;
        }
    }

    // --- Teacher (demo/teacher.rs) ---

    async fn teacher_data(&mut self) -> Result<crate::teacher::TeacherData> {
        if !self.teacher {
            return Err(Error::Unsupported);
        }
        Ok(teacher::teacher_data())
    }
    async fn lesson_register(&mut self, tt_ids: &[i64]) -> Result<crate::teacher::LessonRegister> {
        self.register(tt_ids)
    }
    async fn mark_absent(&mut self, period_id: i64, student_id: i64, start: NaiveTime, end: NaiveTime) -> Result<Vec<crate::teacher::StudentAbsence>> {
        self.absent(period_id, student_id, start, end)
    }
    async fn mark_late(&mut self, period_id: i64, student_id: i64) -> Result<Vec<crate::teacher::StudentAbsence>> {
        self.late(period_id, student_id)
    }
    async fn delete_absence(&mut self, absence_id: i64) -> Result<()> {
        self.remove_absence(absence_id)
    }
    async fn edit_absence(&mut self, absence: &crate::teacher::AbsenceEdit) -> Result<()> {
        self.absence_edit(absence)
    }
    async fn previous_topics(&mut self, period_id: i64) -> Result<Vec<String>> {
        self.topics_before(period_id)
    }
    async fn set_absences_checked(&mut self, tt_ids: &[i64]) -> Result<()> {
        self.check(tt_ids)
    }
    async fn save_topic(&mut self, tt_id: i64, text: &str) -> Result<()> {
        self.topic(tt_id, text)
    }
    async fn save_homework(&mut self, tt_id: i64, homework: &crate::teacher::LessonHomework) -> Result<i64> {
        self.homework_save(tt_id, homework)
    }
    async fn delete_homework(&mut self, homework: &crate::teacher::LessonHomework) -> Result<()> {
        self.homework_delete(homework)
    }
    async fn save_event(&mut self, tt_id: i64, event: &crate::teacher::EventDraft) -> Result<Option<crate::teacher::RegisterEvent>> {
        self.event_save(tt_id, event)
    }
    async fn delete_event(&mut self, event: &crate::teacher::EventDraft) -> Result<()> {
        self.event_delete(event)
    }
    async fn grade_book(&mut self, lesson_id: i64) -> Result<crate::teacher_web::GradeBook> {
        self.book(lesson_id)
    }
    async fn save_grade(&mut self, grade: &crate::teacher_web::GradeDraft) -> Result<()> {
        self.grade_save(grade)
    }
    async fn delete_grade(&mut self, grade_id: i64) -> Result<()> {
        self.grade_delete(grade_id)
    }
    async fn teacher_exams(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<crate::teacher_web::TeacherExam>> {
        self.exams_of_teacher(start, end)
    }
    async fn exam_wizard(&mut self, period_id: i64, _start: NaiveDateTime, _end: NaiveDateTime) -> Result<crate::teacher_web::ExamWizard> {
        self.wizard(period_id)
    }
    async fn create_exam(&mut self, wizard: &crate::teacher_web::ExamWizard, name: &str, type_id: i64, text: &str) -> Result<()> {
        self.exam_create(wizard, name, type_id, text)
    }
    async fn delete_exam(&mut self, exam_id: i64) -> Result<()> {
        self.exam_delete(exam_id)
    }
    async fn update_exam(&mut self, exam_id: i64, name: &str, exam_type: Option<&crate::teacher_web::ExamTypeRef>, text: &str) -> Result<()> {
        self.exam_update(exam_id, name, exam_type.map(|t| t.name.as_str()), text)
    }
    async fn parents_day(&mut self) -> Result<crate::teacher::ParentsDay> {
        if !self.teacher {
            return Err(Error::Unsupported);
        }
        Ok(teacher::parents_day(self.today))
    }
    async fn message_permissions(&mut self) -> Result<crate::compose::MessagePermissions> {
        // Teachers write to students, parents and colleagues; students and parents to
        // teachers.
        let options: &[&str] = if self.teacher { &["STUDENTS", "PARENTS", "TEACHER"] } else { &["TEACHER"] };
        Ok(crate::compose::MessagePermissions {
            options: options.iter().map(|o| o.to_string()).collect(),
            can_request_confirmation: self.teacher,
            can_forbid_replies: self.teacher,
        })
    }
    async fn message_recipients(&mut self, option: &str) -> Result<crate::compose::RecipientList> {
        match option {
            "STUDENTS" | "PARENTS" if self.teacher => Ok(teacher::class_recipients()),
            "TEACHER" => {
                let mut people: Vec<crate::compose::Recipient> = Vec::new();
                for s in SUBJECTS {
                    let id = teacher_id(s.teacher.0);
                    if !people.iter().any(|p| p.person_id == id) {
                        people.push(crate::compose::Recipient { person_id: id, user_id: id + 5_000, name: s.teacher.1.into(), detail: String::new() });
                    }
                }
                people.sort_by(|a, b| a.name.cmp(&b.name));
                Ok(crate::compose::RecipientList { groups: Vec::new(), people })
            }
            _ => Err(Error::Unsupported),
        }
    }
    async fn search_recipients(&mut self, option: &str, text: &str) -> Result<Vec<crate::compose::Recipient>> {
        let q = text.trim().to_lowercase();
        Ok(self
            .message_recipients(option)
            .await?
            .people
            .into_iter()
            .filter(|p| p.name.to_lowercase().contains(&q))
            .collect())
    }
    async fn send_message(&mut self, message: &crate::compose::NewMessage) -> Result<()> {
        if message.people.is_empty() || message.subject.trim().is_empty() {
            return Err(Error::Unexpected("a message needs recipients and a subject".into()));
        }
        Ok(())
    }
    async fn reply_message(&mut self, _id: i64, _subject: &str, content: &str) -> Result<()> {
        if content.trim().is_empty() {
            return Err(Error::Unexpected("empty reply".into()));
        }
        Ok(())
    }
    async fn update_lesson(&mut self, entry_id: i64, update: &crate::teacher_web::LessonUpdate) -> Result<()> {
        self.lesson_update(entry_id, update)
    }
    async fn lesson_rooms(&mut self, start: NaiveDateTime, _end: NaiveDateTime) -> Result<Vec<crate::teacher_web::RoomOption>> {
        if !self.teacher {
            return Err(Error::Unsupported);
        }
        // About a third of the rooms are taken at any time.
        let mut rooms: Vec<crate::teacher_web::RoomOption> = ROOMS
            .iter()
            .enumerate()
            .map(|(i, (short, _))| crate::teacher_web::RoomOption {
                id: room_id(short),
                name: (*short).into(),
                available: roll(start.date(), 200 + i as u64 + chrono::Timelike::hour(&start.time()) as u64) > 0.35,
            })
            .collect();
        rooms.sort_by(|a, b| b.available.cmp(&a.available).then(a.name.cmp(&b.name)));
        Ok(rooms)
    }
    async fn class_absences(&mut self, class_id: i64, start: NaiveDate, end: NaiveDate) -> Result<crate::teacher::ClassAbsences> {
        self.absences_of_class(class_id, start, end)
    }
    async fn excuse_absence(&mut self, absence_id: i64, status_id: i64, text: &str) -> Result<()> {
        self.excuse(absence_id, status_id, text)
    }
}

impl Demo {
    fn sent_at(&self, m: &DemoMessage) -> String {
        (self.today - Days::new(m.sent.0))
            .and_time(t(m.sent.1))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(f)
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 2).unwrap()
    }

    #[test]
    fn every_view_decodes_and_has_data() {
        let today = today();
        let mut demo = Demo::new(today);
        let (ys, _) = school_year(today);
        let week = today - Days::new(2);
        block(async {
            let app = demo.app_data().await.unwrap();
            assert!(app.has_view("STUDENT_CLASSREG_ENTRIES"));
            assert_eq!(demo.timegrid().await.unwrap().len(), 5);

            let tt = demo
                .timetable(ElementType::Student, STUDENT_ID, week, week + Days::new(6))
                .await
                .unwrap();
            assert_eq!(tt.days.len(), 7);
            let first = &tt.days[0].grid_entries[0];
            assert_eq!(first.elements("SUBJECT")[0].short_name, "D");
            assert_eq!(first.ids.len(), 2, "D is a double period on Mondays");

            let d = first.duration.as_ref().unwrap();
            let detail = demo
                .lesson_detail(ElementType::Student, STUDENT_ID, d.start, d.end)
                .await
                .unwrap();
            assert_eq!(detail.calendar_entries.len(), 1);

            assert!(!demo.homework(ys, today).await.unwrap().homeworks.is_empty());
            assert!(!demo.exams(ys, today).await.unwrap().is_empty());
            assert!(!demo.absences(ys, today).await.unwrap().absences.is_empty());
            assert!(!demo.classreg_events(ys, today).await.unwrap().is_empty());
            assert!(
                !demo
                    .class_services(week, week + Days::new(6))
                    .await
                    .unwrap()
                    .is_empty()
            );
            assert!(!demo.grades(ys, today).await.unwrap().is_empty());
            assert!(!demo.news(today).await.unwrap().messages_of_day.is_empty());
            assert_eq!(demo.inbox().await.unwrap().incoming_messages.len(), 3);
            assert!(demo.students().is_empty());
        });
    }

    #[test]
    fn christmas_is_a_holiday() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        assert!(lessons_on(d, &KIDS[0]).is_empty());
        let tt: Timetable = decode(timetable_json(d, d, &KIDS[0], None)).unwrap();
        assert_eq!(tt.days[0].back_entries[0].kind, "HOLIDAY");
    }

    #[test]
    fn timetable_elements_and_their_timetables() {
        let mut demo = Demo::new(today());
        let week = today() - Days::new(2);
        block(async {
            let els = demo.timetable_elements().await.unwrap();
            assert_eq!(
                (els[0].kind, els[0].short_name.as_str()),
                (ElementType::Class, "10b")
            );
            assert!(
                !els.iter().any(|e| e.short_name == "---"),
                "placeholder dropped"
            );
            let teacher = els
                .iter()
                .find(|e| e.kind == ElementType::Teacher && e.short_name == "Sch")
                .unwrap();
            assert_eq!(teacher.long_name, "Schneider");
            let room = els.iter().find(|e| e.kind == ElementType::Room).unwrap();
            assert!(!room.extra.is_empty());

            let tt = demo
                .timetable(ElementType::Teacher, teacher.id, week, week + Days::new(4))
                .await
                .unwrap();
            let entries: Vec<_> = tt.days.iter().flat_map(|d| &d.grid_entries).collect();
            assert!(!entries.is_empty());
            assert!(
                entries
                    .iter()
                    .all(|e| e.elements("SUBJECT")[0].short_name == "M"
                        || e.elements("TEACHER")[0].short_name == "Sch")
            );

            let other = els.iter().find(|e| e.short_name == "10a").unwrap();
            let tt = demo
                .timetable(ElementType::Class, other.id, week, week + Days::new(4))
                .await
                .unwrap();
            let e = &tt.days[0].grid_entries[0];
            assert_eq!(e.elements("CLASS")[0].short_name, "10a");
        });
    }

    #[test]
    fn homework_given_is_split_from_due() {
        let mut demo = Demo::new(today());
        block(async {
            let ys = today() - Days::new(60);
            let mut given = 0;
            for l in all_lessons(ys, today(), &KIDS[0]) {
                let start = l.date.and_time(t(l.start()));
                let end = l.date.and_time(t(l.end()));
                let d = demo
                    .lesson_detail(ElementType::Student, STUDENT_ID, start, end)
                    .await
                    .unwrap();
                let e = &d.calendar_entries[0];
                for h in &e.homeworks_given {
                    assert_eq!(h.date_time.unwrap().date(), l.date);
                    given += 1;
                }
                for h in &e.homeworks {
                    assert_eq!(h.due_date_time.unwrap().date(), l.date);
                }
                assert_eq!(e.homeworks_given.len(), l.homework().is_some() as usize);
            }
            assert!(given > 0);
        });
    }

    #[test]
    fn messages_topics_rooms_office_hours_download() {
        let mut demo = Demo::new(today());
        block(async {
            let inbox = demo.inbox().await.unwrap();
            for m in &inbox.incoming_messages {
                let d = demo.message(m.id).await.unwrap();
                assert_eq!(d.subject, m.subject);
                assert_eq!(d.sent, m.sent_date_time);
                assert_eq!(!d.attachments.is_empty(), m.has_attachments);
                assert!(d.body.len() > m.content_preview.len());
            }
            assert!(demo.message(99).await.is_err());

            let msg = demo.message(3).await.unwrap();
            let pdf = demo.download(&msg.attachments[0]).await.unwrap();
            assert!(pdf.starts_with(b"%PDF-1.4") && pdf.ends_with(b"%%EOF\n"));
            // The xref offset must point at the xref table.
            let text = String::from_utf8_lossy(&pdf);
            let at: usize = text
                .rsplit("startxref\n")
                .next()
                .unwrap()
                .lines()
                .next()
                .unwrap()
                .parse()
                .unwrap();
            assert!(text[at..].starts_with("xref"));

            let hw = demo
                .homework(today() - Days::new(120), today())
                .await
                .unwrap();
            let att = hw
                .homeworks
                .iter()
                .flat_map(|h| &h.attachments)
                .next()
                .unwrap();
            assert!(demo.download(att).await.unwrap().starts_with(b"%PDF"));

            let from = today() - Days::new(120);
            let topics = demo.lesson_topics(from, today()).await.unwrap();
            assert!(topics.len() > 100);
            assert!(topics.iter().all(|t| t.date >= from && t.date <= today()));
            assert!(
                topics
                    .windows(2)
                    .all(|w| (w[0].date, w[0].start) <= (w[1].date, w[1].start))
            );
            let d = topics
                .iter()
                .find(|t| t.subject == "D" && t.date.weekday() == Weekday::Mon)
                .unwrap();
            assert_eq!(
                (d.start, d.end),
                (t(800), t(935)),
                "double period is one topic"
            );

            // Monday 2026-11-30, period 3 (M in 204): 204 is busy.
            let mon = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
            let free = demo
                .free_rooms(mon.and_time(t(955)), mon.and_time(t(1040)))
                .await
                .unwrap();
            assert!(!free.is_empty());
            assert!(!free.iter().any(|r| r.short_name == "204"));
            let evening = demo
                .free_rooms(mon.and_time(t(1800)), mon.and_time(t(1900)))
                .await
                .unwrap();
            assert_eq!(evening.len(), ROOMS.len());

            let hours = demo.office_hours(today()).await.unwrap();
            assert_eq!(hours.len(), 7);
            assert!(
                hours
                    .iter()
                    .any(|h| h.date.is_none() && h.text.contains("Vereinbarung"))
            );
            assert!(
                hours
                    .iter()
                    .filter(|h| h.date.is_some())
                    .all(|h| h.weekday >= 1 && h.weekday <= 5)
            );
        });
    }

    #[test]
    fn parent_mode_switches_children() {
        let mut demo = Demo::parent(today());
        let week = today() - Days::new(2);
        block(async {
            let app = demo.app_data().await.unwrap();
            assert_eq!(app.user.as_ref().unwrap().students.len(), 2);
            let kids = demo.students();
            assert_eq!(kids.len(), 2);
            let me = demo.session().unwrap().clone();
            assert_eq!(me.person_type, PARENT);

            let class_of = |tt: &Timetable| {
                tt.days[0].grid_entries[0].elements("CLASS")[0]
                    .short_name
                    .clone()
            };
            let tt = demo
                .timetable(ElementType::Student, me.person_id, week, week)
                .await
                .unwrap();
            assert_eq!(class_of(&tt), "10b");
            let grades_a = demo
                .grades(today() - Days::new(120), today())
                .await
                .unwrap();
            assert!(grades_a.iter().all(|g| g.person_id == kids[0].id));

            demo.set_active_student(kids[1].id);
            let tt = demo
                .timetable(ElementType::Student, me.person_id, week, week)
                .await
                .unwrap();
            assert_eq!(class_of(&tt), "7a");
            let hw = demo
                .homework(today() - Days::new(60), today())
                .await
                .unwrap();
            assert!(hw.records.iter().all(|r| r.element_ids == [kids[1].id]));
            let exams = demo.exams(today() - Days::new(120), today()).await.unwrap();
            assert!(exams.iter().all(|e| e.student_class == ["7a"]));
            assert!(
                !demo
                    .lesson_topics(today() - Days::new(30), today())
                    .await
                    .unwrap()
                    .is_empty()
            );

            let els = demo.timetable_elements().await.unwrap();
            assert_eq!(els[0].kind, ElementType::Student);
            assert_eq!(els[1].extra, "7a");
            assert_eq!(
                els.iter()
                    .find(|e| e.kind == ElementType::Class)
                    .unwrap()
                    .short_name,
                "7a"
            );

            // Unknown ids are ignored.
            demo.set_active_student(4242);
            let tt = demo
                .timetable(ElementType::Student, me.person_id, week, week)
                .await
                .unwrap();
            assert_eq!(class_of(&tt), "7a");
        });
    }
}
