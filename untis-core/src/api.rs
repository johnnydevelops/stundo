//! Live implementation of [`Backend`] against a WebUntis server.
//!
//! Endpoint notes (verified against a student account unless marked otherwise):
//! | View                     | Endpoint                                               | Auth   |
//! |--------------------------|--------------------------------------------------------|--------|
//! | permissions, holidays    | `api/rest/view/v1/app/data`                            | bearer |
//! | timetable                | `api/rest/view/v1/timetable/entries`                   | bearer |
//! | lesson details/Lehrstoff | `api/rest/view/v2/calendar-entry/detail`               | bearer |
//! | homework                 | `api/homeworks/lessons`                                | cookie |
//! | exams                    | `api/exams`                                            | cookie |
//! | absences                 | `api/classreg/absences/students`                       | cookie |
//! | Klassenbucheinträge      | `api/classreg/classregevents`                          | cookie |
//! | Klassendienste           | `api/classreg/classservices`                           | cookie |
//! | grades                   | `api/classreg/grade/gradeList`                         | cookie |
//! | messages of the day      | `api/public/news/newsWidgetData`                       | cookie |
//! | inbox                    | `api/rest/view/v1/messages` (403 for some roles)       | bearer |
//! | time grid                | JSON-RPC `getTimegridUnits`                            | cookie |
//! | element pickers          | `api/rest/view/v1/timetable/{menu,filter}`             | bearer |
//! | office hours             | `api/public/officehours/{settings,hours}`              | cookie |
//! | message detail           | `api/rest/view/v1/messages/{id}` (unverified: 403)     | bearer |
//! | message files            | `…/messages/{id}/attachment`, `…/messages/{key}/attachmentstorageurl` (unverified) | bearer |
//! | lesson topics (bulk)     | `api/rest/view/v1/classreg/lesson-topics/period/{id}`, `api/rest/view/v1/calendar-entry/{id}/recent-teaching-contents` | bearer |
//! | free rooms               | `api/rest/view/v2/timetable/availableRooms`            | bearer |
//!
//! Parent accounts (person type 12) are derived from the web client and unverified:
//! student-specific calls send the active child's id where a student account sends its
//! own (`studentId`, `personId`, `resources`, `elementId`); homework, which the server
//! returns for all children at once, is filtered by `records[].elementIds`.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::NaiveTime;

use crate::teacher_web::{ExamWizard, GradeBook, GradeDraft, TeacherExam};
use crate::teacher::{AbsenceEdit, ClassAbsences, 
    EventDraft, LessonHomework, LessonRegister, RegisterEvent, StudentAbsence, TeacherData,
};

use chrono::{Datelike, Days, Local, NaiveDate, NaiveDateTime};
use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::json;

use crate::{
    AbsenceData, AppData, Attachment, AttachmentSource, Backend, CalendarDetail, ClassRegEvent,
    ClassRegEventData, ClassRole, ClassServiceData, ElementType, Error, Exam, GradeEntry,
    HomeworkData, Inbox, LessonTopic, MessageDetail, NewsData, OfficeHour, Result, Session,
    StudentRef, TimegridDay, Timetable, TimetableElement, Untis,
    de::to_untis_date,
    wire::{
        self, AvailableRoom, MessageWire, OfficeHourSettings, OfficeHourWire, PeriodTopics,
        RecentTeachingContents, SeriesInfo, StorageUrl, TimetableFilter, TimetableMenu,
    },
};

/// Person type of parents / legal guardians.
pub(crate) const PARENT: i64 = 12;

/// Requests in flight at once for the bulk lesson-topic walk.
const TOPIC_CONCURRENCY: usize = 4;
/// The server rejects `nearbyCount`/`cnt` above 10.
const TOPIC_PAGE: usize = 10;

/// Most cookie endpoints wrap their payload in `{"data": …}`.
#[derive(Deserialize)]
struct Data<T> {
    data: T,
}

#[derive(Deserialize)]
struct ExamList {
    exams: Vec<Exam>,
}

fn ud(d: NaiveDate) -> String {
    to_untis_date(d).to_string()
}

fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// Local wall-clock time without zone; the server reads it in the school's time zone.
fn iso_dt(d: NaiveDateTime) -> String {
    d.format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn is_forbidden(e: &Error) -> bool {
    matches!(e, Error::Status { status, .. } if *status == StatusCode::FORBIDDEN)
}

/// For the batch 2 features: "no permission" means "not available for this account".
fn forbidden_as_unsupported<T>(r: Result<T>) -> Result<T> {
    r.map_err(|e| {
        if is_forbidden(&e) {
            Error::Unsupported
        } else {
            e
        }
    })
}

type Query = Vec<(String, String)>;

fn q(pairs: &[(&str, String)]) -> Query {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

impl Untis {
    fn person(&self) -> Result<&Session> {
        self.session().ok_or(Error::NotLoggedIn)
    }

    fn is_parent(&self) -> bool {
        self.session().is_some_and(|s| s.person_type == PARENT)
    }

    /// Whose student data to fetch: the active child for parents, otherwise the user.
    /// Loads the children (via `app/data`) on first use.
    async fn student(&mut self) -> Result<i64> {
        let s = self.person()?;
        if s.person_type != PARENT {
            return Ok(s.person_id);
        }
        if self.children.is_empty() {
            Backend::app_data(self).await?;
        }
        self.active_student.ok_or(Error::Unsupported)
    }

    /// Maps a timetable/detail element to what to request, and whether it is the
    /// user's own timetable. Parents asking for themselves (or a child) get the child.
    async fn resolve_element(
        &mut self,
        kind: ElementType,
        id: i64,
    ) -> Result<(ElementType, i64, bool)> {
        let s = self.person()?.clone();
        if s.person_type == PARENT {
            if id == s.person_id {
                return Ok((ElementType::Student, self.student().await?, true));
            }
            if self.children.iter().any(|c| c.id == id) {
                return Ok((ElementType::Student, id, true));
            }
        }
        let own = id == s.person_id && kind as i64 == s.person_type;
        Ok((kind, id, own))
    }

    /// `timetable/filter` of one resource type for the current week.
    async fn timetable_filter(&mut self, resource_type: &str) -> Result<TimetableFilter> {
        let today = Local::now().date_naive();
        let monday = today - Days::new(today.weekday().num_days_from_monday() as u64);
        self.get_bearer(
            "/WebUntis/api/rest/view/v1/timetable/filter",
            &[
                ("resourceType", resource_type.to_string()),
                ("timetableType", "STANDARD".into()),
                ("start", iso(monday)),
                ("end", iso(monday + Days::new(6))),
            ],
        )
        .await
    }

    /// Bulk Lehrstoff, see [`Backend::lesson_topics`].
    async fn lesson_topics_live(
        &mut self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<LessonTopic>> {
        let student = self.student().await?;
        let tt = self
            .timetable(ElementType::Student, student, start, end)
            .await?;

        // Period ids of the visible timetable, in time order, with their entry's info.
        let mut info_of: HashMap<i64, SeriesInfo> = HashMap::new();
        let mut pending: BTreeMap<(NaiveDateTime, i64), String> = BTreeMap::new();
        let mut start_of: HashMap<i64, NaiveDateTime> = HashMap::new();
        for day in &tt.days {
            for e in &day.grid_entries {
                let Some(d) = &e.duration else { continue };
                let info = wire::series_info(e);
                for (i, id) in e.ids.iter().enumerate() {
                    // Order periods of a double lesson after each other.
                    let at = d.start + chrono::Duration::minutes(i as i64);
                    pending.insert((at, *id), info.subject.clone());
                    start_of.insert(*id, at);
                    info_of.insert(*id, info.clone());
                }
            }
        }

        // Phase A: walk forward through the visible periods, up to 11 per request, one
        // seed per subject per round. Collects every period's topic and its lesson id.
        let mut topics: HashMap<i64, String> = HashMap::new();
        let mut first_of_lesson: HashMap<i64, (NaiveDateTime, i64)> = HashMap::new();
        let mut info_of_lesson: HashMap<i64, SeriesInfo> = HashMap::new();
        let mut first_error = None;
        let mut any_ok = false;
        while !pending.is_empty() {
            let mut seen = HashSet::new();
            let seeds: Vec<i64> = pending
                .iter()
                .filter(|(_, subj)| seen.insert(subj.as_str()))
                .map(|((_, id), _)| *id)
                .collect();
            let reqs: Vec<(String, Query)> = seeds
                .iter()
                .map(|id| {
                    (
                        format!("/WebUntis/api/rest/view/v1/classreg/lesson-topics/period/{id}"),
                        q(&[("nearbyCount", TOPIC_PAGE.to_string())]),
                    )
                })
                .collect();
            let results: Vec<Result<PeriodTopics>> =
                self.get_bearer_many(&reqs, TOPIC_CONCURRENCY).await;
            for (seed, r) in seeds.iter().zip(results) {
                if let Some(at) = start_of.get(seed) {
                    pending.remove(&(*at, *seed));
                }
                let r = match r {
                    Ok(r) => r,
                    Err(e) if is_forbidden(&e) => return Err(Error::Unsupported),
                    Err(e) => {
                        log::warn!("lesson topics of period {seed}: {e}");
                        first_error.get_or_insert(e);
                        continue;
                    }
                };
                any_ok = true;
                for pt in r.period_topics {
                    let p = pt.period;
                    if let Some(at) = start_of.get(&p.id) {
                        pending.remove(&(*at, p.id));
                    }
                    if let Some(info) = info_of.get(&p.id) {
                        info_of_lesson
                            .entry(p.ls_id)
                            .or_insert_with(|| info.clone());
                    }
                    if start_of.contains_key(&p.id) {
                        let first = first_of_lesson
                            .entry(p.ls_id)
                            .or_insert((p.dt_range.start, p.id));
                        if p.dt_range.start < first.0 {
                            *first = (p.dt_range.start, p.id);
                        }
                    }
                    topics.insert(p.id, pt.topic.map(|t| t.text).unwrap_or_default());
                }
            }
        }
        if let (false, Some(e)) = (any_ok, first_error) {
            return Err(e);
        }

        // Phase B: the timetable often hides older weeks, but topics can be walked
        // backwards from any period. For each lesson whose first visible period is after
        // `start`, page back through `recent-teaching-contents` until `start`.
        let known: HashSet<i64> = topics.keys().copied().collect();
        let mut out = wire::topics_for_entries(&tt.days, &topics, start, end);
        let mut active: Vec<(i64, i64)> = first_of_lesson
            .iter()
            .filter(|(_, (at, _))| at.date() > start)
            .map(|(ls, (_, id))| (*ls, *id))
            .collect();
        active.sort();
        // Collected per lesson and converted at the end, so a double period split
        // across two pages still becomes one topic.
        let mut pages: HashMap<i64, Vec<wire::TeachingContent>> = HashMap::new();
        let mut rounds = 0;
        while !active.is_empty() && rounds < 100 {
            rounds += 1;
            let reqs: Vec<(String, Query)> = active
                .iter()
                .map(|(_, anchor)| {
                    (
                        format!(
                            "/WebUntis/api/rest/view/v1/calendar-entry/{anchor}/recent-teaching-contents"
                        ),
                        q(&[("cnt", TOPIC_PAGE.to_string())]),
                    )
                })
                .collect();
            let results: Vec<Result<RecentTeachingContents>> =
                self.get_bearer_many(&reqs, TOPIC_CONCURRENCY).await;
            let mut next = vec![];
            for ((ls, anchor), r) in active.iter().zip(results) {
                let r = match r {
                    Ok(r) => r,
                    Err(e) => {
                        log::warn!("recent teaching contents before {anchor}: {e}");
                        continue;
                    }
                };
                let oldest = r
                    .teaching_contents
                    .iter()
                    .flat_map(|c| &c.related_entries)
                    .min_by_key(|e| e.start_date_time);
                let periods: usize = r
                    .teaching_contents
                    .iter()
                    .map(|c| c.related_entries.len())
                    .sum();
                if let Some(o) = oldest
                    && o.id != *anchor
                    && o.start_date_time.date() >= start
                    && periods >= TOPIC_PAGE
                {
                    next.push((*ls, o.id));
                }
                pages.entry(*ls).or_default().extend(r.teaching_contents);
            }
            active = next;
        }
        for (ls, contents) in &pages {
            let info = info_of_lesson.get(ls).cloned().unwrap_or_default();
            out.extend(wire::topics_from_recent(
                contents, &info, start, end, &known,
            ));
        }

        out.sort_by(|a, b| (a.date, a.start, &a.subject).cmp(&(b.date, b.start, &b.subject)));
        Ok(out)
    }
}

impl Backend for Untis {
    fn session(&self) -> Option<&Session> {
        Untis::session(self)
    }

    /// Also remembers the children of parent accounts (`user.students`) and makes the
    /// first one active if none is.
    async fn app_data(&mut self) -> Result<AppData> {
        let data: AppData = self
            .get_bearer("/WebUntis/api/rest/view/v1/app/data", &())
            .await?;
        if self.is_parent() {
            self.children = data
                .user
                .iter()
                .flat_map(|u| &u.students)
                .map(|p| StudentRef {
                    id: p.id,
                    name: p.display_name.clone(),
                })
                .collect();
            if !self
                .active_student
                .is_some_and(|a| self.children.iter().any(|c| c.id == a))
            {
                self.active_student = self.children.first().map(|c| c.id);
            }
        }
        Ok(data)
    }

    async fn timegrid(&mut self) -> Result<Vec<TimegridDay>> {
        self.rpc("getTimegridUnits", json!({})).await
    }

    async fn timetable(
        &mut self,
        kind: ElementType,
        id: i64,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Timetable> {
        let (kind, id, own) = self.resolve_element(kind, id).await?;
        let tt_type = if own { "MY_TIMETABLE" } else { "STANDARD" };
        self.get_bearer(
            "/WebUntis/api/rest/view/v1/timetable/entries",
            &[
                ("start", iso(start)),
                ("end", iso(end)),
                ("format", "1".into()),
                ("resourceType", kind.rest_name().into()),
                ("resources", id.to_string()),
                ("periodTypes", String::new()),
                ("timetableType", tt_type.into()),
            ],
        )
        .await
    }

    /// `homeworkOption=DUE` returns homework due *and* given on that day; it is split
    /// into `homeworks` and `homeworks_given` (see [`CalendarDetail::split_given_homework`]).
    /// (`RELEVANT`, the only other option, returns the whole school year's homework of
    /// the lesson.)
    async fn lesson_detail(
        &mut self,
        kind: ElementType,
        id: i64,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<CalendarDetail> {
        let (kind, id, _) = self.resolve_element(kind, id).await?;
        let mut detail: CalendarDetail = self
            .get_bearer(
                "/WebUntis/api/rest/view/v2/calendar-entry/detail",
                &[
                    ("elementId", id.to_string()),
                    ("elementType", (kind as i64).to_string()),
                    ("startDateTime", iso_dt(start)),
                    ("endDateTime", iso_dt(end)),
                    ("homeworkOption", "DUE".into()),
                ],
            )
            .await?;
        detail.split_given_homework();
        Ok(detail)
    }

    /// For parents the server answers for all children; keeps the active child's.
    async fn homework(&mut self, start: NaiveDate, end: NaiveDate) -> Result<HomeworkData> {
        let r: Data<HomeworkData> = self
            .get(
                "/WebUntis/api/homeworks/lessons",
                &[("startDate", ud(start)), ("endDate", ud(end))],
            )
            .await?;
        let mut data = r.data;
        if self.is_parent() {
            let child = self.student().await?;
            data.records.retain(|r| r.element_ids.contains(&child));
            let ids: HashSet<i64> = data.records.iter().map(|r| r.homework_id).collect();
            data.homeworks.retain(|h| ids.contains(&h.id));
        }
        Ok(data)
    }

    /// Students: by class (as before). Parents: by `studentId` with `klasseId=-1`, as
    /// the web client's exam widget does (verified to give the same result for students).
    async fn exams(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<Exam>> {
        let (student, klasse) = if self.is_parent() {
            (self.student().await?, -1)
        } else {
            (-1, self.person()?.klasse_id)
        };
        let mut query = vec![
            ("startDate", ud(start)),
            ("endDate", ud(end)),
            ("klasseId", klasse.to_string()),
            ("withGrades", "true".into()),
        ];
        if student > 0 {
            query.push(("studentId", student.to_string()));
        }
        let r: Data<ExamList> = self.get("/WebUntis/api/exams", &query).await?;
        Ok(r.data.exams)
    }

    async fn absences(&mut self, start: NaiveDate, end: NaiveDate) -> Result<AbsenceData> {
        let student = self.student().await?;
        let r: Data<AbsenceData> = self
            .get(
                "/WebUntis/api/classreg/absences/students",
                &[
                    ("startDate", ud(start)),
                    ("endDate", ud(end)),
                    ("studentId", student.to_string()),
                    ("excuseStatusId", "-1".into()),
                ],
            )
            .await?;
        Ok(r.data)
    }

    async fn classreg_events(
        &mut self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<ClassRegEvent>> {
        let student = self.student().await?;
        let r: Data<ClassRegEventData> = self
            .get(
                "/WebUntis/api/classreg/classregevents",
                &[
                    ("startDate", ud(start)),
                    ("endDate", ud(end)),
                    ("studentId", student.to_string()),
                ],
            )
            .await?;
        Ok(r.data.rows)
    }

    async fn class_services(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<ClassRole>> {
        let student = self.student().await?;
        let r: Data<ClassServiceData> = self
            .get(
                "/WebUntis/api/classreg/classservices",
                &[
                    ("startDate", ud(start)),
                    ("endDate", ud(end)),
                    ("studentId", student.to_string()),
                ],
            )
            .await?;
        Ok(r.data.class_roles)
    }

    async fn grades(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<GradeEntry>> {
        let student = self.student().await?;
        let r: Data<Vec<GradeEntry>> = self
            .get(
                "/WebUntis/api/classreg/grade/gradeList",
                &[
                    ("personId", student.to_string()),
                    ("startDate", ud(start)),
                    ("endDate", ud(end)),
                ],
            )
            .await?;
        Ok(r.data)
    }

    async fn news(&mut self, date: NaiveDate) -> Result<NewsData> {
        let r: Data<NewsData> = self
            .get(
                "/WebUntis/api/public/news/newsWidgetData",
                &[("date", ud(date))],
            )
            .await?;
        Ok(r.data)
    }

    async fn inbox(&mut self) -> Result<Inbox> {
        self.get_bearer("/WebUntis/api/rest/view/v1/messages", &())
            .await
    }

    /// `timetable/menu` says which resource types the user may open; `timetable/filter`
    /// lists the elements of each (CLASS, TEACHER, and ROOM if allowed). A type the
    /// server refuses (403) is skipped. Parents also get their children (STUDENT).
    async fn timetable_elements(&mut self) -> Result<Vec<TimetableElement>> {
        let own_class = self.person()?.klasse_id;
        let menu: TimetableMenu = self
            .get_bearer("/WebUntis/api/rest/view/v1/timetable/menu", &())
            .await?;
        let allowed = |t: &str| menu.available_timetables.iter().any(|a| a == t);
        let mut out = vec![];
        if self.is_parent() {
            self.student().await.ok();
            let today = Local::now().date_naive();
            let filter = if allowed("STUDENT") {
                self.timetable_filter("STUDENT").await.ok()
            } else {
                None
            };
            for c in self.children.clone() {
                let class = filter
                    .as_ref()
                    .and_then(|f| f.students.iter().find(|s| s.student.id == c.id))
                    .and_then(|s| s.class_on(today))
                    .map(|k| k.display_name.clone())
                    .unwrap_or_default();
                out.push(TimetableElement {
                    kind: ElementType::Student,
                    id: c.id,
                    short_name: c.name.clone(),
                    long_name: c.name,
                    extra: class,
                });
            }
        }
        for t in ["CLASS", "TEACHER", "ROOM"] {
            if !allowed(t) {
                continue;
            }
            match self.timetable_filter(t).await {
                Ok(f) => out.extend(f.elements(own_class)),
                Err(e) if is_forbidden(&e) => log::info!("timetable filter {t}: forbidden"),
                Err(e) => return Err(e),
            }
        }
        let mut seen = HashSet::new();
        out.retain(|e| seen.insert((e.kind, e.id)));
        Ok(out)
    }

    /// The office-hours list of the week containing `date`, all classes (`klasseId=-1`,
    /// as the web client). An empty list is normal: many schools publish none.
    async fn office_hours(&mut self, date: NaiveDate) -> Result<Vec<OfficeHour>> {
        let settings: Data<OfficeHourSettings> = forbidden_as_unsupported(
            self.get("/WebUntis/api/public/officehours/settings", &())
                .await,
        )?;
        let hours: Data<Vec<OfficeHourWire>> = forbidden_as_unsupported(
            self.get(
                "/WebUntis/api/public/officehours/hours",
                &[("date", ud(date)), ("klasseId", "-1".into())],
            )
            .await,
        )?;
        let mut out: Vec<OfficeHour> = hours
            .data
            .into_iter()
            .map(|h| h.into_model(&settings.data))
            .collect();
        out.sort_by(|a, b| (a.date, a.start, &a.teacher).cmp(&(b.date, b.start, &b.teacher)));
        Ok(out)
    }

    /// `messages/{id}?contentAsHtml=true` (incoming messages). 403 → `Unsupported`.
    async fn message(&mut self, id: i64) -> Result<MessageDetail> {
        let m: MessageWire = forbidden_as_unsupported(
            self.get_bearer(
                &format!("/WebUntis/api/rest/view/v1/messages/{id}"),
                &[("contentAsHtml", "true")],
            )
            .await,
        )?;
        Ok(m.into())
    }

    /// Lehrstoff of the user's (or active child's) lessons. There is no range endpoint,
    /// so this walks lesson series:
    /// 1. the timetable of the range (one request);
    /// 2. `classreg/lesson-topics/period/{id}?nearbyCount=10` from the earliest
    ///    unvisited period of each subject: that period and the next 10 of the same
    ///    lesson (≈ 1 request per 11 periods);
    /// 3. timetables often hide past weeks (here: ~3 weeks back), so for every lesson
    ///    whose first visible period is after `start`, `calendar-entry/{id}/
    ///    recent-teaching-contents?cnt=10` pages backwards (10 periods with a topic per
    ///    request) until `start`.
    ///
    /// Requests run [`TOPIC_CONCURRENCY`] at a time. Lessons that appear in no visible
    /// week of the range are not found.
    async fn lesson_topics(
        &mut self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<LessonTopic>> {
        forbidden_as_unsupported(self.lesson_topics_live(start, end).await)
    }

    async fn download(&mut self, attachment: &Attachment) -> Result<Vec<u8>> {
        match &attachment.source {
            AttachmentSource::Url => {
                let link = attachment.url.as_deref().ok_or(Error::Unsupported)?;
                let url = self.resolve_link(link)?;
                self.download_bytes(url, &[]).await
            }
            AttachmentSource::MessageBlob { message_id } => {
                let url = self.url_for(&format!(
                    "/WebUntis/api/rest/view/v1/messages/{message_id}/attachment"
                ))?;
                self.download_bytes(url, &[]).await
            }
            AttachmentSource::MessageStorage { key } => {
                let mut path = self.url_for("/WebUntis/api/rest/view/v1/messages/")?;
                path.path_segments_mut()
                    .map_err(|_| Error::Unexpected("bad base url".into()))?
                    .pop_if_empty()
                    .push(key)
                    .push("attachmentstorageurl");
                let signed: StorageUrl = self.get_bearer(path.path(), &()).await?;
                let url = reqwest::Url::parse(&signed.download_url)?;
                // As the web client: the signed headers minus `host`, plus X-Amz-Date.
                let mut headers: Vec<(String, String)> = signed
                    .additional_headers
                    .into_iter()
                    .filter(|h| !h.key.eq_ignore_ascii_case("host"))
                    .map(|h| (h.key, h.value))
                    .collect();
                if let Some((_, v)) = url.query_pairs().find(|(k, _)| k == "X-Amz-Date") {
                    headers.push(("X-Amz-Date".into(), v.into_owned()));
                }
                self.download_bytes(url, &headers).await
            }
        }
    }

    /// Rooms without any booking in `[start, end]` (`v2/timetable/availableRooms`, the
    /// new UI's room picker). Times are school-local; the server ignores a zone suffix.
    async fn free_rooms(
        &mut self,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<Vec<TimetableElement>> {
        let rooms: Vec<AvailableRoom> = forbidden_as_unsupported(
            self.get_bearer(
                "/WebUntis/api/rest/view/v2/timetable/availableRooms",
                &[
                    ("startDateTime", iso_dt(start)),
                    ("endDateTime", iso_dt(end)),
                ],
            )
            .await,
        )?;
        let mut out: Vec<TimetableElement> = rooms.into_iter().map(Into::into).collect();
        out.sort_by(|a, b| a.short_name.cmp(&b.short_name));
        Ok(out)
    }

    /// Filled by [`app_data`](Backend::app_data) (and lazily by student calls).
    fn students(&self) -> Vec<StudentRef> {
        self.children.clone()
    }

    /// Ignored unless `id` is one of [`students`](Backend::students).
    fn set_active_student(&mut self, id: i64) {
        if self.children.iter().any(|c| c.id == id) {
            self.active_student = Some(id);
        } else {
            log::warn!("set_active_student: {id} is not a child of this account");
        }
    }

    // --- Teachers: see teacher.rs ---
    async fn grade_book(&mut self, lesson_id: i64) -> Result<GradeBook> {
        self.grade_book_live(lesson_id).await
    }
    async fn save_grade(&mut self, grade: &GradeDraft) -> Result<()> {
        self.save_grade_live(grade).await
    }
    async fn delete_grade(&mut self, grade_id: i64) -> Result<()> {
        self.delete_grade_live(grade_id).await
    }
    async fn teacher_exams(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<TeacherExam>> {
        self.teacher_exams_live(start, end).await
    }
    async fn exam_wizard(&mut self, period_id: i64, start: NaiveDateTime, end: NaiveDateTime) -> Result<ExamWizard> {
        self.exam_wizard_live(period_id, start, end).await
    }
    async fn create_exam(&mut self, wizard: &ExamWizard, name: &str, type_id: i64, text: &str) -> Result<()> {
        self.create_exam_live(wizard, name, type_id, text).await
    }
    async fn delete_exam(&mut self, exam_id: i64) -> Result<()> {
        self.delete_exam_live(exam_id).await
    }
    async fn update_exam(&mut self, exam_id: i64, name: &str, exam_type: Option<&crate::teacher_web::ExamTypeRef>, text: &str) -> Result<()> {
        self.update_exam_live(exam_id, name, exam_type, text).await
    }
    async fn parents_day(&mut self) -> Result<crate::teacher::ParentsDay> {
        self.parents_day_live().await
    }
    async fn message_permissions(&mut self) -> Result<crate::compose::MessagePermissions> {
        forbidden_as_unsupported(self.message_permissions_live().await)
    }
    async fn message_recipients(&mut self, option: &str) -> Result<crate::compose::RecipientList> {
        self.message_recipients_live(option).await
    }
    async fn search_recipients(&mut self, option: &str, text: &str) -> Result<Vec<crate::compose::Recipient>> {
        self.search_recipients_live(option, text).await
    }
    async fn send_message(&mut self, message: &crate::compose::NewMessage) -> Result<()> {
        self.send_message_live(message).await
    }
    async fn reply_message(&mut self, id: i64, subject: &str, content: &str) -> Result<()> {
        self.reply_message_live(id, subject, content).await
    }
    async fn update_lesson(&mut self, entry_id: i64, update: &crate::teacher_web::LessonUpdate) -> Result<()> {
        self.update_lesson_live(entry_id, update).await
    }
    async fn lesson_rooms(&mut self, start: NaiveDateTime, end: NaiveDateTime) -> Result<Vec<crate::teacher_web::RoomOption>> {
        self.lesson_rooms_live(start, end).await
    }
    async fn class_absences(&mut self, class_id: i64, start: NaiveDate, end: NaiveDate) -> Result<ClassAbsences> {
        self.class_absences_live(class_id, start, end).await
    }
    async fn excuse_absence(&mut self, absence_id: i64, status_id: i64, text: &str) -> Result<()> {
        self.excuse_absence_live(absence_id, status_id, text).await
    }
    async fn teacher_data(&mut self) -> Result<TeacherData> {
        self.teacher_data_live().await
    }
    async fn lesson_register(&mut self, tt_ids: &[i64]) -> Result<LessonRegister> {
        self.lesson_register_live(tt_ids).await
    }
    async fn mark_absent(
        &mut self,
        period_id: i64,
        student_id: i64,
        start: NaiveTime,
        end: NaiveTime,
    ) -> Result<Vec<StudentAbsence>> {
        self.mark_absent_live(period_id, student_id, start, end)
            .await
    }
    async fn mark_late(&mut self, period_id: i64, student_id: i64) -> Result<Vec<StudentAbsence>> {
        self.mark_late_live(period_id, student_id).await
    }
    async fn delete_absence(&mut self, absence_id: i64) -> Result<()> {
        self.delete_absence_live(absence_id).await
    }
    async fn edit_absence(&mut self, absence: &AbsenceEdit) -> Result<()> {
        self.edit_absence_live(absence).await
    }
    async fn previous_topics(&mut self, period_id: i64) -> Result<Vec<String>> {
        self.previous_topics_live(period_id).await
    }
    async fn set_absences_checked(&mut self, tt_ids: &[i64]) -> Result<()> {
        self.absences_checked_live(tt_ids).await
    }
    async fn save_topic(&mut self, tt_id: i64, text: &str) -> Result<()> {
        self.save_topic_live(tt_id, text).await
    }
    async fn save_homework(&mut self, tt_id: i64, homework: &LessonHomework) -> Result<i64> {
        self.save_homework_live(tt_id, homework).await
    }
    async fn delete_homework(&mut self, homework: &LessonHomework) -> Result<()> {
        // No delete method: resending with period 0 deletes it.
        self.save_homework_live(0, homework).await.map(|_| ())
    }
    async fn save_event(
        &mut self,
        tt_id: i64,
        event: &EventDraft,
    ) -> Result<Option<RegisterEvent>> {
        self.save_event_live(tt_id, event).await
    }
    async fn delete_event(&mut self, event: &EventDraft) -> Result<()> {
        // No delete method: resending with period 0 deletes it.
        self.save_event_live(0, event).await.map(|_| ())
    }
}
