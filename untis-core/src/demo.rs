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

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{
    AbsenceData, AppData, Backend, CalendarDetail, ClassRegEvent, ClassRegEventData, ClassRole,
    ClassServiceData, ElementType, Exam, GradeEntry, HomeworkData, Inbox, NewsData, Result,
    Session, TimegridDay, Timetable,
    de::{to_untis_date, to_untis_time},
};

pub const DEMO_SCHOOL: &str = "Demo-Gymnasium Musterstadt";
const STUDENT_ID: i64 = 1001;
const CLASS_ID: i64 = 501;
const CLASS_NAME: &str = "10b";
const STUDENT_NAME: &str = "Beispiel Alex";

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
}

impl Lesson {
    fn id(&self, period: usize) -> i64 {
        to_untis_date(self.date) * 100 + period as i64
    }
    fn start(&self) -> u32 {
        GRID[self.first_period].1
    }
    fn end(&self) -> u32 {
        GRID[self.last_period].2
    }
    fn salt(&self) -> u64 {
        self.first_period as u64 * 7919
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

fn lessons_on(date: NaiveDate) -> Vec<Lesson> {
    let wd = date.weekday().num_days_from_monday() as usize;
    if wd >= 5 || holiday_on(date).is_some() {
        return vec![];
    }
    let mut out: Vec<Lesson> = Vec::new();
    for (p, subj) in PLAN[wd].iter().enumerate() {
        let Some(s) = *subj else { continue };
        match out.last_mut() {
            Some(l) if l.subject == s && l.last_period + 1 == p => l.last_period = p,
            _ => out.push(Lesson {
                date,
                subject: s,
                first_period: p,
                last_period: p,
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
            "current": element("TEACHER", short, long, "SUBSTITUTED"),
            "removed": element("TEACHER", s.teacher.0, s.teacher.1, "REMOVED"),
        }]),
        _ => {
            json!([{ "current": element("TEACHER", s.teacher.0, s.teacher.1, "REGULAR"), "removed": null }])
        }
    };
    let room = match change {
        Change::RoomChange(new) => json!([{
            "current": element("ROOM", new, "Ausweichraum", "SUBSTITUTED"),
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
        "position4": [{ "current": element("CLASS", CLASS_NAME, CLASS_NAME, "REGULAR"), "removed": null }],
        "position5": null, "position6": null, "position7": null,
    })
}

fn timetable_json(start: NaiveDate, end: NaiveDate) -> Value {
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
            let day_entries = if d.weekday() == Weekday::Fri && roll(d, 99) < 0.15 && holiday_on(d).is_none() {
                json!([{
                    "ids": [to_untis_date(d) * 100 + 99], "type": "EVENT", "status": "REGULAR",
                    "color": "ffc078", "name": "Exkursion Naturkundemuseum", "lessonText": "",
                    "duration": { "start": dt(d, 800), "end": dt(d, 1325) },
                }])
            } else {
                json!([])
            };
            let lessons = lessons_on(d);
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

fn all_lessons(start: NaiveDate, end: NaiveDate) -> impl Iterator<Item = Lesson> {
    days(start, end).flat_map(lessons_on)
}

// ---------------------------------------------------------------------------
// Backend
// ---------------------------------------------------------------------------

/// The demo account. Pretends to be a student.
pub struct Demo {
    session: Session,
    today: NaiveDate,
}

impl Default for Demo {
    fn default() -> Self {
        Self::new(chrono::Local::now().date_naive())
    }
}

impl Demo {
    /// `today` anchors relative data (news, inbox dates).
    pub fn new(today: NaiveDate) -> Self {
        Self {
            session: Session {
                session_id: "demo".into(),
                person_type: ElementType::Student as i64,
                person_id: STUDENT_ID,
                klasse_id: CLASS_ID,
            },
            today,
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
        decode(json!({
            "currentSchoolYear": {
                "id": sy_start.year(),
                "name": format!("{}/{}", sy_start.year(), sy_end.year()),
                "dateRange": { "start": sy_start.to_string(), "end": sy_end.to_string() },
            },
            "departments": [{ "id": 1, "displayName": "Gymnasium" }],
            "holidays": holidays,
            "permissions": [
                "TT_VIEW:R:1:ASSIGNED", "TT_VIEW:R:5:ASSIGNED", "TT_VIEW:R:2:ALL", "LESSONTOPIC:R:0:ALL",
                "CLASSSERVICE:R:0:ASSIGNED", "EXAMINATION:R:0:ASSIGNED", "HOMEWORK:R:0:ALL",
                "PERFORMANCEASSESSMENT:R:0:ASSIGNED", "STUDABS:R:0:ALL", "CLASSEVENT:R:0:ASSIGNED",
            ],
            "tenant": { "id": "0", "name": "demo", "displayName": DEMO_SCHOOL },
            "user": {
                "id": 1, "name": "demo", "email": "", "locale": "de",
                "roles": ["STUDENT"],
                "person": { "id": STUDENT_ID, "displayName": STUDENT_NAME, "imageUrl": null },
                "students": [],
                "permissions": { "views": [
                    "TODAY", "TIMETABLE_NEW_STUDENTS_MY", "TIMETABLE_NEW_CLASSES", "TIMETABLE_TEACHERS",
                    "STUDENT_EXAMS", "STUDENT_GRADES", "STUDENTABSENCES", "STUDENT_CLASS_SERVICES",
                    "STUDENT_HOMEWORK", "STUDENT_CLASSREG_ENTRIES", "MESSAGES", "PROFILE",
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

    /// `api/rest/view/v1/timetable/entries`
    async fn timetable(
        &mut self,
        _kind: ElementType,
        _id: i64,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Timetable> {
        decode(timetable_json(start, end))
    }

    /// `api/rest/view/v2/calendar-entry/detail`
    async fn lesson_detail(
        &mut self,
        _kind: ElementType,
        _id: i64,
        start: NaiveDateTime,
        _end: NaiveDateTime,
    ) -> Result<CalendarDetail> {
        let date = start.date();
        let hhmm = to_untis_time(start.time()) as u32;
        let Some(l) = lessons_on(date).into_iter().find(|l| l.start() == hhmm) else {
            return decode(json!({ "calendarEntries": [] }));
        };
        let s = l.subj();
        let change = l.change();
        let due: Vec<Value> = all_lessons(date - Days::new(7), date - Days::new(1))
            .filter(|p| p.subject == l.subject)
            .filter_map(|p| p.homework())
            .filter(|(_, _, due)| *due == date)
            .map(|(id, text, due)| {
                json!({
                    "id": id, "text": text, "remark": null, "completed": false,
                    "dateTime": format!("{}T00:00:00", due - Days::new(7)),
                    "dueDateTime": format!("{due}T00:00:00"),
                })
            })
            .collect();
        let teacher = match change {
            Change::Substitution((short, long)) => json!({
                "id": 2, "displayName": short, "shortName": short, "longName": long, "status": "SUBSTITUTED",
            }),
            _ => json!({
                "id": 1, "displayName": s.teacher.0, "shortName": s.teacher.0,
                "longName": s.teacher.1, "status": "REGULAR",
            }),
        };
        let singles: Vec<Value> = (l.first_period..=l.last_period)
            .map(|p| json!({
                "id": l.id(p),
                "startDateTime": dt(date, GRID[p].1),
                "endDateTime": dt(date, GRID[p].2),
                "teachingContent": if matches!(change, Change::Cancelled) { Value::Null } else { l.topic().into() },
            }))
            .collect();
        decode(json!({ "calendarEntries": [{
            "id": l.id(l.first_period),
            "startDateTime": dt(date, l.start()),
            "endDateTime": dt(date, l.end()),
            "type": if matches!(change, Change::Exam) { "EXAM" } else { "NORMAL_TEACHING_PERIOD" },
            "status": if matches!(change, Change::Cancelled) { "CANCELLED" } else { "TAKING_PLACE" },
            "color": s.color,
            "subject": { "id": l.subject, "displayName": s.short, "shortName": s.short, "longName": s.long },
            "teachers": [teacher],
            "rooms": [{ "id": 1, "displayName": s.room, "shortName": s.room, "longName": s.room, "status": "REGULAR" }],
            "klasses": [{ "id": CLASS_ID, "displayName": CLASS_NAME, "shortName": CLASS_NAME, "longName": CLASS_NAME }],
            "subType": { "id": 1, "displayName": "Unterricht" },
            "teachingContent": if matches!(change, Change::Cancelled) { Value::Null } else { l.topic().into() },
            "lessonInfo": if matches!(change, Change::Exam) { Value::from(format!("Klassenarbeit {}", s.long)) } else { Value::Null },
            "notesAll": if roll(date, l.salt() + 5) < 0.2 { Value::from("Bitte Atlas mitbringen.") } else { Value::Null },
            "substText": match change {
                Change::Substitution(_) => Value::from("Vertretung"),
                Change::Cancelled => Value::from("Entfall"),
                _ => Value::Null,
            },
            "homeworks": due,
            "exam": if matches!(change, Change::Exam) { json!({ "name": format!("Klassenarbeit {}", s.long) }) } else { Value::Null },
            "singleEntries": singles,
            "previousId": null,
            "nextId": null,
        }]}))
    }

    /// `api/homeworks/lessons`
    async fn homework(&mut self, start: NaiveDate, end: NaiveDate) -> Result<HomeworkData> {
        let mut homeworks = vec![];
        let mut lessons = vec![];
        let mut records = vec![];
        // Homework is listed if its due date falls within the range.
        for l in all_lessons(start - Days::new(7), end) {
            let Some((id, text, due)) = l.homework() else {
                continue;
            };
            if due < start || due > end {
                continue;
            }
            let lesson_id = l.subject as i64 + 1;
            homeworks.push(json!({
                "id": id, "lessonId": lesson_id, "date": to_untis_date(l.date),
                "dueDate": to_untis_date(due), "text": text, "remark": "",
                "completed": due < self.today, "attachments": [],
            }));
            records.push(
                json!({ "homeworkId": id, "teacherId": lesson_id, "elementIds": [STUDENT_ID] }),
            );
        }
        for (i, s) in SUBJECTS.iter().enumerate() {
            lessons.push(json!({ "id": i + 1, "subject": s.short, "lessonType": "Unterricht" }));
        }
        let teachers: Vec<Value> = SUBJECTS
            .iter()
            .enumerate()
            .map(|(i, s)| json!({ "id": i + 1, "name": s.teacher.0 }))
            .collect();
        decode_data(json!({ "data": {
            "homeworks": homeworks, "lessons": lessons, "records": records, "teachers": teachers,
        }}))
    }

    /// `api/exams`
    async fn exams(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<Exam>> {
        let exams: Vec<Value> = all_lessons(start, end)
            .filter(|l| l.is_exam())
            .map(|l| {
                let s = l.subj();
                json!({
                    "id": l.id(l.first_period),
                    "examType": "KA",
                    "name": format!("{} Klassenarbeit", s.short),
                    "studentClass": [CLASS_NAME],
                    "assignedStudents": [{ "klasse": { "id": CLASS_ID, "name": CLASS_NAME }, "displayName": STUDENT_NAME, "id": STUDENT_ID }],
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
        let absences: Vec<Value> = days(start, end.min(self.today))
            .filter(|d| !lessons_on(*d).is_empty() && roll(*d, 501) < 0.04)
            .enumerate()
            .map(|(i, d)| {
                let ls = lessons_on(d);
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
                    "text": "", "interruptions": [], "canEdit": false, "studentName": STUDENT_NAME,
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
        let mut rows = vec![];
        for d in days(start, end.min(self.today)) {
            let ls = lessons_on(d);
            if ls.is_empty() {
                continue;
            }
            let l = &ls[(roll(d, 601) * ls.len() as f64) as usize % ls.len()];
            let s = l.subj();
            if roll(d, 602) < 0.07 {
                let (reason, text) = pick(CLASSREG_REASONS, d, 603);
                rows.push(json!({
                    "id": rows.len() + 1, "createDate": to_untis_date(d), "createTime": l.end(),
                    "creatorName": s.teacher.0, "elemType": "STUDENT", "elementName": "Alex",
                    "categoryName": null, "eventReasonName": reason, "subjectName": s.short,
                    "text": text, "canConfirm": false, "confirmedByUserName": null, "confirmedByDateTime": null,
                }));
            }
            if roll(d, 604) < 0.04 {
                let (cat, text) = pick(CLASS_EVENTS, d, 605);
                rows.push(json!({
                    "id": rows.len() + 1, "createDate": to_untis_date(d), "createTime": l.start(),
                    "creatorName": s.teacher.0, "elemType": "CLASS", "elementName": CLASS_NAME,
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
        let (sy_start, sy_end) = school_year(start);
        let mut roles = vec![];
        let person = |i: usize| CLASSMATES[i % CLASSMATES.len()];
        for (i, label) in [(0, "Klassensprecher"), (1, "Stellv. Klassensprecher")] {
            let (fore, long) = person(i);
            roles.push(json!({
                "id": roles.len() + 1, "personId": 2000 + i, "foreName": fore, "longName": long,
                "duty": { "id": i + 1, "label": label }, "klasse": { "id": CLASS_ID, "name": CLASS_NAME },
                "startDate": to_untis_date(sy_start), "endDate": to_untis_date(sy_end), "text": "",
            }));
        }
        // Weekly rotating duties.
        let mut week = start - Days::new(start.weekday().num_days_from_monday() as u64);
        while week <= end {
            let n = week.iso_week().week() as usize;
            for (k, label) in [(0, "Tafeldienst"), (1, "Ordnungsdienst")] {
                let idx = (n * 2 + k) % CLASSMATES.len();
                let (fore, long) = person(idx);
                roles.push(json!({
                    "id": roles.len() + 1,
                    "personId": if idx == 5 { STUDENT_ID } else { 2000 + idx as i64 },
                    "foreName": fore, "longName": long,
                    "duty": { "id": 3 + k, "label": label }, "klasse": { "id": CLASS_ID, "name": CLASS_NAME },
                    "startDate": to_untis_date(week), "endDate": to_untis_date(week + Days::new(4)), "text": "",
                }));
            }
            week = week + Days::new(7);
        }
        let data: ClassServiceData = decode_data(json!({ "data": {
            "classRoles": roles, "personKlasseMap": { STUDENT_ID.to_string(): CLASS_ID },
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
        let rows: Vec<Value> = all_lessons(start, end.min(self.today))
            .filter(|l| l.is_exam() || (l.subject != 10 && roll(l.date, l.salt() + 700) < 0.03))
            .enumerate()
            .map(|(i, l)| {
                let s = l.subj();
                let (name, value) = *pick(&MARKS, l.date, l.salt() + 701);
                let (ty, long) = if l.is_exam() { ("KA", "Klassenarbeit") } else { ("SM", "Sonstige Mitarbeit") };
                json!({
                    "subject": s.short, "personId": STUDENT_ID,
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
        let at = |days_ago: u64, hhmm: u32| {
            (self.today - Days::new(days_ago))
                .and_time(t(hhmm))
                .format("%Y-%m-%dT%H:%M:%SZ")
                .to_string()
        };
        decode(json!({ "incomingMessages": [
            {
                "id": 3, "subject": "Exkursion Naturkundemuseum", "isMessageRead": false,
                "contentPreview": "Liebe Klasse 10b, für die Exkursion am Freitag treffen wir uns um 7:45 Uhr am Haupteingang …",
                "hasAttachments": true, "isReply": false, "isReplyAllowed": true, "allowMessageDeletion": true,
                "sender": { "userId": 11, "displayName": "Fischer", "imageUrl": "", "className": "" },
                "sentDateTime": at(1, 1612),
            },
            {
                "id": 2, "subject": "Nachschreibtermin Mathematik", "isMessageRead": true,
                "contentPreview": "Der Nachschreibtermin für die Klassenarbeit findet am Dienstag in der 7. Stunde statt.",
                "hasAttachments": false, "isReply": false, "isReplyAllowed": true, "allowMessageDeletion": true,
                "sender": { "userId": 12, "displayName": "Schneider", "imageUrl": "", "className": "" },
                "sentDateTime": at(4, 945),
            },
            {
                "id": 1, "subject": "Re: Referat Thema", "isMessageRead": true,
                "contentPreview": "Das Thema passt gut. Bitte denk an die Quellenangaben.",
                "hasAttachments": false, "isReply": true, "isReplyAllowed": true, "allowMessageDeletion": true,
                "sender": { "userId": 13, "displayName": "Hoffmann", "imageUrl": "", "className": "" },
                "sentDateTime": at(9, 1830),
            },
        ]}))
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

    #[test]
    fn every_view_decodes_and_has_data() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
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
        });
    }

    #[test]
    fn christmas_is_a_holiday() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        assert!(lessons_on(d).is_empty());
        let tt: Timetable = decode(timetable_json(d, d)).unwrap();
        assert_eq!(tt.days[0].back_entries[0].kind, "HOLIDAY");
    }
}
