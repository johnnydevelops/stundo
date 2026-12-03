//! The data operations the app needs, implemented by the live client ([`Untis`]) and by
//! the offline [`Demo`] backend. [`Client`] wraps either one so the UI holds one type.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};

use crate::{
    AbsenceData, AppData, Attachment, CalendarDetail, ClassRegEvent, ClassRole, ElementType, Error,
    Exam, GradeEntry, HomeworkData, Inbox, LessonTopic, MessageDetail, NewsData, OfficeHour,
    Result, Session, StudentRef, TimegridDay, Timetable, TimetableElement, Untis,
    compose::{MessagePermissions, NewMessage, Recipient, RecipientList},
    demo::Demo,
    teacher::{
        AbsenceEdit, ClassAbsences, EventDraft, ParentsDay, LessonHomework, LessonRegister, RegisterEvent, StudentAbsence,
        TeacherData,
    },
    teacher_web::{ExamTypeRef, ExamWizard, GradeBook, GradeDraft, LessonUpdate, RoomOption, TeacherExam},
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

    // --- Writing messages (any role the school allows) ---

    /// Whom the user may write to.
    async fn message_permissions(&mut self) -> Result<MessagePermissions> {
        Err(Error::Unsupported)
    }
    /// Groups (e.g. classes) and people of a recipient kind.
    async fn message_recipients(&mut self, _option: &str) -> Result<RecipientList> {
        Err(Error::Unsupported)
    }
    /// People of a recipient kind matching a search text.
    async fn search_recipients(&mut self, _option: &str, _text: &str) -> Result<Vec<Recipient>> {
        Err(Error::Unsupported)
    }
    async fn send_message(&mut self, _message: &NewMessage) -> Result<()> {
        Err(Error::Unsupported)
    }
    async fn reply_message(&mut self, _id: i64, _subject: &str, _content: &str) -> Result<()> {
        Err(Error::Unsupported)
    }

    // --- Teachers (class register). Defaults: `Unsupported` (students, parents). ---

    /// Teacher master data: absence and Klassenbuch-entry reasons, own classes, settings.
    async fn teacher_data(&mut self) -> Result<TeacherData> {
        Err(Error::Unsupported)
    }
    /// The class register of a lesson: students, absences, Lehrstoff, homework, entries,
    /// rights. `tt_ids` are all period ids of the lesson (`TimetableEntry::ids`).
    async fn lesson_register(&mut self, _tt_ids: &[i64]) -> Result<LessonRegister> {
        Err(Error::Unsupported)
    }
    /// Marks a student absent for (part of) a lesson; returns the absences created.
    async fn mark_absent(
        &mut self,
        _period_id: i64,
        _student_id: i64,
        _start: NaiveTime,
        _end: NaiveTime,
    ) -> Result<Vec<StudentAbsence>> {
        Err(Error::Unsupported)
    }
    /// Marks a student late (the server picks the interval and reason).
    async fn mark_late(
        &mut self,
        _period_id: i64,
        _student_id: i64,
    ) -> Result<Vec<StudentAbsence>> {
        Err(Error::Unsupported)
    }
    /// Removes an absence (e.g. one marked by mistake).
    async fn delete_absence(&mut self, _absence_id: i64) -> Result<()> {
        Err(Error::Unsupported)
    }
    /// Changes an absence's reason, text and times (minutes late, until end of day).
    async fn edit_absence(&mut self, _absence: &AbsenceEdit) -> Result<()> {
        Err(Error::Unsupported)
    }
    /// Earlier Lehrstoff of the lesson, as suggestions.
    async fn previous_topics(&mut self, _period_id: i64) -> Result<Vec<String>> {
        Err(Error::Unsupported)
    }
    /// Confirms that attendance was taken for the lesson (all its period ids).
    async fn set_absences_checked(&mut self, _tt_ids: &[i64]) -> Result<()> {
        Err(Error::Unsupported)
    }
    /// Sets the lesson's Lehrstoff (teaching content).
    async fn save_topic(&mut self, _tt_id: i64, _text: &str) -> Result<()> {
        Err(Error::Unsupported)
    }
    /// Creates (`id` 0) or updates homework given in a lesson; returns its id.
    async fn save_homework(&mut self, _tt_id: i64, _homework: &LessonHomework) -> Result<i64> {
        Err(Error::Unsupported)
    }
    /// Deletes homework given in a lesson.
    async fn delete_homework(&mut self, _homework: &LessonHomework) -> Result<()> {
        Err(Error::Unsupported)
    }
    /// Creates (`id` 0) or updates a Klassenbuch entry about a student.
    async fn save_event(
        &mut self,
        _tt_id: i64,
        _event: &EventDraft,
    ) -> Result<Option<RegisterEvent>> {
        Err(Error::Unsupported)
    }
    /// Deletes a Klassenbuch entry.
    async fn delete_event(&mut self, _event: &EventDraft) -> Result<()> {
        Err(Error::Unsupported)
    }

    // --- Teachers: grade book, exams, excuses ---

    /// The grade book of a lesson (Unterricht): columns, students, marks, mark schemas.
    async fn grade_book(&mut self, _lesson_id: i64) -> Result<GradeBook> {
        Err(Error::Unsupported)
    }
    /// Creates (`grade_id` -1) or changes a grade.
    async fn save_grade(&mut self, _grade: &GradeDraft) -> Result<()> {
        Err(Error::Unsupported)
    }
    /// Deletes a grade.
    async fn delete_grade(&mut self, _grade_id: i64) -> Result<()> {
        Err(Error::Unsupported)
    }
    /// The teacher's exams in a range.
    async fn teacher_exams(&mut self, _start: NaiveDate, _end: NaiveDate) -> Result<Vec<TeacherExam>> {
        Err(Error::Unsupported)
    }
    /// The prefilled "new exam" form for a lesson.
    async fn exam_wizard(&mut self, _period_id: i64, _start: NaiveDateTime, _end: NaiveDateTime) -> Result<ExamWizard> {
        Err(Error::Unsupported)
    }
    /// Creates the exam of a form with a name, type and text.
    async fn create_exam(&mut self, _wizard: &ExamWizard, _name: &str, _type_id: i64, _text: &str) -> Result<()> {
        Err(Error::Unsupported)
    }
    /// Deletes an exam.
    async fn delete_exam(&mut self, _exam_id: i64) -> Result<()> {
        Err(Error::Unsupported)
    }
    /// Changes an exam's name, type (when given) and text.
    async fn update_exam(&mut self, _exam_id: i64, _name: &str, _exam_type: Option<&ExamTypeRef>, _text: &str) -> Result<()> {
        Err(Error::Unsupported)
    }
    /// Changes a lesson's notes, video link or room (calendar entry id).
    async fn update_lesson(&mut self, _entry_id: i64, _update: &LessonUpdate) -> Result<()> {
        Err(Error::Unsupported)
    }
    /// Rooms for a lesson's time, free ones first.
    async fn lesson_rooms(&mut self, _start: NaiveDateTime, _end: NaiveDateTime) -> Result<Vec<RoomOption>> {
        Err(Error::Unsupported)
    }
    /// Absences of a class the teacher leads, for excusing them.
    async fn class_absences(&mut self, _class_id: i64, _start: NaiveDate, _end: NaiveDate) -> Result<ClassAbsences> {
        Err(Error::Unsupported)
    }
    /// The teacher's parents' day appointments.
    async fn parents_day(&mut self) -> Result<ParentsDay> {
        Err(Error::Unsupported)
    }
    /// Sets an absence's excuse status (entschuldigt, nicht entschuldigt, …).
    async fn excuse_absence(&mut self, _absence_id: i64, _status_id: i64, _text: &str) -> Result<()> {
        Err(Error::Unsupported)
    }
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
    async fn teacher_data(&mut self) -> Result<TeacherData> {
        dispatch!(self, c => c.teacher_data().await)
    }
    async fn message_permissions(&mut self) -> Result<MessagePermissions> {
        dispatch!(self, c => c.message_permissions().await)
    }
    async fn message_recipients(&mut self, option: &str) -> Result<RecipientList> {
        dispatch!(self, c => c.message_recipients(option).await)
    }
    async fn search_recipients(&mut self, option: &str, text: &str) -> Result<Vec<Recipient>> {
        dispatch!(self, c => c.search_recipients(option, text).await)
    }
    async fn send_message(&mut self, message: &NewMessage) -> Result<()> {
        dispatch!(self, c => c.send_message(message).await)
    }
    async fn reply_message(&mut self, id: i64, subject: &str, content: &str) -> Result<()> {
        dispatch!(self, c => c.reply_message(id, subject, content).await)
    }
    async fn lesson_register(&mut self, tt_ids: &[i64]) -> Result<LessonRegister> {
        dispatch!(self, c => c.lesson_register(tt_ids).await)
    }
    async fn mark_absent(
        &mut self,
        period_id: i64,
        student_id: i64,
        start: NaiveTime,
        end: NaiveTime,
    ) -> Result<Vec<StudentAbsence>> {
        dispatch!(self, c => c.mark_absent(period_id, student_id, start, end).await)
    }
    async fn mark_late(&mut self, period_id: i64, student_id: i64) -> Result<Vec<StudentAbsence>> {
        dispatch!(self, c => c.mark_late(period_id, student_id).await)
    }
    async fn delete_absence(&mut self, absence_id: i64) -> Result<()> {
        dispatch!(self, c => c.delete_absence(absence_id).await)
    }
    async fn edit_absence(&mut self, absence: &AbsenceEdit) -> Result<()> {
        dispatch!(self, c => c.edit_absence(absence).await)
    }
    async fn previous_topics(&mut self, period_id: i64) -> Result<Vec<String>> {
        dispatch!(self, c => c.previous_topics(period_id).await)
    }
    async fn set_absences_checked(&mut self, tt_ids: &[i64]) -> Result<()> {
        dispatch!(self, c => c.set_absences_checked(tt_ids).await)
    }
    async fn save_topic(&mut self, tt_id: i64, text: &str) -> Result<()> {
        dispatch!(self, c => c.save_topic(tt_id, text).await)
    }
    async fn save_homework(&mut self, tt_id: i64, homework: &LessonHomework) -> Result<i64> {
        dispatch!(self, c => c.save_homework(tt_id, homework).await)
    }
    async fn delete_homework(&mut self, homework: &LessonHomework) -> Result<()> {
        dispatch!(self, c => c.delete_homework(homework).await)
    }
    async fn save_event(
        &mut self,
        tt_id: i64,
        event: &EventDraft,
    ) -> Result<Option<RegisterEvent>> {
        dispatch!(self, c => c.save_event(tt_id, event).await)
    }
    async fn delete_event(&mut self, event: &EventDraft) -> Result<()> {
        dispatch!(self, c => c.delete_event(event).await)
    }
    async fn grade_book(&mut self, lesson_id: i64) -> Result<GradeBook> {
        dispatch!(self, c => c.grade_book(lesson_id).await)
    }
    async fn save_grade(&mut self, grade: &GradeDraft) -> Result<()> {
        dispatch!(self, c => c.save_grade(grade).await)
    }
    async fn delete_grade(&mut self, grade_id: i64) -> Result<()> {
        dispatch!(self, c => c.delete_grade(grade_id).await)
    }
    async fn teacher_exams(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<TeacherExam>> {
        dispatch!(self, c => c.teacher_exams(start, end).await)
    }
    async fn exam_wizard(&mut self, period_id: i64, start: NaiveDateTime, end: NaiveDateTime) -> Result<ExamWizard> {
        dispatch!(self, c => c.exam_wizard(period_id, start, end).await)
    }
    async fn create_exam(&mut self, wizard: &ExamWizard, name: &str, type_id: i64, text: &str) -> Result<()> {
        dispatch!(self, c => c.create_exam(wizard, name, type_id, text).await)
    }
    async fn delete_exam(&mut self, exam_id: i64) -> Result<()> {
        dispatch!(self, c => c.delete_exam(exam_id).await)
    }
    async fn update_exam(&mut self, exam_id: i64, name: &str, exam_type: Option<&ExamTypeRef>, text: &str) -> Result<()> {
        dispatch!(self, c => c.update_exam(exam_id, name, exam_type, text).await)
    }
    async fn update_lesson(&mut self, entry_id: i64, update: &LessonUpdate) -> Result<()> {
        dispatch!(self, c => c.update_lesson(entry_id, update).await)
    }
    async fn lesson_rooms(&mut self, start: NaiveDateTime, end: NaiveDateTime) -> Result<Vec<RoomOption>> {
        dispatch!(self, c => c.lesson_rooms(start, end).await)
    }
    async fn class_absences(&mut self, class_id: i64, start: NaiveDate, end: NaiveDate) -> Result<ClassAbsences> {
        dispatch!(self, c => c.class_absences(class_id, start, end).await)
    }
    async fn parents_day(&mut self) -> Result<ParentsDay> {
        dispatch!(self, c => c.parents_day().await)
    }
    async fn excuse_absence(&mut self, absence_id: i64, status_id: i64, text: &str) -> Result<()> {
        dispatch!(self, c => c.excuse_absence(absence_id, status_id, text).await)
    }
}
