//! Live implementation of [`Backend`] against a WebUntis server.
//!
//! Endpoint notes (verified against a student account):
//! | View                     | Endpoint                                        | Auth   |
//! |--------------------------|-------------------------------------------------|--------|
//! | permissions, holidays    | `api/rest/view/v1/app/data`                     | bearer |
//! | timetable                | `api/rest/view/v1/timetable/entries`            | bearer |
//! | lesson details/Lehrstoff | `api/rest/view/v2/calendar-entry/detail`        | bearer |
//! | homework                 | `api/homeworks/lessons`                         | cookie |
//! | exams                    | `api/exams`                                     | cookie |
//! | absences                 | `api/classreg/absences/students`                | cookie |
//! | Klassenbucheinträge      | `api/classreg/classregevents`                   | cookie |
//! | Klassendienste           | `api/classreg/classservices`                    | cookie |
//! | grades                   | `api/classreg/grade/gradeList`                  | cookie |
//! | messages of the day      | `api/public/news/newsWidgetData`                | cookie |
//! | inbox                    | `api/rest/view/v1/messages` (403 for some roles)| bearer |
//! | time grid                | JSON-RPC `getTimegridUnits`                     | cookie |

use chrono::{NaiveDate, NaiveDateTime};
use serde::Deserialize;
use serde_json::json;

use crate::{
    AbsenceData, AppData, Backend, CalendarDetail, ClassRegEvent, ClassRegEventData, ClassRole,
    ClassServiceData, ElementType, Error, Exam, GradeEntry, HomeworkData, Inbox, NewsData, Result,
    Session, TimegridDay, Timetable, Untis, de::to_untis_date,
};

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

impl Untis {
    fn person(&self) -> Result<&Session> {
        self.session().ok_or(Error::NotLoggedIn)
    }
}

impl Backend for Untis {
    fn session(&self) -> Option<&Session> {
        Untis::session(self)
    }

    async fn app_data(&mut self) -> Result<AppData> {
        self.get_bearer("/WebUntis/api/rest/view/v1/app/data", &())
            .await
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
        let s = self.person()?;
        let own = id == s.person_id && kind as i64 == s.person_type;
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

    async fn lesson_detail(
        &mut self,
        kind: ElementType,
        id: i64,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<CalendarDetail> {
        let fmt = |d: NaiveDateTime| d.format("%Y-%m-%dT%H:%M:%S").to_string();
        self.get_bearer(
            "/WebUntis/api/rest/view/v2/calendar-entry/detail",
            &[
                ("elementId", id.to_string()),
                ("elementType", (kind as i64).to_string()),
                ("startDateTime", fmt(start)),
                ("endDateTime", fmt(end)),
                ("homeworkOption", "DUE".into()),
            ],
        )
        .await
    }

    async fn homework(&mut self, start: NaiveDate, end: NaiveDate) -> Result<HomeworkData> {
        let r: Data<HomeworkData> = self
            .get(
                "/WebUntis/api/homeworks/lessons",
                &[("startDate", ud(start)), ("endDate", ud(end))],
            )
            .await?;
        Ok(r.data)
    }

    async fn exams(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<Exam>> {
        let klasse = self.person()?.klasse_id;
        let r: Data<ExamList> = self
            .get(
                "/WebUntis/api/exams",
                &[
                    ("startDate", ud(start)),
                    ("endDate", ud(end)),
                    ("klasseId", klasse.to_string()),
                    ("withGrades", "true".into()),
                ],
            )
            .await?;
        Ok(r.data.exams)
    }

    async fn absences(&mut self, start: NaiveDate, end: NaiveDate) -> Result<AbsenceData> {
        let student = self.person()?.person_id;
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
        let student = self.person()?.person_id;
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
        let student = self.person()?.person_id;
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
        let student = self.person()?.person_id;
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
}
