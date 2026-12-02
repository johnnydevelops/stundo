//! The data operations the app needs, implemented by the live client ([`Untis`]) and by
//! the offline [`Demo`] backend. [`Client`] wraps either one so the UI holds one type.

use chrono::{NaiveDate, NaiveDateTime};

use crate::{
    AbsenceData, AppData, Attachment, CalendarDetail, ClassRegEvent, ClassRole, ElementType, Error,
    Exam, GradeEntry, HomeworkData, Inbox, LessonTopic, MessageDetail, NewsData, OfficeHour,
    Result, Session, StudentRef, TimegridDay, Timetable, TimetableElement, Untis, demo::Demo,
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

    // --- Batch 2. Defaults return `Error::Unsupported` until implemented. ---

    /// Classes, teachers, rooms (and for parents: children) whose timetable the user
    /// may open, own class first. Order: students (parents only), classes, teachers,
    /// rooms. Kinds the account may not open are simply missing (a student usually gets
    /// only the own class and all teachers; rooms need extra rights).
    async fn timetable_elements(&mut self) -> Result<Vec<TimetableElement>> {
        Err(Error::Unsupported)
    }
    /// Office hours (Sprechstunden) of the week containing `date`. An empty list is
    /// normal (many schools publish none). Entries without a time (start = end = 00:00)
    /// are "by appointment", explained in `text`.
    async fn office_hours(&mut self, _date: NaiveDate) -> Result<Vec<OfficeHour>> {
        Err(Error::Unsupported)
    }
    /// One full inbox message including attachments. `Unsupported` if the role may not
    /// read messages.
    async fn message(&mut self, _id: i64) -> Result<MessageDetail> {
        Err(Error::Unsupported)
    }
    /// Lehrstoff of the user's own lessons in a range, for the per-subject history,
    /// sorted by time. Live this costs many requests (≈ 60 and 4 s for four months), so
    /// call it in the background and cache the result.
    async fn lesson_topics(
        &mut self,
        _start: NaiveDate,
        _end: NaiveDate,
    ) -> Result<Vec<LessonTopic>> {
        Err(Error::Unsupported)
    }
    /// Downloads an attachment (homework or message).
    async fn download(&mut self, _attachment: &Attachment) -> Result<Vec<u8>> {
        Err(Error::Unsupported)
    }
    /// Rooms that are free for the whole given interval (school-local times). Works even
    /// where room timetables are not visible; `Unsupported` if the server refuses.
    async fn free_rooms(
        &mut self,
        _start: NaiveDateTime,
        _end: NaiveDateTime,
    ) -> Result<Vec<TimetableElement>> {
        Err(Error::Unsupported)
    }
    /// Parent accounts: the children that can be shown (empty for other roles). Live,
    /// this is filled by [`app_data`](Self::app_data); call that first.
    fn students(&self) -> Vec<StudentRef> {
        Vec::new()
    }
    /// Parent accounts: switches whose data the student-specific calls return
    /// (timetable/lesson detail of the session's own person, homework, exams, absences,
    /// Klassenbuch, class services, grades, lesson topics). The first child is active
    /// initially; ids that are not children are ignored.
    fn set_active_student(&mut self, _id: i64) {}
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
    async fn timetable_elements(&mut self) -> Result<Vec<TimetableElement>> {
        dispatch!(self, c => c.timetable_elements().await)
    }
    async fn office_hours(&mut self, date: NaiveDate) -> Result<Vec<OfficeHour>> {
        dispatch!(self, c => c.office_hours(date).await)
    }
    async fn message(&mut self, id: i64) -> Result<MessageDetail> {
        dispatch!(self, c => c.message(id).await)
    }
    async fn lesson_topics(
        &mut self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<LessonTopic>> {
        dispatch!(self, c => c.lesson_topics(start, end).await)
    }
    async fn download(&mut self, attachment: &Attachment) -> Result<Vec<u8>> {
        dispatch!(self, c => c.download(attachment).await)
    }
    async fn free_rooms(
        &mut self,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<Vec<TimetableElement>> {
        dispatch!(self, c => c.free_rooms(start, end).await)
    }
    fn students(&self) -> Vec<StudentRef> {
        dispatch!(self, c => c.students())
    }
    fn set_active_student(&mut self, id: i64) {
        dispatch!(self, c => c.set_active_student(id))
    }
}
