//! Typed views of WebUntis responses. Fields are deliberately lenient (`default`,
//! `Option`) because servers differ by version and by what a role may see.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};

use crate::de;

// ---------------------------------------------------------------------------
// Login / school directory
// ---------------------------------------------------------------------------

/// A school from the public school directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchoolInfo {
    /// Host name, e.g. `nessa.webuntis.com`.
    #[serde(default, deserialize_with = "de::null_default")]
    pub server: String,
    /// The `school=` login name.
    #[serde(default, deserialize_with = "de::null_default")]
    pub login_name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub display_name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub address: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub school_id: i64,
}

/// Result of JSON-RPC `authenticate` (or of the secret/QR login).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    #[serde(default, deserialize_with = "de::null_default")]
    pub session_id: String,
    /// 5 = student, 2 = teacher, 12 = parent (legal guardian).
    #[serde(default, deserialize_with = "de::null_default")]
    pub person_type: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub person_id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub klasse_id: i64,
}

/// WebUntis element types, as used in timetable requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ElementType {
    Class = 1,
    Teacher = 2,
    Subject = 3,
    Room = 4,
    Student = 5,
}

impl ElementType {
    pub fn from_id(id: i64) -> Option<Self> {
        Some(match id {
            1 => Self::Class,
            2 => Self::Teacher,
            3 => Self::Subject,
            4 => Self::Room,
            5 => Self::Student,
            _ => return None,
        })
    }

    /// Name used by the REST timetable API (`resourceType=`).
    pub fn rest_name(self) -> &'static str {
        match self {
            Self::Class => "CLASS",
            Self::Teacher => "TEACHER",
            Self::Subject => "SUBJECT",
            Self::Room => "ROOM",
            Self::Student => "STUDENT",
        }
    }
}

// ---------------------------------------------------------------------------
// App data (`/api/rest/view/v1/app/data`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppData {
    pub current_school_year: Option<SchoolYear>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub holidays: Vec<Holiday>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub departments: Vec<Department>,
    /// e.g. `CLASSEVENT:R:0:ASSIGNED`
    #[serde(default, deserialize_with = "de::null_default")]
    pub permissions: Vec<String>,
    pub tenant: Option<Tenant>,
    pub user: Option<AppUser>,
}

impl AppData {
    /// The web-client views this account may open (e.g. `STUDENT_CLASSREG_ENTRIES`).
    pub fn views(&self) -> &[String] {
        self.user
            .as_ref()
            .map(|u| u.permissions.views.as_slice())
            .unwrap_or_default()
    }

    pub fn has_view(&self, view: &str) -> bool {
        self.views().iter().any(|v| v == view)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SchoolYear {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub name: String,
    pub date_range: Option<DateRange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DateRange {
    #[serde(with = "de::flex_date")]
    pub start: NaiveDate,
    #[serde(with = "de::flex_date")]
    pub end: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Holiday {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(with = "de::flex_datetime")]
    pub start: NaiveDateTime,
    #[serde(with = "de::flex_datetime")]
    pub end: NaiveDateTime,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Department {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub display_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Tenant {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub display_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppUser {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub email: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub locale: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub roles: Vec<String>,
    pub person: Option<AppPerson>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub permissions: UserPermissions,
    /// For parent accounts: the children they may view.
    #[serde(default, deserialize_with = "de::null_default")]
    pub students: Vec<AppPerson>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppPerson {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub display_name: String,
    pub image_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserPermissions {
    #[serde(default, deserialize_with = "de::null_default")]
    pub views: Vec<String>,
}

// ---------------------------------------------------------------------------
// Timetable (`/api/rest/view/v1/timetable/entries`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Timetable {
    #[serde(default, deserialize_with = "de::null_default")]
    pub days: Vec<TimetableDay>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimetableDay {
    #[serde(with = "de::flex_date")]
    pub date: NaiveDate,
    /// `REGULAR`, `NO_DATA`, …
    #[serde(default, deserialize_with = "de::null_default")]
    pub status: String,
    /// Lessons placed in the time grid.
    #[serde(default, deserialize_with = "de::null_default")]
    pub grid_entries: Vec<TimetableEntry>,
    /// All-day entries (events, school trips, …).
    #[serde(default, deserialize_with = "de::null_default")]
    pub day_entries: Vec<TimetableEntry>,
    /// Background entries (holidays).
    #[serde(default, deserialize_with = "de::null_default")]
    pub back_entries: Vec<TimetableEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimetableEntry {
    /// Period ids; the first one is used for the detail request.
    #[serde(default, deserialize_with = "de::null_default")]
    pub ids: Vec<i64>,
    pub duration: Option<Duration>,
    /// `NORMAL_TEACHING_PERIOD`, `EXAM`, `HOLIDAY`, `EVENT`, …
    #[serde(rename = "type")]
    #[serde(default, deserialize_with = "de::null_default")]
    pub kind: String,
    /// `REGULAR`, `CANCELLED`, `CHANGED`, `ADDITIONAL`, `SUBSTITUTION`, …
    #[serde(default, deserialize_with = "de::null_default")]
    pub status: String,
    pub status_detail: Option<String>,
    /// Hex color without `#`.
    pub color: Option<String>,
    pub name: Option<String>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub lesson_text: String,
    pub lesson_info: Option<String>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub substitution_text: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub notes_all: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub icons: Vec<String>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub texts: Vec<EntryText>,
    pub position1: Option<Vec<PositionSlot>>,
    pub position2: Option<Vec<PositionSlot>>,
    pub position3: Option<Vec<PositionSlot>>,
    pub position4: Option<Vec<PositionSlot>>,
    pub position5: Option<Vec<PositionSlot>>,
    pub position6: Option<Vec<PositionSlot>>,
    pub position7: Option<Vec<PositionSlot>>,
    /// Layout hints for overlapping lessons: start position and width, out of 1000.
    #[serde(default, deserialize_with = "de::null_default")]
    pub layout_start_position: i64,
    #[serde(default = "full_width")]
    pub layout_width: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub layout_group: i64,
}

fn full_width() -> i64 {
    1000
}

impl TimetableEntry {
    fn slots(&self) -> impl Iterator<Item = &PositionSlot> {
        [
            &self.position1,
            &self.position2,
            &self.position3,
            &self.position4,
            &self.position5,
            &self.position6,
            &self.position7,
        ]
        .into_iter()
        .flatten()
        .flatten()
    }

    /// Current elements of the given REST type (`SUBJECT`, `TEACHER`, `ROOM`, `CLASS`, …).
    pub fn elements(&self, kind: &str) -> Vec<&EntryElement> {
        self.slots()
            .filter_map(|s| s.current.as_ref())
            .filter(|e| e.kind == kind)
            .collect()
    }

    /// Elements that were replaced (e.g. the original teacher of a substitution).
    pub fn removed_elements(&self, kind: &str) -> Vec<&EntryElement> {
        self.slots()
            .filter_map(|s| s.removed.as_ref())
            .filter(|e| e.kind == kind)
            .collect()
    }

    pub fn is_cancelled(&self) -> bool {
        self.status == "CANCELLED"
    }

    /// Anything other than a plain regular lesson.
    pub fn is_changed(&self) -> bool {
        !matches!(self.status.as_str(), "REGULAR" | "" | "TAKING_PLACE")
            || self.slots().any(|s| s.removed.is_some())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Duration {
    #[serde(with = "de::flex_datetime")]
    pub start: NaiveDateTime,
    #[serde(with = "de::flex_datetime")]
    pub end: NaiveDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionSlot {
    pub current: Option<EntryElement>,
    pub removed: Option<EntryElement>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EntryElement {
    #[serde(default, deserialize_with = "de::null_default")]
    pub display_name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub short_name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub long_name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub status: String,
    #[serde(rename = "type")]
    #[serde(default, deserialize_with = "de::null_default")]
    pub kind: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EntryText {
    #[serde(rename = "type")]
    #[serde(default, deserialize_with = "de::null_default")]
    pub kind: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub text: String,
}

// ---------------------------------------------------------------------------
// Lesson detail (`/api/rest/view/v2/calendar-entry/detail`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CalendarDetail {
    #[serde(default, deserialize_with = "de::null_default")]
    pub calendar_entries: Vec<CalendarEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEntry {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(with = "de::flex_datetime")]
    pub start_date_time: NaiveDateTime,
    #[serde(with = "de::flex_datetime")]
    pub end_date_time: NaiveDateTime,
    #[serde(rename = "type")]
    #[serde(default, deserialize_with = "de::null_default")]
    pub kind: String,
    /// `TAKING_PLACE`, `CANCELLED`, …
    #[serde(default, deserialize_with = "de::null_default")]
    pub status: String,
    pub color: Option<String>,
    pub subject: Option<NamedElement>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub teachers: Vec<NamedElement>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub rooms: Vec<NamedElement>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub klasses: Vec<NamedElement>,
    pub sub_type: Option<SubType>,
    /// Lehrstoff.
    pub teaching_content: Option<String>,
    pub lesson_info: Option<String>,
    pub notes_all: Option<String>,
    /// Notes only teachers see.
    #[serde(default)]
    pub notes_staff: Option<String>,
    #[serde(default)]
    pub video_call: Option<VideoCall>,
    /// What the user may change (teachers): `WRITE_NOTES_ALL`, `EDIT_ROOM`, …
    #[serde(default, deserialize_with = "de::null_default")]
    pub permissions: Vec<String>,
    pub subst_text: Option<String>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub homeworks: Vec<DetailHomework>,
    /// Homework given in this lesson (as opposed to `homeworks`, which are due).
    #[serde(default, deserialize_with = "de::null_default")]
    pub homeworks_given: Vec<DetailHomework>,
    pub exam: Option<serde_json::Value>,
    /// For double periods: the individual periods with their own teaching content.
    #[serde(default, deserialize_with = "de::null_default")]
    pub single_entries: Vec<SingleEntry>,
    pub previous_id: Option<i64>,
    pub next_id: Option<i64>,
    /// The lesson (Unterricht) this entry belongs to: grade book, exams, homework.
    #[serde(default)]
    pub lesson: Option<EntryLesson>,
}

/// A lesson's online meeting link.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoCall {
    #[serde(deserialize_with = "de::null_default")]
    pub is_active: bool,
    #[serde(deserialize_with = "de::null_default")]
    pub video_call_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EntryLesson {
    #[serde(default, deserialize_with = "de::null_default")]
    pub lesson_id: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NamedElement {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub display_name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub short_name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub long_name: String,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SubType {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingleEntry {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(with = "de::flex_datetime")]
    pub start_date_time: NaiveDateTime,
    #[serde(with = "de::flex_datetime")]
    pub end_date_time: NaiveDateTime,
    pub teaching_content: Option<String>,
}

/// Homework as embedded in a calendar entry. Shape varies, so keep the useful parts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DetailHomework {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub text: String,
    pub remark: Option<String>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub completed: bool,
    #[serde(with = "de::opt_flex_datetime")]
    pub date_time: Option<NaiveDateTime>,
    #[serde(with = "de::opt_flex_datetime")]
    pub due_date_time: Option<NaiveDateTime>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub attachments: Vec<Attachment>,
}

impl CalendarDetail {
    /// With `homeworkOption=DUE` the server returns, in `homeworks`, both the homework
    /// due on the lesson's day *and* the homework given that day. This sorts them:
    /// given on the lesson's day → `homeworks_given`; due that day (or neither, to
    /// lose nothing) → `homeworks`. Homework given and due the same day is in both.
    pub fn split_given_homework(&mut self) {
        for e in &mut self.calendar_entries {
            let day = e.start_date_time.date();
            for hw in std::mem::take(&mut e.homeworks) {
                let given = hw.date_time.map(|d| d.date()) == Some(day);
                let due = hw.due_date_time.map(|d| d.date()) == Some(day) || !given;
                if given && !e.homeworks_given.iter().any(|h| h.id == hw.id) {
                    e.homeworks_given.push(hw.clone());
                }
                if due {
                    e.homeworks.push(hw);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Homework (`/api/homeworks/lessons`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HomeworkData {
    #[serde(default, deserialize_with = "de::null_default")]
    pub homeworks: Vec<Homework>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub lessons: Vec<HomeworkLesson>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub teachers: Vec<HomeworkTeacher>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub records: Vec<HomeworkRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Homework {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub lesson_id: i64,
    /// Date it was given.
    #[serde(with = "de::untis_date")]
    pub date: NaiveDate,
    #[serde(with = "de::untis_date")]
    pub due_date: NaiveDate,
    #[serde(default, deserialize_with = "de::null_default")]
    pub text: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub remark: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub completed: bool,
    #[serde(default, deserialize_with = "de::null_default")]
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HomeworkLesson {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub subject: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub lesson_type: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HomeworkTeacher {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HomeworkRecord {
    #[serde(default, deserialize_with = "de::null_default")]
    pub homework_id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub teacher_id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub element_ids: Vec<i64>,
}

/// A file attached to homework, a lesson topic or a message. Pass it to
/// [`Backend::download`](crate::Backend::download) to fetch the bytes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Attachment {
    /// Numeric id; 0 if the server uses a non-numeric key (see `source`).
    #[serde(default, deserialize_with = "de::flex_i64")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub name: String,
    /// Download link. The web client calls it `downloadUrl`; it may be relative to the
    /// server or point to external storage.
    #[serde(alias = "downloadUrl")]
    pub url: Option<String>,
    /// How [`Backend::download`](crate::Backend::download) fetches the file. Set by the
    /// client; absent on the wire, where it defaults to [`AttachmentSource::Url`].
    #[serde(default)]
    pub source: AttachmentSource,
}

/// Where an [`Attachment`]'s bytes come from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttachmentSource {
    /// Plain GET of `url` (homework and lesson-topic attachments, OneDrive links).
    #[default]
    Url,
    /// The single inline file of a message: `messages/{message_id}/attachment`.
    MessageBlob { message_id: i64 },
    /// A message file in cloud storage: `messages/{key}/attachmentstorageurl` hands out
    /// a short-lived signed URL.
    MessageStorage { key: String },
}

impl HomeworkData {
    pub fn subject_of(&self, hw: &Homework) -> Option<&str> {
        self.lessons
            .iter()
            .find(|l| l.id == hw.lesson_id)
            .map(|l| l.subject.as_str())
    }

    pub fn teacher_of(&self, hw: &Homework) -> Option<&str> {
        let rec = self.records.iter().find(|r| r.homework_id == hw.id)?;
        self.teachers
            .iter()
            .find(|t| t.id == rec.teacher_id)
            .map(|t| t.name.as_str())
    }
}

// ---------------------------------------------------------------------------
// Exams (`/api/exams`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Exam {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(with = "de::untis_date")]
    pub exam_date: NaiveDate,
    #[serde(with = "de::untis_time")]
    pub start_time: NaiveTime,
    #[serde(with = "de::untis_time")]
    pub end_time: NaiveTime,
    #[serde(default, deserialize_with = "de::null_default")]
    pub exam_type: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub subject: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub text: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub grade: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub teachers: Vec<String>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub rooms: Vec<String>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub student_class: Vec<String>,
}

// ---------------------------------------------------------------------------
// Absences (`/api/classreg/absences/students`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AbsenceData {
    #[serde(default, deserialize_with = "de::null_default")]
    pub absences: Vec<Absence>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Absence {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(with = "de::untis_date")]
    pub start_date: NaiveDate,
    #[serde(with = "de::untis_time")]
    pub start_time: NaiveTime,
    #[serde(with = "de::untis_date")]
    pub end_date: NaiveDate,
    #[serde(with = "de::untis_time")]
    pub end_time: NaiveTime,
    #[serde(default, deserialize_with = "de::null_default")]
    pub is_excused: bool,
    /// Human readable, e.g. `entschuldigt`.
    #[serde(default)]
    pub excuse_status: Option<String>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub reason: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub text: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub created_user: String,
}

// ---------------------------------------------------------------------------
// Klassenbucheinträge (`/api/classreg/classregevents`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassRegEventData {
    #[serde(default, deserialize_with = "de::null_default")]
    pub rows: Vec<ClassRegEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassRegEvent {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(with = "de::untis_date")]
    pub create_date: NaiveDate,
    #[serde(default, with = "de::opt_untis_time")]
    pub create_time: Option<NaiveTime>,
    /// Teacher short name.
    #[serde(default, deserialize_with = "de::null_default")]
    pub creator_name: String,
    /// `STUDENT` or `CLASS`.
    #[serde(default, deserialize_with = "de::null_default")]
    pub elem_type: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub element_name: String,
    pub category_name: Option<String>,
    /// The reason, e.g. "Hausaufgaben vergessen".
    pub event_reason_name: Option<String>,
    pub subject_name: Option<String>,
    #[serde(default, deserialize_with = "de::null_default")]
    pub text: String,
    pub confirmed_by_user_name: Option<String>,
}

// ---------------------------------------------------------------------------
// Klassendienste (`/api/classreg/classservices`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClassServiceData {
    #[serde(default, deserialize_with = "de::null_default")]
    pub class_roles: Vec<ClassRole>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassRole {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub person_id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub fore_name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub long_name: String,
    pub duty: Option<Duty>,
    #[serde(with = "de::untis_date")]
    pub start_date: NaiveDate,
    #[serde(with = "de::untis_date")]
    pub end_date: NaiveDate,
    #[serde(default, deserialize_with = "de::null_default")]
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Duty {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub label: String,
}

// ---------------------------------------------------------------------------
// Grades (`/api/classreg/grade/gradeList`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradeEntry {
    #[serde(default, deserialize_with = "de::null_default")]
    pub subject: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub person_id: i64,
    pub grade: Grade,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grade {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(with = "de::untis_date")]
    pub date: NaiveDate,
    #[serde(default, deserialize_with = "de::null_default")]
    pub text: String,
    pub mark: Option<Mark>,
    pub exam: Option<GradeExam>,
    pub exam_type: Option<ExamType>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Mark {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub mark_value: f64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub mark_display_value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradeExam {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(default, with = "de::opt_untis_date")]
    pub date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ExamType {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub longname: String,
}

// ---------------------------------------------------------------------------
// News / messages of the day (`/api/public/news/newsWidgetData`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NewsData {
    #[serde(default, deserialize_with = "de::null_default")]
    pub messages_of_day: Vec<NewsMessage>,
    pub system_message: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NewsMessage {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub subject: String,
    /// HTML.
    #[serde(default, deserialize_with = "de::null_default")]
    pub text: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub attachments: Vec<Attachment>,
}

// ---------------------------------------------------------------------------
// Time grid (JSON-RPC `getTimegridUnits`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimegridDay {
    /// 1 = Sunday … 7 = Saturday.
    #[serde(default, deserialize_with = "de::null_default")]
    pub day: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub time_units: Vec<TimeUnit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeUnit {
    #[serde(default, deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(with = "de::untis_time")]
    pub start_time: NaiveTime,
    #[serde(with = "de::untis_time")]
    pub end_time: NaiveTime,
}

// ---------------------------------------------------------------------------
// Inbox (`/api/rest/view/v1/messages`). Not available to every role.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Inbox {
    #[serde(default, deserialize_with = "de::null_default")]
    pub incoming_messages: Vec<InboxMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxMessage {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub subject: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub content_preview: String,
    #[serde(default, deserialize_with = "de::null_default")]
    pub has_attachments: bool,
    #[serde(default, deserialize_with = "de::null_default")]
    pub is_message_read: bool,
    pub sender: Option<MessageSender>,
    #[serde(with = "de::opt_flex_datetime", default)]
    pub sent_date_time: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MessageSender {
    #[serde(default, deserialize_with = "de::null_default")]
    pub user_id: i64,
    #[serde(default, deserialize_with = "de::null_default")]
    pub display_name: String,
    pub class_name: Option<String>,
}

// ---------------------------------------------------------------------------
// Batch 2 additions: other timetables, office hours, messages, lesson topics.
// ---------------------------------------------------------------------------

/// A class, teacher, room or student whose timetable can be opened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimetableElement {
    pub kind: ElementType,
    pub id: i64,
    pub short_name: String,
    pub long_name: String,
    /// Optional detail shown under the name (e.g. room building, class teacher).
    #[serde(default)]
    pub extra: String,
}

/// A teacher's office hour (Sprechstunde).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfficeHour {
    pub teacher: String,
    #[serde(default)]
    pub teacher_short: String,
    /// The concrete date, if the server gives one.
    #[serde(default, with = "de::opt_untis_date")]
    pub date: Option<NaiveDate>,
    /// 1 = Monday .. 7 = Sunday, for weekly office hours.
    #[serde(default)]
    pub weekday: u8,
    #[serde(with = "de::untis_time")]
    pub start: NaiveTime,
    #[serde(with = "de::untis_time")]
    pub end: NaiveTime,
    #[serde(default)]
    pub room: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub registration_possible: bool,
}

/// A full inbox message.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MessageDetail {
    pub id: i64,
    pub subject: String,
    /// HTML or plain text.
    pub body: String,
    pub sender: Option<MessageSender>,
    #[serde(default, with = "de::opt_flex_datetime")]
    pub sent: Option<NaiveDateTime>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    /// The sender allows replies.
    #[serde(default)]
    pub reply_allowed: bool,
}

/// Lehrstoff of one lesson (for the per-subject history).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LessonTopic {
    #[serde(with = "de::flex_date")]
    pub date: NaiveDate,
    #[serde(with = "de::untis_time")]
    pub start: NaiveTime,
    #[serde(with = "de::untis_time")]
    pub end: NaiveTime,
    /// Subject short name, e.g. "M".
    pub subject: String,
    #[serde(default)]
    pub subject_long: String,
    #[serde(default)]
    pub teacher: String,
    pub topic: String,
}

/// For parent accounts: a child whose data can be shown.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentRef {
    pub id: i64,
    pub name: String,
}
