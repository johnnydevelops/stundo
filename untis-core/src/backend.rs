//! The data operations the app needs, implemented by the live client ([`Untis`]) and by
//! the offline [`Demo`] backend. [`Client`] wraps either one so the UI holds one type.

use chrono::{NaiveDate, NaiveDateTime};

use crate::{
    AbsenceData, AppData, CalendarDetail, ClassRegEvent, ClassRole, ElementType, Exam, GradeEntry,
    HomeworkData, Inbox, NewsData, Result, Session, TimegridDay, Timetable, Untis, demo::Demo,
};

/// Every view's data source. Date ranges are inclusive.
#[allow(async_fn_in_trait)]
pub trait Backend {
    fn session(&self) -> Option<&Session>;
    async fn app_data(&mut self) -> Result<AppData>;
    async fn timegrid(&mut self) -> Result<Vec<TimegridDay>>;
    /// Timetable of any element; pass the session's own person for "my timetable".
    async fn timetable(
        &mut self,
        kind: ElementType,
        id: i64,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Timetable>;
    /// Lesson details: Lehrstoff, homework, notes, exam.
    async fn lesson_detail(
        &mut self,
        kind: ElementType,
        id: i64,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<CalendarDetail>;
    async fn homework(&mut self, start: NaiveDate, end: NaiveDate) -> Result<HomeworkData>;
    async fn exams(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<Exam>>;
    async fn absences(&mut self, start: NaiveDate, end: NaiveDate) -> Result<AbsenceData>;
    /// Klassenbucheinträge.
    async fn classreg_events(
        &mut self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<ClassRegEvent>>;
    /// Klassendienste.
    async fn class_services(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<ClassRole>>;
    async fn grades(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<GradeEntry>>;
    async fn news(&mut self, date: NaiveDate) -> Result<NewsData>;
    async fn inbox(&mut self) -> Result<Inbox>;
}

/// Live or demo, chosen at login.
pub enum Client {
    Live(Box<Untis>),
    Demo(Demo),
}

impl Client {
    pub fn is_demo(&self) -> bool {
        matches!(self, Self::Demo(_))
    }
}

macro_rules! dispatch {
    ($self:ident, $c:ident => $e:expr) => {
        match $self {
            Client::Live($c) => $e,
            Client::Demo($c) => $e,
        }
    };
}

impl Backend for Client {
    fn session(&self) -> Option<&Session> {
        dispatch!(self, c => c.session())
    }
    async fn app_data(&mut self) -> Result<AppData> {
        dispatch!(self, c => c.app_data().await)
    }
    async fn timegrid(&mut self) -> Result<Vec<TimegridDay>> {
        dispatch!(self, c => c.timegrid().await)
    }
    async fn timetable(
        &mut self,
        kind: ElementType,
        id: i64,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Timetable> {
        dispatch!(self, c => c.timetable(kind, id, start, end).await)
    }
    async fn lesson_detail(
        &mut self,
        kind: ElementType,
        id: i64,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<CalendarDetail> {
        dispatch!(self, c => c.lesson_detail(kind, id, start, end).await)
    }
    async fn homework(&mut self, start: NaiveDate, end: NaiveDate) -> Result<HomeworkData> {
        dispatch!(self, c => c.homework(start, end).await)
    }
    async fn exams(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<Exam>> {
        dispatch!(self, c => c.exams(start, end).await)
    }
    async fn absences(&mut self, start: NaiveDate, end: NaiveDate) -> Result<AbsenceData> {
        dispatch!(self, c => c.absences(start, end).await)
    }
    async fn classreg_events(
        &mut self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<ClassRegEvent>> {
        dispatch!(self, c => c.classreg_events(start, end).await)
    }
    async fn class_services(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<ClassRole>> {
        dispatch!(self, c => c.class_services(start, end).await)
    }
    async fn grades(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<GradeEntry>> {
        dispatch!(self, c => c.grades(start, end).await)
    }
    async fn news(&mut self, date: NaiveDate) -> Result<NewsData> {
        dispatch!(self, c => c.news(date).await)
    }
    async fn inbox(&mut self) -> Result<Inbox> {
        dispatch!(self, c => c.inbox().await)
    }
}
