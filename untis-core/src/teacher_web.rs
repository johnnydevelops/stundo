//! Teacher features of the WebUntis web frontend: the grade book of a lesson (legacy
//! cookie REST with a CSRF token) and exams (bearer REST). See
//! docs/WEBUNTIS-WEB-API.md §1–2. Writes are unverified against a live teacher account.
//!
//! Both are keyed by the lesson (Unterricht) id, `lessonId`, which the lesson detail
//! carries ([`crate::CalendarEntry::lesson`]).

use chrono::{NaiveDate, NaiveDateTime};
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Error, Result, Untis};

// ---------------------------------------------------------------------------
// Grade book
// ---------------------------------------------------------------------------

/// The grades of one lesson for the current school year (or semester).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GradeBook {
    pub lesson_id: i64,
    /// School year or semester the matrix shows.
    pub period_id: i64,
    pub columns: Vec<GradeColumn>,
    pub students: Vec<GradeStudent>,
    pub cells: Vec<GradeCell>,
    pub mark_schemas: Vec<MarkSchema>,
    pub exam_types: Vec<ExamTypeRef>,
    pub default_mark_schema_id: i64,
    pub can_create: bool,
    pub can_write: bool,
    pub can_delete: bool,
}

impl GradeBook {
    pub fn cell(&self, student: i64, column: &str) -> Option<&GradeCell> {
        self.cells.iter().find(|c| c.student_id == student && c.column == column)
    }
    pub fn schema(&self, id: i64) -> Option<&MarkSchema> {
        self.mark_schemas
            .iter()
            .find(|s| s.id == id)
            .or_else(|| self.mark_schemas.iter().find(|s| s.id == self.default_mark_schema_id))
            .or(self.mark_schemas.first())
    }
}

/// A column: one exam, or one kind of grade (oral, test, …) on a date.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GradeColumn {
    pub key: String,
    pub name: String,
    /// -1 = not an exam.
    pub exam_id: i64,
    pub exam_type_id: i64,
    pub mark_schema_id: i64,
    /// `yyyymmdd`, 0 if unknown.
    pub date: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GradeStudent {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GradeCell {
    pub student_id: i64,
    pub column: String,
    pub grade_id: i64,
    pub mark_id: i64,
    pub mark: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkSchema {
    pub id: i64,
    pub name: String,
    pub marks: Vec<MarkRef>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkRef {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExamTypeRef {
    pub id: i64,
    pub name: String,
    /// -1 = any mark schema.
    pub mark_schema_id: i64,
}

/// A grade to save. `grade_id` -1 creates one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GradeDraft {
    pub grade_id: i64,
    pub lesson_id: i64,
    pub period_id: i64,
    pub student_id: i64,
    pub exam_id: i64,
    pub exam_type_id: i64,
    pub mark_schema_id: i64,
    pub mark_id: i64,
    pub text: String,
    pub date: NaiveDate,
}

// ---------------------------------------------------------------------------
// Exams
// ---------------------------------------------------------------------------

/// An exam as the teacher's exam list shows it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TeacherExam {
    pub id: i64,
    pub name: String,
    pub text: String,
    pub start: Option<NaiveDateTime>,
    pub end: Option<NaiveDateTime>,
    pub type_name: String,
    pub subject: String,
    pub classes: Vec<String>,
    pub can_edit: bool,
    pub can_delete: bool,
    /// Imported from Untis desktop: read-only.
    pub from_untis: bool,
}

/// The "new exam" form for a lesson: the server's prefilled exam and the types.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ExamWizard {
    /// The prefilled `ExamDto` (kept as JSON: the server expects it back, with changes).
    pub exam: Value,
    pub exam_types: Vec<ExamTypeRef>,
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}
fn i(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(-1)
}
fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}
fn dt(v: &Value, k: &str) -> Option<NaiveDateTime> {
    let x = v.get(k)?.as_str()?;
    NaiveDateTime::parse_from_str(x.trim_end_matches('Z'), "%Y-%m-%dT%H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(x.trim_end_matches('Z'), "%Y-%m-%dT%H:%M"))
        .ok()
}
fn name_of(v: &Value) -> String {
    ["displayName", "longName", "longname", "name", "shortName"]
        .iter()
        .map(|k| s(v, k))
        .find(|x| !x.is_empty())
        .unwrap_or_default()
}

pub(crate) fn exam_from(v: &Value) -> TeacherExam {
    let list = |k: &str| -> Vec<String> {
        v.get(k)
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|x| s(x, "shortName")).filter(|x| !x.is_empty()).collect())
            .unwrap_or_default()
    };
    TeacherExam {
        id: i(v, "examId").max(i(v, "id")),
        name: s(v, "examName"),
        text: s(v, "examText"),
        start: dt(v, "examStart"),
        end: dt(v, "examEnd"),
        type_name: v.get("examType").map(name_of).unwrap_or_default(),
        subject: v.get("subject").map(name_of).unwrap_or_default(),
        classes: list("classes"),
        can_edit: b(v, "userCanEditExam") || b(v, "canEdit"),
        can_delete: b(v, "userCanDeleteExam") || b(v, "canDelete"),
        from_untis: b(v, "isUntisExam"),
    }
}

/// `{data: …}` / `{errors: [{title}]}` of the legacy REST API.
fn unwrap_legacy(path: &str, v: Value) -> Result<Value> {
    if let Some(errs) = v.get("errors").and_then(Value::as_array).filter(|e| !e.is_empty()) {
        let msg = errs.iter().map(|e| s(e, "title")).collect::<Vec<_>>().join("; ");
        return Err(Error::Unexpected(format!("{path}: {msg}")));
    }
    Ok(v.get("data").cloned().unwrap_or(v))
}

impl Untis {
    /// The CSRF token and tenant id the web frontend sends with every write (from the
    /// page config, `/WebUntis/api/app/config`).
    async fn web_write_headers(&mut self) -> Result<(String, String, String)> {
        let cfg: Value = self.get("/WebUntis/api/app/config", &()).await?;
        let find = |k: &str| -> String {
            cfg.pointer(&format!("/data/{k}"))
                .or_else(|| cfg.get(k))
                .and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_i64().map(|n| n.to_string())))
                .unwrap_or_default()
        };
        let header = Some(find("csrfHeader")).filter(|h| !h.is_empty()).unwrap_or_else(|| "X-CSRF-TOKEN".into());
        Ok((header, find("csrfToken"), find("tenantId")))
    }

    /// A write to the legacy cookie REST API (`/WebUntis/api/classreg/...`).
    async fn legacy_write(&mut self, method: Method, path: &str, body: Value) -> Result<Value> {
        let (header, token, tenant) = self.web_write_headers().await?;
        let mut req = self
            .http()
            .request(method, self.url_for(path)?)
            .header("Accept", "application/json")
            .header(header.as_str(), token)
            .json(&body);
        if !tenant.is_empty() {
            req = req.header("Tenant-Id", tenant);
        }
        let v: Value = Self::decode(path, req.send().await?).await?;
        unwrap_legacy(path, v)
    }

    /// A write to the bearer REST API (`/WebUntis/api/rest/view/...`).
    async fn bearer_write(&mut self, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
        for attempt in 0..2 {
            let token = self.token(attempt > 0).await?;
            let mut req = self.http().request(method.clone(), self.url_for(path)?).bearer_auth(token);
            if let Some(b) = &body {
                req = req.json(b);
            }
            let res = req.send().await?;
            if res.status() == StatusCode::UNAUTHORIZED && attempt == 0 {
                continue;
            }
            if res.status() == StatusCode::NO_CONTENT {
                return Ok(Value::Null);
            }
            return Self::decode(path, res).await;
        }
        unreachable!()
    }

    pub(crate) async fn grade_book_live(&mut self, lesson_id: i64) -> Result<GradeBook> {
        let meta: Value = self
            .get("/WebUntis/api/classreg/gradesmatrix/meta", &[("lessonId", lesson_id)])
            .await
            .and_then(|v| unwrap_legacy("gradesmatrix/meta", v))?;
        let year = meta.pointer("/schoolyear/id").and_then(Value::as_i64).unwrap_or(0);
        let data: Value = self
            .get(
                "/WebUntis/api/classreg/gradesmatrix/data",
                &[("lsId", lesson_id), ("schoolyearOrSemesterId", year)],
            )
            .await
            .and_then(|v| unwrap_legacy("gradesmatrix/data", v))?;
        let editor: Value = self
            .get("/WebUntis/api/classreg/grade/addColumnEditor/meta", &[("lessonId", lesson_id)])
            .await
            .and_then(|v| unwrap_legacy("addColumnEditor/meta", v))
            .unwrap_or_default();
        let mut book = GradeBook {
            lesson_id,
            period_id: year,
            can_create: b(&meta, "canCreateGrade"),
            can_write: b(&meta, "canWriteGrade"),
            can_delete: b(&meta, "canDeleteGrade"),
            default_mark_schema_id: i(&editor, "defaultMarkSchemaId"),
            ..Default::default()
        };
        for c in data.get("gradeColumns").and_then(Value::as_array).into_iter().flatten() {
            let exam = c.get("exam").filter(|e| !e.is_null());
            let ty = c.get("examType").cloned().unwrap_or_default();
            book.columns.push(GradeColumn {
                key: s(c, "gradeKey"),
                name: exam.map(name_of).filter(|n| !n.is_empty()).unwrap_or_else(|| name_of(&ty)),
                exam_id: exam.map(|e| i(e, "id")).unwrap_or(-1),
                exam_type_id: i(&ty, "id"),
                mark_schema_id: c.pointer("/markSchema/id").and_then(Value::as_i64).unwrap_or(-1),
                date: c.get("gradeDate").and_then(Value::as_i64).or_else(|| exam.and_then(|e| e.get("date")?.as_i64())).unwrap_or(0),
            });
        }
        // Only ids and names: the matrix also carries flags (grade protection, …)
        // that the app doesn't need and doesn't keep.
        for r in data.get("rows").and_then(Value::as_array).into_iter().flatten() {
            let st = r.get("student").cloned().unwrap_or_default();
            let sid = i(&st, "id");
            book.students.push(GradeStudent { id: sid, name: name_of(&st) });
            if let Some(grades) = r.get("grades").and_then(Value::as_object) {
                for (key, g) in grades {
                    if g.is_null() {
                        continue;
                    }
                    book.cells.push(GradeCell {
                        student_id: sid,
                        column: key.clone(),
                        grade_id: i(g, "id"),
                        mark_id: g.pointer("/mark/id").and_then(Value::as_i64).unwrap_or(-1),
                        mark: g.get("mark").map(name_of).unwrap_or_default(),
                    });
                }
            }
        }
        book.mark_schemas = editor
            .get("markSchemata")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|m| MarkSchema {
                id: i(m, "id"),
                name: name_of(m),
                marks: m
                    .get("marks")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|x| MarkRef { id: i(x, "id"), name: name_of(x) })
                    .collect(),
            })
            .collect();
        book.exam_types = editor
            .get("examTypes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|t| ExamTypeRef { id: i(t, "id"), name: name_of(t), mark_schema_id: i(t, "markSchemaId") })
            .collect();
        Ok(book)
    }

    pub(crate) async fn save_grade_live(&mut self, g: &GradeDraft) -> Result<()> {
        let date: i64 = g.date.format("%Y%m%d").to_string().parse().unwrap_or(0);
        self.legacy_write(
            Method::POST,
            "/WebUntis/api/classreg/grade/grade",
            json!({
                "periodId": g.period_id, "gradeId": g.grade_id, "studentId": g.student_id,
                "lessonId": g.lesson_id, "examId": g.exam_id, "examTypeId": g.exam_type_id,
                "markSchemaId": g.mark_schema_id, "markId": g.mark_id,
                "text": g.text.trim(), "date": date,
            }),
        )
        .await
        .map(|_| ())
    }

    pub(crate) async fn delete_grade_live(&mut self, grade_id: i64) -> Result<()> {
        self.legacy_write(Method::DELETE, "/WebUntis/api/classreg/grade/grade", json!({ "gradeId": grade_id }))
            .await
            .map(|_| ())
    }

    pub(crate) async fn teacher_exams_live(&mut self, start: NaiveDate, end: NaiveDate) -> Result<Vec<TeacherExam>> {
        let mut q = vec![("start", start.to_string()), ("end", end.to_string())];
        if let Some(s) = self.session() {
            q.push(("teacher", s.person_id.to_string()));
        }
        let v: Value = self.get_bearer("/WebUntis/api/rest/view/v1/exams", &q).await?;
        Ok(v.get("exams")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(exam_from)
            .filter(|e| !e.name.is_empty() || e.start.is_some())
            .collect())
    }

    pub(crate) async fn exam_wizard_live(
        &mut self,
        period_id: i64,
        start: NaiveDateTime,
        end: NaiveDateTime,
    ) -> Result<ExamWizard> {
        let f = "%Y-%m-%dT%H:%M:%S";
        let v: Value = self
            .get_bearer(
                "/WebUntis/api/rest/view/v1/exams/wizard-for-period",
                &[
                    ("period", period_id.to_string()),
                    ("start", start.format(f).to_string()),
                    ("end", end.format(f).to_string()),
                    ("blockCheck", "true".into()),
                ],
            )
            .await?;
        Ok(ExamWizard {
            exam: v.get("exam").cloned().unwrap_or_default(),
            exam_types: v
                .get("examTypes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|t| ExamTypeRef { id: i(t, "id"), name: name_of(t), mark_schema_id: i(t, "gradingScaleId") })
                .collect(),
        })
    }

    /// Creates the exam of a wizard with a name, type and text (the rest as prefilled).
    pub(crate) async fn create_exam_live(&mut self, wizard: &ExamWizard, name: &str, type_id: i64, text: &str) -> Result<()> {
        let mut dto = wizard.exam.clone();
        if let Some(o) = dto.as_object_mut() {
            o.insert("examId".into(), json!(-1));
            o.insert("examName".into(), json!(name.trim()));
            o.insert("examText".into(), json!(text.trim()));
            if let Some(t) = wizard.exam_types.iter().find(|t| t.id == type_id) {
                o.insert("examType".into(), json!({ "id": t.id, "displayName": t.name, "shortName": t.name, "longName": t.name }));
            }
        }
        self.bearer_write(Method::POST, "/WebUntis/api/rest/view/v1/exams", Some(dto)).await.map(|_| ())
    }

    /// Changes an exam's name, type and text: the server's `ExamDto` with those changed,
    /// sent back whole (`PUT /exams`).
    pub(crate) async fn update_exam_live(&mut self, id: i64, name: &str, exam_type: Option<&ExamTypeRef>, text: &str) -> Result<()> {
        let mut dto: Value = self.get_bearer(&format!("/WebUntis/api/rest/view/v1/exams/{id}"), &[("", ""); 0]).await?;
        // Some servers wrap it.
        if let Some(inner) = dto.get("exam").filter(|x| x.is_object()).cloned() {
            dto = inner;
        }
        if let Some(o) = dto.as_object_mut() {
            o.insert("examName".into(), json!(name.trim()));
            o.insert("examText".into(), json!(text.trim()));
            if let Some(t) = exam_type {
                o.insert("examType".into(), json!({ "id": t.id, "displayName": t.name, "shortName": t.name, "longName": t.name }));
            }
        }
        self.bearer_write(Method::PUT, "/WebUntis/api/rest/view/v1/exams", Some(dto)).await.map(|_| ())
    }

    pub(crate) async fn delete_exam_live(&mut self, id: i64) -> Result<()> {
        self.bearer_write(Method::DELETE, &format!("/WebUntis/api/rest/view/v1/exams/{id}"), None)
            .await
            .map(|_| ())
    }
}

// ---------------------------------------------------------------------------
// Lesson notes, video call and room (calendar entry)
// ---------------------------------------------------------------------------

/// Changes to a lesson; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LessonUpdate {
    /// Notes for students (and parents).
    pub notes_all: Option<String>,
    /// Notes only teachers see.
    pub notes_staff: Option<String>,
    /// Online meeting link; empty turns it off.
    pub video_url: Option<String>,
    pub room_ids: Option<Vec<i64>>,
}

/// A room for a lesson's time.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RoomOption {
    pub id: i64,
    pub name: String,
    /// Free to book at that time (`BOOKABLE`).
    pub available: bool,
}

impl LessonUpdate {
    /// `CalendarPeriodUpdate`: every field wrapped as `{"value": …}`.
    pub fn body(&self) -> Value {
        let mut o = serde_json::Map::new();
        if let Some(v) = &self.notes_all {
            o.insert("notesAll".into(), json!({ "value": v.trim() }));
        }
        if let Some(v) = &self.notes_staff {
            o.insert("notesStaff".into(), json!({ "value": v.trim() }));
        }
        if let Some(v) = &self.video_url {
            let url = v.trim();
            o.insert("videoCall".into(), json!({ "value": { "isActive": !url.is_empty(), "videoCallUrl": url } }));
        }
        if let Some(r) = &self.room_ids {
            o.insert("rooms".into(), json!({ "value": r }));
        }
        Value::Object(o)
    }
}

impl Untis {
    pub(crate) async fn update_lesson_live(&mut self, entry_id: i64, u: &LessonUpdate) -> Result<()> {
        self.bearer_write(Method::PATCH, &format!("/WebUntis/api/rest/view/v1/calendar-entry/{entry_id}"), Some(u.body()))
            .await
            .map(|_| ())
    }

    /// Rooms for a time span; free ones first.
    pub(crate) async fn lesson_rooms_live(&mut self, start: NaiveDateTime, end: NaiveDateTime) -> Result<Vec<RoomOption>> {
        let f = |d: NaiveDateTime| d.format("%Y-%m-%dT%H:%M:%S").to_string();
        let v: Value = self
            .get_bearer(
                "/WebUntis/api/rest/view/v1/calendar-entry/rooms/form",
                &[("startDateTime", f(start)), ("endDateTime", f(end))],
            )
            .await?;
        let mut rooms: Vec<RoomOption> = v
            .get("rooms")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|r| RoomOption {
                id: r.get("id").and_then(Value::as_i64).unwrap_or(0),
                name: ["displayName", "shortName", "longName"]
                    .iter()
                    .find_map(|k| r.get(*k).and_then(Value::as_str).filter(|x| !x.is_empty()))
                    .unwrap_or_default()
                    .to_string(),
                available: r.get("availability").and_then(Value::as_str) == Some("BOOKABLE"),
            })
            .filter(|r| r.id > 0)
            .collect();
        rooms.sort_by(|a, b| b.available.cmp(&a.available).then(a.name.cmp(&b.name)));
        Ok(rooms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_exam_rows() {
        let e = exam_from(&json!({
            "examId": 42, "examName": "Schularbeit 2", "examText": "Kapitel 4",
            "examStart": "2026-12-10T08:00:00", "examEnd": "2026-12-10T09:40:00",
            "examType": {"id": 3, "displayName": "SA"}, "subject": {"displayName": "M"},
            "classes": [{"shortName": "10b"}], "userCanEditExam": true, "userCanDeleteExam": true,
        }));
        assert_eq!(e.id, 42);
        assert_eq!(e.type_name, "SA");
        assert_eq!(e.classes, ["10b"]);
        assert!(e.can_delete && !e.from_untis);
        assert!(unwrap_legacy("x", json!({"errors": [{"title": "no right"}]})).is_err());
        assert_eq!(unwrap_legacy("x", json!({"data": 1})).unwrap(), json!(1));
        let u = LessonUpdate { notes_staff: Some(" Beamer defekt ".into()), video_url: Some(String::new()), ..Default::default() };
        assert_eq!(
            u.body(),
            json!({"notesStaff": {"value": "Beamer defekt"}, "videoCall": {"value": {"isActive": false, "videoCallUrl": ""}}})
        );
    }
}
