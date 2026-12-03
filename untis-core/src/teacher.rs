//! Teacher features: the class register of a lesson (students, attendance, Lehrstoff,
//! homework, Klassenbuch entries) over the Untis Mobile JSON-RPC interface.
//!
//! Request and response shapes: docs/TEACHER-API-GAPS.md (from the Untis Mobile app's
//! request builders). Writes are unverified against a live teacher account; the offline
//! [`crate::Demo`] implements the same calls in memory.
//!
//! Dates in this interface are school-local: `yyyy-MM-dd`, times `'T'HH:mm`, date-times
//! `yyyy-MM-dd'T'HH:mm` (sometimes with a meaningless `Z`).

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Result, Untis, de};

/// What a teacher may do in a lesson (`getPeriodData2017.can`). Unknown values from
/// newer servers are kept as strings and ignored.
pub mod right {
    pub const READ_ABSENCES: &str = "READ_STUD_ABSENCE";
    pub const WRITE_ABSENCES: &str = "WRITE_STUD_ABSENCE";
    pub const READ_TOPIC: &str = "READ_LESSONTOPIC";
    pub const WRITE_TOPIC: &str = "WRITE_LESSONTOPIC";
    pub const READ_HOMEWORK: &str = "READ_HOMEWORK";
    pub const WRITE_HOMEWORK: &str = "WRITE_HOMEWORK";
    pub const READ_EVENTS: &str = "READ_CLASSREGEVENT";
    pub const WRITE_EVENTS: &str = "WRITE_CLASSREGEVENT";
    pub const DELETE_EVENTS: &str = "DELETE_CLASSREGEVENT";
}

/// Master data and settings a teacher needs (`getUserData2017`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TeacherData {
    /// The teacher's own element id.
    pub teacher_id: i64,
    pub display_name: String,
    /// Classes the teacher leads (class teacher / Klassenvorstand).
    pub class_ids: Vec<i64>,
    /// `UMRight` values, e.g. `CLASSREGISTER`, `W_EXCUSE`.
    pub rights: Vec<String>,
    pub absence_reasons: Vec<Reason>,
    pub excuse_statuses: Vec<ExcuseStatus>,
    pub event_reasons: Vec<EventReason>,
    pub event_reason_groups: Vec<Reason>,
    /// Absences must be confirmed as checked for every lesson.
    pub absence_check_required: bool,
    pub default_absence_reason_id: i64,
    pub default_lateness_reason_id: i64,
    /// Whether teachers pick a reason / write a text for an absence.
    pub show_absence_reason: bool,
    pub show_absence_text: bool,
    /// Where a new absence ends by default: `END_OF_PERIOD`, `END_OF_DAY` or `CUSTOM`.
    pub default_absence_end: String,
    /// `HH:mm` for `CUSTOM` (and the school day's end when set).
    pub custom_absence_end: String,
    /// Class services (Klassendienste): `masterData.duties`.
    pub duties: Vec<Reason>,
    /// The school's classes (`masterData.klassen`): names for class ids.
    pub classes: Vec<Reason>,
    /// The school's rooms (`masterData.rooms`): names for room ids.
    pub rooms: Vec<Reason>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Reason {
    #[serde(deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(deserialize_with = "de::null_default")]
    pub long_name: String,
    #[serde(deserialize_with = "de::null_default")]
    pub active: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExcuseStatus {
    #[serde(deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(deserialize_with = "de::null_default")]
    pub long_name: String,
    #[serde(deserialize_with = "de::null_default")]
    pub excused: bool,
    #[serde(deserialize_with = "de::null_default")]
    pub active: bool,
}

/// A Klassenbuch entry category ("Hausaufgabe vergessen", "Lob", …).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EventReason {
    #[serde(deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(deserialize_with = "de::null_default")]
    pub long_name: String,
    /// `STUDENT` or `CLASS`: what the entry is about.
    #[serde(deserialize_with = "de::null_default")]
    pub element_type: String,
    #[serde(deserialize_with = "de::null_default")]
    pub group_id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub active: bool,
}

/// The class register of one lesson (a block of periods counts as one).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LessonRegister {
    /// The period ids of the lesson (all periods of a block).
    pub tt_ids: Vec<i64>,
    /// The lesson's students, sorted by last name. Birth dates are never kept.
    pub students: Vec<RegisterStudent>,
    pub absences: Vec<StudentAbsence>,
    pub absence_checked: bool,
    pub topic: String,
    pub homework: Vec<LessonHomework>,
    pub events: Vec<RegisterEvent>,
    /// [`right`] values for this lesson.
    pub can: Vec<String>,
    /// Students exempt from this subject (Befreiungen).
    pub exemptions: Vec<Exemption>,
    /// Class services held by students of the lesson (Klassendienste).
    pub class_roles: Vec<LessonClassRole>,
    /// Students away at an activity or exam that takes priority (`prioritizedAttendances`).
    pub away: Vec<AwayAttendance>,
}

/// `UMStudentExemption` (the parts the app shows).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Exemption {
    #[serde(deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub student_id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub exemption_reason: String,
    #[serde(deserialize_with = "de::null_default")]
    pub text: String,
}

/// `UMClassRole`: a student's class service. The duty's name is in [`TeacherData::duties`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LessonClassRole {
    #[serde(deserialize_with = "de::null_default")]
    pub duty_id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub student_id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub text: String,
}

/// `UMPrioritizedAttendance`: the student attends an activity or exam instead.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AwayAttendance {
    #[serde(deserialize_with = "de::null_default")]
    pub student_id: i64,
    /// `ACTIVITY` or `EXAM`.
    #[serde(deserialize_with = "de::null_default")]
    pub activity_type: String,
    #[serde(deserialize_with = "de::null_default")]
    pub start_date_time: String,
    #[serde(deserialize_with = "de::null_default")]
    pub end_date_time: String,
}

impl LessonRegister {
    pub fn can(&self, right: &str) -> bool {
        self.can.iter().any(|c| c == right)
    }

    /// The student's absences in this lesson.
    pub fn absences_of(&self, student_id: i64) -> impl Iterator<Item = &StudentAbsence> {
        self.absences
            .iter()
            .filter(move |a| a.student_id == student_id)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RegisterStudent {
    #[serde(deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub first_name: String,
    #[serde(deserialize_with = "de::null_default")]
    pub last_name: String,
    #[serde(deserialize_with = "de::null_default")]
    pub klasse_id: i64,
}

/// `UMStudentAbsence` (the parts the app uses).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StudentAbsence {
    #[serde(deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub student_id: i64,
    /// `yyyy-MM-ddTHH:mm[Z]`, school-local.
    #[serde(deserialize_with = "de::null_default")]
    pub start_date_time: String,
    #[serde(deserialize_with = "de::null_default")]
    pub end_date_time: String,
    #[serde(deserialize_with = "de::null_default")]
    pub absence_reason_id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub absence_reason: String,
    #[serde(deserialize_with = "de::null_default")]
    pub excused: bool,
    #[serde(deserialize_with = "de::null_default")]
    pub text: String,
    /// The excuse (Entschuldigung), if one was recorded.
    pub excuse: Option<Excuse>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Excuse {
    #[serde(deserialize_with = "de::null_default")]
    pub excuse_status_id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub text: String,
}

/// Absences and Klassenbuch entries of a class over some days (class teachers).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassAbsences {
    pub students: Vec<RegisterStudent>,
    pub absences: Vec<StudentAbsence>,
    /// Newest first.
    pub events: Vec<RegisterEvent>,
}

/// The teacher's appointments at the parents' day (`getPDayAppointments`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ParentsDay {
    pub name: String,
    pub start: Option<NaiveDateTime>,
    pub end: Option<NaiveDateTime>,
    pub appointments: Vec<ParentsDayAppointment>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ParentsDayAppointment {
    pub start: Option<NaiveDateTime>,
    pub end: Option<NaiveDateTime>,
    pub room_id: i64,
    pub cancelled: bool,
    pub student_ids: Vec<i64>,
    /// Names of those students, when the server sends them.
    pub students: Vec<String>,
}

/// Reads `getPDayAppointments`. The nesting is not certain, so `pDay` and the
/// appointments are looked up at the top and inside `result`; student names come from
/// `referencedStudents` / `students` lists when present.
pub fn parse_parents_day(v: &Value) -> ParentsDay {
    let root = if v.get("appointments").is_some() || v.get("pDay").is_some() { v } else { v.get("result").unwrap_or(v) };
    let dt = |x: Option<&Value>| x.and_then(Value::as_str).and_then(parse_dt);
    let mut names: Vec<(i64, String)> = Vec::new();
    for key in ["referencedStudents", "students"] {
        for s in root.get(key).and_then(Value::as_array).into_iter().flatten() {
            let id = s.get("id").and_then(Value::as_i64).unwrap_or(0);
            let name = s
                .get("displayName")
                .and_then(Value::as_str)
                .map(String::from)
                .unwrap_or_else(|| {
                    let f = s.get("firstName").and_then(Value::as_str).unwrap_or_default();
                    let l = s.get("lastName").and_then(Value::as_str).unwrap_or_default();
                    format!("{f} {l}").trim().to_string()
                });
            if id > 0 && !name.is_empty() {
                names.push((id, name));
            }
        }
    }
    let p = root.get("pDay");
    let mut appointments: Vec<ParentsDayAppointment> = root
        .get("appointments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|a| {
            let student_ids: Vec<i64> = a
                .get("studentSubjects")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|x| x.get("studentId").and_then(Value::as_i64))
                .collect();
            ParentsDayAppointment {
                start: dt(a.get("startDateTime")),
                end: dt(a.get("endDateTime")),
                room_id: a.get("roomId").and_then(Value::as_i64).unwrap_or(0),
                cancelled: a.get("cancelled").and_then(Value::as_bool).unwrap_or(false),
                students: student_ids
                    .iter()
                    .filter_map(|id| names.iter().find(|n| n.0 == *id).map(|n| n.1.clone()))
                    .collect(),
                student_ids,
            }
        })
        .collect();
    appointments.sort_by_key(|a| a.start);
    ParentsDay {
        name: p.and_then(|p| p.get("name")).and_then(Value::as_str).unwrap_or_default().to_string(),
        start: dt(p.and_then(|p| p.get("startDateTime"))),
        end: dt(p.and_then(|p| p.get("endDateTime"))),
        appointments,
    }
}

/// A changed absence: reason, text and times (`editAbsence2017`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AbsenceEdit {
    pub id: i64,
    pub period_id: i64,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    /// 0 = no reason.
    pub reason_id: i64,
    pub text: String,
    /// Kept as they are (0 / empty when none).
    pub excuse_status_id: i64,
    pub excuse_text: String,
}

impl StudentAbsence {
    pub fn start(&self) -> Option<NaiveDateTime> {
        parse_dt(&self.start_date_time)
    }
    pub fn end(&self) -> Option<NaiveDateTime> {
        parse_dt(&self.end_date_time)
    }
}

/// Homework given in a lesson (`UMHomeWork`). `id` 0 = new.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LessonHomework {
    #[serde(deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub lesson_id: i64,
    /// `yyyy-MM-dd`: the day it was given.
    #[serde(deserialize_with = "de::null_default")]
    pub start_date: String,
    /// `yyyy-MM-dd`: the day it is due.
    #[serde(deserialize_with = "de::null_default")]
    pub end_date: String,
    #[serde(deserialize_with = "de::null_default")]
    pub text: String,
    /// Only teachers see it.
    #[serde(deserialize_with = "de::null_default")]
    pub remark: String,
    #[serde(deserialize_with = "de::null_default")]
    pub completed: bool,
}

/// A Klassenbuch entry (`UMClassRegEvent`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RegisterEvent {
    #[serde(deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub event_reason_id: i64,
    /// The student (or class) it is about.
    #[serde(deserialize_with = "de::null_default")]
    pub element_id: i64,
    /// `STUDENT` or `CLASS`.
    #[serde(deserialize_with = "de::null_default")]
    pub element_type: String,
    #[serde(deserialize_with = "de::null_default")]
    pub text: String,
    /// `yyyy-MM-ddTHH:mm`, school-local.
    #[serde(deserialize_with = "de::null_default")]
    pub date_time: String,
    /// Whether this teacher may edit / delete it (e.g. not a colleague's entry).
    #[serde(deserialize_with = "de::null_default")]
    pub write: bool,
    #[serde(deserialize_with = "de::null_default")]
    pub delete: bool,
}

/// A new or edited Klassenbuch entry about one student or the whole class.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EventDraft {
    /// 0 for a new entry.
    pub id: i64,
    /// 0 = no category.
    pub reason_id: i64,
    /// The student, or the class when `for_class`.
    pub element_id: i64,
    /// An entry about the whole class (visible to the class and its parents).
    pub for_class: bool,
    pub at: NaiveDateTime,
    pub text: String,
}

/// `yyyy-MM-ddTHH:mm[:ss][Z]` → local date-time.
pub fn parse_dt(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim_end_matches('Z');
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S"))
        .ok()
}

fn hm(t: NaiveTime) -> String {
    t.format("T%H:%M").to_string()
}

impl Untis {
    pub(crate) async fn teacher_data_live(&mut self) -> Result<TeacherData> {
        let v: Value = self.intern("getUserData2017", json!({})).await?;
        let list = |p: &str| v.pointer(p).cloned().unwrap_or(Value::Array(vec![]));
        let int = |p: &str| v.pointer(p).and_then(Value::as_i64).unwrap_or(0);
        Ok(TeacherData {
            teacher_id: int("/userData/elemId"),
            display_name: v
                .pointer("/userData/displayName")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            class_ids: serde_json::from_value(list("/userData/klassenIds")).unwrap_or_default(),
            rights: serde_json::from_value(list("/userData/rights")).unwrap_or_default(),
            absence_reasons: serde_json::from_value(list("/masterData/absenceReasons"))?,
            excuse_statuses: serde_json::from_value(list("/masterData/excuseStatuses"))?,
            event_reasons: serde_json::from_value(list("/masterData/eventReasons"))?,
            event_reason_groups: serde_json::from_value(list("/masterData/eventReasonGroups"))?,
            absence_check_required: v
                .pointer("/settings/absenceCheckRequired")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            default_absence_reason_id: int("/settings/defaultAbsenceReasonId"),
            default_lateness_reason_id: int("/settings/defaultLatenessReasonId"),
            // Shown unless the school turned them off.
            show_absence_reason: v.pointer("/settings/showAbsenceReason").and_then(Value::as_bool).unwrap_or(true),
            show_absence_text: v.pointer("/settings/showAbsenceText").and_then(Value::as_bool).unwrap_or(true),
            default_absence_end: v
                .pointer("/settings/defaultAbsenceEndTime")
                .and_then(Value::as_str)
                .unwrap_or("END_OF_PERIOD")
                .to_string(),
            custom_absence_end: v
                .pointer("/settings/customAbsenceEndTime")
                .and_then(|x| x.as_str().map(String::from).or_else(|| x.as_i64().map(|n| format!("{:02}:{:02}", n / 100, n % 100))))
                .unwrap_or_default()
                .trim_start_matches('T')
                .to_string(),
            duties: serde_json::from_value(list("/masterData/duties")).unwrap_or_default(),
            classes: serde_json::from_value(list("/masterData/klassen")).unwrap_or_default(),
            rooms: serde_json::from_value(list("/masterData/rooms")).unwrap_or_default(),
        })
    }

    pub(crate) async fn lesson_register_live(&mut self, tt_ids: &[i64]) -> Result<LessonRegister> {
        let v: Value = self
            .intern("getPeriodData2017", json!({ "ttIds": tt_ids }))
            .await?;
        let mut students: Vec<RegisterStudent> = v
            .get("referencedStudents")
            .cloned()
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default();
        let mut reg = LessonRegister {
            tt_ids: tt_ids.to_vec(),
            ..Default::default()
        };
        let mut ids: Vec<i64> = Vec::new();
        for tt in tt_ids {
            let Some(p) = v.pointer(&format!("/dataByTTId/{tt}")) else {
                continue;
            };
            let get = |k: &str| p.get(k).cloned().unwrap_or(Value::Null);
            ids.extend(serde_json::from_value::<Vec<i64>>(get("studentIds")).unwrap_or_default());
            // Students the lesson no longer has (newer servers).
            let removed: Vec<i64> = get("studentAssignments")
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|s| {
                            s.get("assignmentType").and_then(Value::as_str) == Some("REMOVED")
                        })
                        .filter_map(|s| s.get("studentId").and_then(Value::as_i64))
                        .collect()
                })
                .unwrap_or_default();
            ids.retain(|i| !removed.contains(i));
            reg.absences.extend(
                serde_json::from_value::<Vec<StudentAbsence>>(get("absences")).unwrap_or_default(),
            );
            reg.events.extend(
                serde_json::from_value::<Vec<RegisterEvent>>(get("classRegEvents"))
                    .unwrap_or_default(),
            );
            reg.exemptions.extend(serde_json::from_value::<Vec<Exemption>>(get("exemptions")).unwrap_or_default());
            reg.class_roles.extend(serde_json::from_value::<Vec<LessonClassRole>>(get("classRoles")).unwrap_or_default());
            reg.away.extend(serde_json::from_value::<Vec<AwayAttendance>>(get("prioritizedAttendances")).unwrap_or_default());
            for h in
                serde_json::from_value::<Vec<LessonHomework>>(get("homeWorks")).unwrap_or_default()
            {
                if !reg.homework.iter().any(|x| x.id == h.id) {
                    reg.homework.push(h);
                }
            }
            if reg.topic.is_empty() {
                reg.topic = p
                    .pointer("/topic/text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
            }
            // A block is checked only when every period is.
            let checked = p
                .get("absenceChecked")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            reg.absence_checked = if *tt == tt_ids[0] {
                checked
            } else {
                reg.absence_checked && checked
            };
            if reg.can.is_empty() {
                reg.can = serde_json::from_value(get("can")).unwrap_or_default();
            }
        }
        reg.absences.sort_by(|a, b| a.id.cmp(&b.id));
        reg.absences.dedup_by_key(|a| a.id);
        reg.events.sort_by(|a, b| a.id.cmp(&b.id));
        reg.events.dedup_by_key(|e| e.id);
        reg.exemptions.dedup_by_key(|x| (x.id, x.student_id));
        reg.class_roles.sort_by_key(|r| (r.duty_id, r.student_id));
        reg.class_roles.dedup();
        reg.away.dedup();
        students.retain(|s| ids.contains(&s.id));
        students.sort_by(|a, b| (&a.last_name, &a.first_name).cmp(&(&b.last_name, &b.first_name)));
        reg.students = students;
        Ok(reg)
    }

    pub(crate) async fn mark_absent_live(
        &mut self,
        period_id: i64,
        student_id: i64,
        start: NaiveTime,
        end: NaiveTime,
    ) -> Result<Vec<StudentAbsence>> {
        let v: Value = self
            .intern(
                "createImmediateAbsence2017",
                json!({ "periodId": period_id, "studentId": student_id,
                        "startTime": hm(start), "endTime": hm(end) }),
            )
            .await?;
        Ok(
            serde_json::from_value(v.get("absences").cloned().unwrap_or_default())
                .unwrap_or_default(),
        )
    }

    pub(crate) async fn mark_late_live(
        &mut self,
        period_id: i64,
        student_id: i64,
    ) -> Result<Vec<StudentAbsence>> {
        let v: Value = self
            .intern(
                "createImmediateLateness2017",
                json!({ "periodId": period_id, "studentId": student_id }),
            )
            .await?;
        Ok(
            serde_json::from_value(v.get("absences").cloned().unwrap_or_default())
                .unwrap_or_default(),
        )
    }

    /// Changes an absence. On overlapping absences (`conflicts`) it is sent again with
    /// `COMBINE`, which merges them, like the official app.
    pub(crate) async fn edit_absence_live(&mut self, a: &AbsenceEdit) -> Result<()> {
        let dt = |d: NaiveDateTime| d.format("%Y-%m-%dT%H:%MZ").to_string();
        let mut strategy = "WRITE";
        for _ in 0..2 {
            let v: Value = self
                .intern(
                    "editAbsence2017",
                    json!({ "absenceId": a.id, "periodId": a.period_id,
                            "startDateTime": dt(a.start), "endDateTime": dt(a.end),
                            "absenceReasonId": a.reason_id, "manualNotificationStatus": "NOT_NOTIFIED",
                            "text": a.text.trim(), "excuseStatusId": a.excuse_status_id,
                            "excuseText": a.excuse_text.trim(), "strategy": strategy }),
                )
                .await?;
            let conflicts = v
                .pointer("/result/conflicts")
                .and_then(Value::as_array)
                .is_some_and(|c| !c.is_empty());
            if !conflicts || strategy == "COMBINE" {
                return Ok(());
            }
            strategy = "COMBINE";
        }
        Ok(())
    }

    /// Earlier Lehrstoff of the same lesson, newest first (suggestions only).
    pub(crate) async fn previous_topics_live(&mut self, period_id: i64) -> Result<Vec<String>> {
        let v: Value = self
            .intern("getLessonTopic2017", json!({ "periodId": period_id }))
            .await?;
        let mut out: Vec<String> = Vec::new();
        for t in v.get("previousTopics").and_then(Value::as_array).into_iter().flatten() {
            let text = t.get("text").and_then(Value::as_str).unwrap_or_default().trim();
            if !text.is_empty() && !out.iter().any(|x| x == text) {
                out.push(text.to_string());
            }
        }
        Ok(out)
    }

    pub(crate) async fn delete_absence_live(&mut self, absence_id: i64) -> Result<()> {
        let _: Value = self
            .intern("deleteAbsence2017", json!({ "absenceId": absence_id }))
            .await?;
        Ok(())
    }

    pub(crate) async fn absences_checked_live(&mut self, tt_ids: &[i64]) -> Result<()> {
        // `ttIds` with every period of the block; `periodIds` (as some clients send)
        // is ignored by the server.
        let _: Value = self
            .intern("submitAbsencesChecked2017", json!({ "ttIds": tt_ids }))
            .await?;
        Ok(())
    }

    pub(crate) async fn save_topic_live(&mut self, tt_id: i64, text: &str) -> Result<()> {
        let _: Value = self
            .intern(
                "submitLessonTopic",
                json!({ "ttId": tt_id, "lessonTopic": text.trim() }),
            )
            .await?;
        Ok(())
    }

    /// Creates (`id` 0) or updates homework; returns its id. `tt_id` 0 deletes it.
    pub(crate) async fn save_homework_live(
        &mut self,
        tt_id: i64,
        hw: &LessonHomework,
    ) -> Result<i64> {
        let v: Value = self
            .intern(
                "submitHomeWork",
                json!({ "ttId": tt_id, "homeWork": {
                    "id": hw.id, "lessonId": hw.lesson_id,
                    "startDate": hw.start_date, "endDate": hw.end_date,
                    "text": hw.text.trim(), "remark": hw.remark.trim(), "completed": false,
                }}),
            )
            .await?;
        Ok(v.get("submittedHomeWorkId")
            .and_then(Value::as_i64)
            .unwrap_or(hw.id))
    }

    /// Creates (`id` 0) or updates an entry about a student. `tt_id` 0 deletes it.
    pub(crate) async fn save_event_live(
        &mut self,
        tt_id: i64,
        e: &EventDraft,
    ) -> Result<Option<RegisterEvent>> {
        let v: Value = self
            .intern(
                "submitClassRegEvents",
                json!({ "ttId": tt_id, "event": {
                    "id": e.id, "reasonId": e.reason_id,
                    // WebUntis element types: 1 = class, 5 = student.
                    "element": { "id": e.element_id, "type": if e.for_class { 1 } else { 5 } },
                    "date": e.at.date().format("%Y-%m-%d").to_string(),
                    "startTime": hm(e.at.time()),
                    "text": e.text.trim(),
                }}),
            )
            .await?;
        Ok(v.get("classRegEvent")
            .filter(|x| !x.is_null())
            .cloned()
            .map(serde_json::from_value)
            .transpose()?)
    }
}

impl Untis {
    pub(crate) async fn class_absences_live(&mut self, class_id: i64, start: NaiveDate, end: NaiveDate) -> Result<ClassAbsences> {
        let v: Value = self
            .intern(
                "getClassregData2017",
                json!({ "klasseId": class_id, "startDate": ymd(start), "endDate": ymd(end) }),
            )
            .await?;
        let mut students: Vec<RegisterStudent> =
            serde_json::from_value(v.get("referencedStudents").cloned().unwrap_or_default()).unwrap_or_default();
        students.sort_by(|a, b| (&a.last_name, &a.first_name).cmp(&(&b.last_name, &b.first_name)));
        let mut absences: Vec<StudentAbsence> =
            serde_json::from_value(v.get("absences").cloned().unwrap_or_default()).unwrap_or_default();
        absences.sort_by(|a, b| b.start_date_time.cmp(&a.start_date_time));
        let mut events: Vec<RegisterEvent> =
            serde_json::from_value(v.get("classRegEvents").cloned().unwrap_or_default()).unwrap_or_default();
        events.sort_by(|a, b| b.date_time.cmp(&a.date_time));
        Ok(ClassAbsences { students, absences, events })
    }

    pub(crate) async fn parents_day_live(&mut self) -> Result<ParentsDay> {
        let v: Value = self.intern("getPDayAppointments", json!({})).await?;
        Ok(parse_parents_day(&v))
    }

    pub(crate) async fn excuse_absence_live(&mut self, absence_id: i64, status_id: i64, text: &str) -> Result<()> {
        let _: Value = self
            .intern(
                "submitExcuse2017",
                json!({ "absenceId": absence_id, "excuseStatusId": status_id, "text": text.trim(), "date": null }),
            )
            .await?;
        Ok(())
    }
}

/// `yyyy-MM-dd` for homework dates.
pub fn ymd(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_parents_day() {
        let p = parse_parents_day(&json!({
            "pDay": {"id": 1, "name": "Elternsprechtag", "startDateTime": "2026-12-14T16:00", "endDateTime": "2026-12-14T19:00"},
            "appointments": [
                {"id": 2, "startDateTime": "2026-12-14T16:10", "endDateTime": "2026-12-14T16:20", "teacherId": 101, "roomId": 304,
                 "cancelled": false, "studentSubjects": [{"studentId": 7, "subjectIds": [12]}]},
                {"id": 1, "startDateTime": "2026-12-14T16:00", "endDateTime": "2026-12-14T16:10", "roomId": 304, "cancelled": true, "studentSubjects": []}
            ],
            "referencedStudents": [{"id": 7, "firstName": "Anna", "lastName": "Berg"}]
        }));
        assert_eq!(p.name, "Elternsprechtag");
        assert!(p.appointments[0].cancelled, "sorted by time");
        assert_eq!(p.appointments[1].students, ["Anna Berg"]);
    }

    #[test]
    fn parses_register_shapes() {
        let a: StudentAbsence = serde_json::from_value(json!({
            "id": 9001, "studentId": 1003, "klasseId": 501,
            "startDateTime": "2026-12-03T08:00Z", "endDateTime": "2026-12-03T08:45Z",
            "absenceReasonId": 47, "absenceReason": "krank", "excused": false,
            "excuse": null, "text": null, "birthDate": "2010-01-01"
        }))
        .unwrap();
        assert_eq!(a.start().unwrap().format("%H:%M").to_string(), "08:00");
        assert_eq!(a.text, "");
        let e: RegisterEvent = serde_json::from_value(json!({
            "id": 77, "eventReasonId": 65, "elementId": 1004, "elementType": "STUDENT",
            "text": "Handy", "dateTime": "2026-12-03T08:20", "write": true, "delete": true
        }))
        .unwrap();
        assert!(e.delete && e.element_type == "STUDENT");
        let s: RegisterStudent = serde_json::from_value(json!({
            "id": 1, "firstName": "Anna", "lastName": "Berg", "klasseId": 501,
            "birthDate": "2011-02-03", "imageUrl": null
        }))
        .unwrap();
        assert_eq!(s.last_name, "Berg");
    }
}
