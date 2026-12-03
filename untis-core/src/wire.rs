//! Wire formats of the batch 2 endpoints and their conversion into the public models.
//! Shared by the live client and the demo, so both decode the same JSON the same way.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};
use serde::Deserialize;
use serde_json::Value;

use crate::{
    Attachment, AttachmentSource, ElementType, LessonTopic, MessageDetail, MessageSender,
    OfficeHour, TimetableDay, TimetableElement, de,
};

// ---------------------------------------------------------------------------
// Timetable menu / filter (`api/rest/view/v1/timetable/{menu,filter}`)
// ---------------------------------------------------------------------------

/// `timetable/menu`: which resource types the user may open.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct TimetableMenu {
    /// `CLASS`, `TEACHER`, `ROOM`, `STUDENT`, `SUBJECT`, `RESOURCE`.
    #[serde(deserialize_with = "de::null_default")]
    pub available_timetables: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct FilterRef {
    #[serde(deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub display_name: String,
    #[serde(deserialize_with = "de::null_default")]
    pub short_name: String,
    #[serde(deserialize_with = "de::null_default")]
    pub long_name: String,
}

impl FilterRef {
    fn short(&self) -> &str {
        if self.short_name.is_empty() {
            &self.display_name
        } else {
            &self.short_name
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct FilterClass {
    #[serde(rename = "class")]
    pub klass: FilterRef,
    pub class_teacher1: Option<FilterRef>,
    pub class_teacher2: Option<FilterRef>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct FilterTeacher {
    pub teacher: FilterRef,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct FilterRoom {
    pub room: FilterRef,
    pub capacity: Option<i64>,
    /// Shape not confirmed (rooms are forbidden for the test account); read leniently.
    pub building: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct FilterStudentClass {
    #[serde(rename = "class")]
    pub klass: FilterRef,
    pub date_range: Option<crate::DateRange>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct FilterStudent {
    pub student: FilterRef,
    #[serde(deserialize_with = "de::null_default")]
    pub classes: Vec<FilterStudentClass>,
}

impl FilterStudent {
    /// The class the student is in on `date` (or the last one listed).
    pub fn class_on(&self, date: NaiveDate) -> Option<&FilterRef> {
        self.classes
            .iter()
            .find(|c| {
                c.date_range
                    .as_ref()
                    .is_some_and(|r| r.start <= date && date <= r.end)
            })
            .or(self.classes.last())
            .map(|c| &c.klass)
    }
}

/// `timetable/filter?resourceType=…`: the elements of one type the user may open.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct TimetableFilter {
    pub pre_selected: Option<FilterRef>,
    #[serde(deserialize_with = "de::null_default")]
    pub classes: Vec<FilterClass>,
    #[serde(deserialize_with = "de::null_default")]
    pub teachers: Vec<FilterTeacher>,
    #[serde(deserialize_with = "de::null_default")]
    pub rooms: Vec<FilterRoom>,
    #[serde(deserialize_with = "de::null_default")]
    pub students: Vec<FilterStudent>,
}

/// Untis uses `-`, `--`, `----` … as placeholder classes/teachers; nobody wants them.
fn is_placeholder(r: &FilterRef) -> bool {
    let n = r.short();
    n.is_empty() || n.chars().all(|c| c == '-')
}

fn element(kind: ElementType, r: &FilterRef, extra: String) -> TimetableElement {
    TimetableElement {
        kind,
        id: r.id,
        short_name: r.short().to_string(),
        long_name: if r.long_name.is_empty() {
            r.display_name.clone()
        } else {
            r.long_name.clone()
        },
        extra,
    }
}

impl TimetableFilter {
    /// Classes, teachers and rooms in this response. The pre-selected (own) class, or
    /// `own_class`, comes first; the rest keep the server's order.
    pub fn elements(&self, own_class: i64) -> Vec<TimetableElement> {
        let own = self
            .pre_selected
            .as_ref()
            .map(|p| p.id)
            .filter(|_| !self.classes.is_empty())
            .unwrap_or(own_class);
        let mut classes: Vec<TimetableElement> = self
            .classes
            .iter()
            .filter(|c| !is_placeholder(&c.klass))
            .map(|c| {
                let teachers: Vec<&str> = [&c.class_teacher1, &c.class_teacher2]
                    .into_iter()
                    .flatten()
                    .map(|t| {
                        if t.long_name.is_empty() {
                            t.display_name.as_str()
                        } else {
                            t.long_name.as_str()
                        }
                    })
                    .collect();
                element(ElementType::Class, &c.klass, teachers.join(", "))
            })
            .collect();
        classes.sort_by_key(|c| c.id != own);
        let teachers = self
            .teachers
            .iter()
            .filter(|t| !is_placeholder(&t.teacher))
            .map(|t| element(ElementType::Teacher, &t.teacher, String::new()));
        let rooms = self
            .rooms
            .iter()
            .filter(|r| !is_placeholder(&r.room))
            .map(|r| {
                let building = match &r.building {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Object(o)) => o
                        .get("displayName")
                        .or_else(|| o.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    _ => String::new(),
                };
                let capacity = r
                    .capacity
                    .filter(|c| *c > 0)
                    .map(|c| format!("{c} Plätze"))
                    .unwrap_or_default();
                let extra = [building, capacity]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                element(ElementType::Room, &r.room, extra)
            });
        classes.into_iter().chain(teachers).chain(rooms).collect()
    }
}

/// `api/rest/view/v2/timetable/availableRooms` entries.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct AvailableRoom {
    #[serde(deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub name: String,
    #[serde(deserialize_with = "de::null_default")]
    pub display_name: String,
    #[serde(deserialize_with = "de::null_default")]
    pub long_name: String,
}

impl From<AvailableRoom> for TimetableElement {
    fn from(r: AvailableRoom) -> Self {
        let short = if r.display_name.is_empty() {
            r.name
        } else {
            r.display_name
        };
        TimetableElement {
            kind: ElementType::Room,
            id: r.id,
            long_name: if r.long_name.is_empty() {
                short.clone()
            } else {
                r.long_name
            },
            short_name: short,
            extra: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Office hours (`api/public/officehours/{settings,hours}`)
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct OfficeHourSettings {
    #[serde(deserialize_with = "de::null_default")]
    pub allow_registration: bool,
    /// Shown instead of a time for "by appointment" entries.
    #[serde(deserialize_with = "de::null_default")]
    pub no_appointment_msg: String,
}

/// One row of `officehours/hours`. Field names come from the web client's column
/// definitions; the test school publishes no office hours, so this is unverified.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct OfficeHourWire {
    /// Teacher as displayed (usually the short name).
    #[serde(deserialize_with = "de::null_default")]
    pub teacher: String,
    #[serde(deserialize_with = "de::null_default")]
    pub teacher_full_name: String,
    #[serde(with = "de::opt_untis_date")]
    pub date: Option<NaiveDate>,
    #[serde(with = "de::opt_untis_time")]
    pub start_time: Option<NaiveTime>,
    #[serde(with = "de::opt_untis_time")]
    pub end_time: Option<NaiveTime>,
    /// String or list of names.
    pub rooms: Option<Value>,
    #[serde(deserialize_with = "de::null_default")]
    pub email: String,
    #[serde(deserialize_with = "de::null_default")]
    pub phone: String,
    #[serde(deserialize_with = "de::null_default")]
    pub text_by_no_appointment: String,
    pub available: Option<bool>,
    #[serde(deserialize_with = "de::null_default")]
    pub registered: bool,
}

fn value_text(v: &Option<Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| match x {
                Value::String(s) => s.clone(),
                Value::Object(o) => o
                    .get("displayName")
                    .or_else(|| o.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                other => other.to_string(),
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

impl OfficeHourWire {
    /// Entries without times are "by appointment": start = end = 00:00, and `text` says so.
    pub fn into_model(self, settings: &OfficeHourSettings) -> OfficeHour {
        let (teacher, teacher_short) = if self.teacher_full_name.is_empty() {
            (self.teacher, String::new())
        } else {
            (self.teacher_full_name, self.teacher)
        };
        let text = if self.start_time.is_none() {
            [
                self.text_by_no_appointment.as_str(),
                settings.no_appointment_msg.as_str(),
            ]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or_default()
            .to_string()
        } else {
            self.text_by_no_appointment
        };
        OfficeHour {
            teacher,
            teacher_short,
            date: self.date,
            weekday: self
                .date
                .map(|d| d.weekday().number_from_monday() as u8)
                .unwrap_or(0),
            start: self.start_time.unwrap_or(NaiveTime::MIN),
            end: self.end_time.unwrap_or(NaiveTime::MIN),
            room: value_text(&self.rooms),
            email: self.email,
            phone: self.phone,
            text,
            registration_possible: settings.allow_registration
                && self.date.is_some()
                && !self.registered
                && self.available.unwrap_or(true),
        }
    }
}

// ---------------------------------------------------------------------------
// Message detail (`api/rest/view/v1/messages/{id}`)
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct StorageAttachment {
    pub id: Value,
    #[serde(deserialize_with = "de::null_default")]
    pub name: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct BlobAttachment {
    #[serde(deserialize_with = "de::null_default")]
    pub name: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct MessageWire {
    #[serde(deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(deserialize_with = "de::null_default")]
    pub subject: String,
    #[serde(deserialize_with = "de::null_default")]
    pub content: String,
    pub sender: Option<MessageSender>,
    #[serde(with = "de::opt_flex_datetime")]
    pub sent_date_time: Option<NaiveDateTime>,
    /// OneDrive links (with `downloadUrl`).
    #[serde(deserialize_with = "de::null_default")]
    pub attachments: Vec<Attachment>,
    /// Files in cloud storage, fetched through `attachmentstorageurl`.
    #[serde(deserialize_with = "de::null_default")]
    pub storage_attachments: Vec<StorageAttachment>,
    /// At most one inline file, fetched from `messages/{id}/attachment`.
    pub blob_attachment: Option<BlobAttachment>,
    #[serde(deserialize_with = "de::null_default")]
    pub is_reply_allowed: bool,
}

impl From<MessageWire> for MessageDetail {
    fn from(m: MessageWire) -> Self {
        let id = m.id;
        let mut attachments = m.attachments;
        attachments.extend(m.storage_attachments.into_iter().map(|a| {
            let key = match &a.id {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            Attachment {
                id: key.parse().unwrap_or_default(),
                name: a.name,
                url: None,
                source: AttachmentSource::MessageStorage { key },
            }
        }));
        if let Some(b) = m.blob_attachment {
            attachments.push(Attachment {
                id: 0,
                name: b.name,
                url: None,
                source: AttachmentSource::MessageBlob { message_id: id },
            });
        }
        MessageDetail {
            id,
            subject: m.subject,
            body: m.content,
            sender: m.sender,
            sent: m.sent_date_time,
            attachments,
            reply_allowed: m.is_reply_allowed,
        }
    }
}

/// `messages/{key}/attachmentstorageurl`: a signed URL plus headers to send with it.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct StorageUrl {
    #[serde(deserialize_with = "de::null_default")]
    pub download_url: String,
    #[serde(deserialize_with = "de::null_default")]
    pub additional_headers: Vec<KeyValue>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct KeyValue {
    #[serde(deserialize_with = "de::null_default")]
    pub key: String,
    #[serde(deserialize_with = "de::null_default")]
    pub value: String,
}

// ---------------------------------------------------------------------------
// Lesson topics
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DtRange {
    #[serde(with = "de::flex_datetime")]
    pub start: NaiveDateTime,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TopicPeriod {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    /// The lesson (Unterricht) this period belongs to; same for every week.
    #[serde(default, deserialize_with = "de::null_default")]
    pub ls_id: i64,
    pub dt_range: DtRange,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Topic {
    #[serde(deserialize_with = "de::null_default")]
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct PeriodTopic {
    pub period: TopicPeriod,
    #[serde(default)]
    pub topic: Option<Topic>,
}

/// `classreg/lesson-topics/period/{periodId}?nearbyCount=N`: the period and the next
/// N (≤ 10) periods of the same lesson, each with its topic.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct PeriodTopics {
    #[serde(deserialize_with = "de::null_default")]
    pub period_topics: Vec<PeriodTopic>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RelatedEntry {
    #[serde(default, deserialize_with = "de::null_default")]
    pub id: i64,
    #[serde(with = "de::flex_datetime")]
    pub start_date_time: NaiveDateTime,
    #[serde(with = "de::flex_datetime")]
    pub end_date_time: NaiveDateTime,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct TeachingContent {
    #[serde(deserialize_with = "de::null_default")]
    pub text: String,
    #[serde(deserialize_with = "de::null_default")]
    pub related_entries: Vec<RelatedEntry>,
}

/// `calendar-entry/{id}/recent-teaching-contents?cnt=N`: the N (≤ 10) most recent
/// periods *before* `id` of the same lesson that have a topic, grouped by text.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct RecentTeachingContents {
    #[serde(deserialize_with = "de::null_default")]
    pub teaching_contents: Vec<TeachingContent>,
}

/// Subject/teacher of a lesson series, taken from one of its timetable entries.
#[derive(Debug, Clone, Default)]
pub(crate) struct SeriesInfo {
    pub subject: String,
    pub subject_long: String,
    pub teacher: String,
}

/// Subject (short and long name) and current teachers of a timetable entry.
pub(crate) fn series_info(e: &crate::TimetableEntry) -> SeriesInfo {
    let subj = e.elements("SUBJECT");
    let teachers: Vec<&str> = e
        .elements("TEACHER")
        .iter()
        .map(|t| t.short_name.as_str())
        .collect();
    SeriesInfo {
        subject: subj
            .first()
            .map(|s| s.short_name.clone())
            .unwrap_or_default(),
        subject_long: subj
            .first()
            .map(|s| s.long_name.clone())
            .unwrap_or_default(),
        teacher: teachers.join(", "),
    }
}

/// One [`LessonTopic`] per grid entry in `[start, end]` whose periods have a topic.
/// Double periods are one entry; different texts of their periods are joined by lines.
pub(crate) fn topics_for_entries(
    days: &[TimetableDay],
    topics: &HashMap<i64, String>,
    start: NaiveDate,
    end: NaiveDate,
) -> Vec<LessonTopic> {
    let mut out = vec![];
    for day in days.iter().filter(|d| start <= d.date && d.date <= end) {
        for e in &day.grid_entries {
            let Some(dur) = &e.duration else { continue };
            let mut texts: Vec<&str> = vec![];
            for t in e.ids.iter().filter_map(|id| topics.get(id)) {
                let t = t.trim();
                if !t.is_empty() && !texts.contains(&t) {
                    texts.push(t);
                }
            }
            if texts.is_empty() {
                continue;
            }
            let info = series_info(e);
            out.push(LessonTopic {
                date: day.date,
                start: dur.start.time(),
                end: dur.end.time(),
                subject: info.subject,
                subject_long: info.subject_long,
                teacher: info.teacher,
                topic: texts.join("\n"),
            });
        }
    }
    out
}

/// Topics from `recent-teaching-contents` pages, skipping `known` period ids and
/// anything outside `[start, end]`. Consecutive periods of a day with the same text
/// (double periods) become one topic.
pub(crate) fn topics_from_recent(
    contents: &[TeachingContent],
    info: &SeriesInfo,
    start: NaiveDate,
    end: NaiveDate,
    known: &HashSet<i64>,
) -> Vec<LessonTopic> {
    // (date, text) -> list of (start, end)
    let mut groups: BTreeMap<(NaiveDate, String), Vec<(NaiveDateTime, NaiveDateTime)>> =
        BTreeMap::new();
    for c in contents {
        let text = c.text.trim();
        if text.is_empty() {
            continue;
        }
        for r in &c.related_entries {
            let d = r.start_date_time.date();
            if known.contains(&r.id) || d < start || d > end {
                continue;
            }
            groups
                .entry((d, text.to_string()))
                .or_default()
                .push((r.start_date_time, r.end_date_time));
        }
    }
    let mut out = vec![];
    for ((date, text), mut slots) in groups {
        slots.sort();
        slots.dedup();
        let mut cur: Option<(NaiveDateTime, NaiveDateTime)> = None;
        let mut flush = |c: (NaiveDateTime, NaiveDateTime)| {
            out.push(LessonTopic {
                date,
                start: c.0.time(),
                end: c.1.time(),
                subject: info.subject.clone(),
                subject_long: info.subject_long.clone(),
                teacher: info.teacher.clone(),
                topic: text.clone(),
            })
        };
        for s in slots {
            cur = match cur {
                // Back-to-back (allowing a short break): same block.
                Some(c) if (s.0 - c.1).num_minutes() <= 20 => Some((c.0, c.1.max(s.1))),
                Some(c) => {
                    flush(c);
                    Some(s)
                }
                None => Some(s),
            };
        }
        if let Some(c) = cur {
            flush(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn filter_orders_own_class_first_and_drops_placeholders() {
        let f: TimetableFilter = serde_json::from_value(json!({
            "preSelected": { "id": 2, "displayName": "10b", "shortName": "10b", "longName": "10b" },
            "classes": [
                { "class": { "id": 9, "displayName": "--", "shortName": "--", "longName": "--" } },
                { "class": { "id": 1, "displayName": "10a", "shortName": "10a", "longName": "10a" },
                  "classTeacher1": { "id": 5, "displayName": "Mül", "shortName": "Mül", "longName": "Müller" },
                  "classTeacher2": null, "department": null },
                { "class": { "id": 2, "displayName": "10b", "shortName": "10b", "longName": "10b" } },
            ],
            "teachers": [
                { "teacher": { "id": 61, "displayName": "----", "shortName": "----", "longName": "----" } },
                { "teacher": { "id": 7, "displayName": "AA", "shortName": "AA", "longName": "A. Arndt" }, "imageUrl": null },
            ],
            "rooms": [{ "room": { "id": 3, "displayName": "101", "shortName": "101", "longName": "Klassenraum" },
                        "capacity": 30, "building": { "id": 1, "displayName": "Altbau" } }],
            "students": null,
        }))
        .unwrap();
        let e = f.elements(0);
        let names: Vec<&str> = e.iter().map(|e| e.short_name.as_str()).collect();
        assert_eq!(names, ["10b", "10a", "AA", "101"]);
        assert_eq!(e[1].extra, "Müller");
        assert_eq!(e[3].extra, "Altbau · 30 Plätze");
        assert_eq!(e[3].kind, ElementType::Room);
    }

    #[test]
    fn message_attachments_get_their_source() {
        let m: MessageWire = serde_json::from_value(json!({
            "id": 77, "subject": "S", "content": "<p>x</p>",
            "attachments": [{ "id": "od-1", "name": "a.docx", "downloadUrl": "https://example.org/a" }],
            "storageAttachments": [{ "id": "6f1c-uuid", "name": "b.pdf" }],
            "blobAttachment": { "name": "c.pdf" },
        }))
        .unwrap();
        let d = MessageDetail::from(m);
        assert_eq!(d.attachments.len(), 3);
        assert_eq!(
            d.attachments[0].url.as_deref(),
            Some("https://example.org/a")
        );
        assert_eq!(d.attachments[0].source, AttachmentSource::Url);
        assert_eq!(
            d.attachments[1].source,
            AttachmentSource::MessageStorage {
                key: "6f1c-uuid".into()
            }
        );
        assert_eq!(
            d.attachments[2].source,
            AttachmentSource::MessageBlob { message_id: 77 }
        );
    }

    #[test]
    fn recent_contents_merge_double_periods() {
        let r: RecentTeachingContents = serde_json::from_value(json!({ "teachingContents": [
            { "text": "Bewerbung schreiben", "relatedEntries": [
                { "id": 2, "startDateTime": "2026-11-18T10:55:00", "endDateTime": "2026-11-18T11:40:00" },
                { "id": 1, "startDateTime": "2026-11-18T10:05:00", "endDateTime": "2026-11-18T10:50:00" },
            ]},
            { "text": "Lebenslauf", "relatedEntries": [
                { "id": 3, "startDateTime": "2026-11-20T11:55:00", "endDateTime": "2026-11-20T12:40:00" },
            ]},
            { "text": "", "relatedEntries": [] },
        ]}))
        .unwrap();
        let info = SeriesInfo {
            subject: "D".into(),
            ..Default::default()
        };
        let d = |s| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let t = topics_from_recent(
            &r.teaching_contents,
            &info,
            d("2026-11-01"),
            d("2026-11-30"),
            &HashSet::from([3]),
        );
        assert_eq!(t.len(), 1, "id 3 is already known");
        assert_eq!(t[0].start, NaiveTime::from_hms_opt(10, 5, 0).unwrap());
        assert_eq!(t[0].end, NaiveTime::from_hms_opt(11, 40, 0).unwrap());
    }

    #[test]
    fn office_hour_without_time_is_by_appointment() {
        let w: OfficeHourWire = serde_json::from_value(json!({
            "teacher": "Mül", "teacherFullName": "Müller", "date": null,
            "startTime": null, "endTime": null, "rooms": ["204"], "email": "", "phone": "",
        }))
        .unwrap();
        let s = OfficeHourSettings {
            allow_registration: true,
            no_appointment_msg: "Nach Vereinbarung!".into(),
        };
        let h = w.into_model(&s);
        assert_eq!(h.teacher, "Müller");
        assert_eq!(h.teacher_short, "Mül");
        assert_eq!(h.text, "Nach Vereinbarung!");
        assert_eq!(h.room, "204");
        assert!(!h.registration_possible);
    }
}
