# WebUntis web frontend: teacher API surface (static analysis of the served JS)

Research date: 2026-12-03. Static analysis only. I downloaded the public JS bundles and read them with grep and small Python scripts. Nothing was executed, nobody logged in, and no API endpoint was called. The only exception is the documented docs check (§0.4): four plain GETs.

This file adds to `docs/TEACHER-API.md`. Section numbers follow that file where possible. §16 maps each of its gaps to what was found here.

## 0. How to read this document

### 0.1 Confidence levels (for this file)

| Tag | Meaning |
|---|---|
| **[G] generated client** | The endpoint is an operation of the OpenAPI-generated TypeScript-axios client in the new UI. The bundle keeps the operation name, HTTP method, path template, path and query parameter names, and the name of the required body parameter (e.g. `examDto`). TypeScript types are erased, so body fields come from the calling code (then **[G+R]**) or are unknown. |
| **[R] request built in code** | A hand-written call site builds the request, so the URL, method and body/query field names can be read from the code. The response fields are the ones the consuming code reads. |
| **[P] path string only** | Only the URL or method name was seen. |

### 0.2 What was analysed

| Bundle | Where | Version / build | What it is |
|---|---|---|---|
| **New UI** ("Untis" SPA, Vite, React + MobX + axios) | `https://<server>/today` → `/assets/index-BePiKBDF.js` (7.7 MB) + 20 lazy chunks + 27 locale chunks | `/environment.json`: `"version": "1.100.1-20261120"` (built 2026-11-20) | `/today`, timetable, lesson detail sidebar, messages, exams, open periods, class register overview, homework list, substitution planning |
| **Legacy "middle-age-frontend"** (webpack 5, React 16, react-hot-loader) | `https://content.webuntis.com/WebUntis/static/2027.5.4/js/untis/main.js` + `webpack.js` + 85 chunks | static path version `2027.5.4` | `/WebUntis/#/basic/...`, `#/classreg/...`: grade book, grade matrix, grade editors, competences, student absence lists, office hours |
| Server-rendered pages (Struts/JSP + Dojo) | `/WebUntis/classregpage.do`, `lessonstudentlist.do`, `#absencelist`, `#classregeventlist`, `#studentduty`, … | – | **The per-lesson class register (attendance, remarks, homework, lesson topic tick) is still one of these pages.** The new UI only embeds it in an iframe (`embedded.do` + `#classregpage?ttid=<periodId>&isBlockSelected=<bool>`). Its form posts are not in any JS bundle I could reach. |

Fetching notes, for repeating this:
- `content.webuntis.com` answers 403 without a `Referer` from a WebUntis host (hotlink protection), and it serves gzip whether or not you ask for it (`curl --compressed`).
- No source maps are served. `*.js.map` on the school host returns the SPA's `index.html`, and on the CDN it returns 404.
- Legacy chunk names come from `__webpack_require__.u` in `main.js`: named chunks such as `classreg/gradesmatrix.js`, plus numeric ones (`2565.js` holds the grade editors).
- The legacy bundle keeps **original function and file names** through `reactHotLoader.register(fn,"saveGrade",".../classreg/grade/gradeeditor/component/endpoints.ts")`, so the legacy endpoint names below are the real source names.

### 0.3 Transports and auth, as the frontends use them

| Transport | Base | Auth / headers (from code) |
|---|---|---|
| New REST ("view" API) | `https://<server>/WebUntis/api/rest/view/vN/...` | `Authorization: Bearer <JWT>`. The JWT comes from `GET /WebUntis/api/token/new` (session cookie). The axios interceptor also sets **`Tenant-Id: <tenantId>`** on every request. JWT claims the UI reads: `per` (permissions), `roles` (comma-separated), `tenant_id`, `user_id`, `exp`, `iat`. |
| Substitution-planning REST | **`https://substitution.webuntis.com/api/v2/...`**. This is a fixed global host from `/environment.json` `spApiURL`, not derived from the school domain. | Same bearer and **`Tenant-Id`** header (not `X-TenantID`). |
| Legacy REST (cookie) | `https://<server>/WebUntis/api/...`, built by `api("classreg")("grade")("grade")` etc. | Session cookie, `credentials:"same-origin"`, `Accept: application/json`, and for every non-GET `X-CSRF-TOKEN: <csrfToken>` plus `Tenant-Id: <tenantId>`. `csrfHeader`, `csrfToken` and `tenantId` appear in the page config JSON embedded in every WebUntis HTML page (also the anonymous login page). Responses are wrapped: `{data:…}` or `{errors:[{code,title,meta}]}`. Dates are **`yyyymmdd` integers** (`toUDate`), and times are `hhmm` integers. |
| Legacy JSON-RPC (cookie) | `POST https://<server>/WebUntis/jsonrpc_web/<serviceName>` body `{id, method, params:[…], jsonrpc:"2.0"}` | Same CSRF and tenant headers. The available services and methods are listed in the page config `serviceDescriptors` (§5.3). |
| Rights | `GET /WebUntis/api/rest/view/v1/app/data` → `permissions: ["NAME:CRUD:<elementType>[:ALL]", …]` | The UI checks `checkRight(name, "C"/"R"/"W"/"D", elementType, needsAll)`. Element type codes: `ALL=0, CLASS=1, TEACHER=2, SUBJECT=3, ROOM=4, STUDENT=5, RESOURCE=6, STAFF=7, BUILDING=11, LEGAL_GUARDIAN=12, APPRENTICE_REPRESENTATIVE=21, ABSENCE_REASON=27, EXAM_TYPE=39, MARK_SCHEMA=83, EXEMPTION_REASON=68, EXCUSE_STATUS=71`. Right names include `EXAMINATION, EXAMSTATISTICS, EXAMLOCK, HOMEWORK, CLASSREGISTER, CLASSEVENT, LESSONTOPIC, CLASSSERVICE, STUDABS, EXCUSE, EXEMPTION, PERFORMANCEASSESSMENT, MESSAGES, OFFICEHOURS, PARENTSDAY, TEACHER_ABSENCE, OWN_TEACHER_ABSENCE, SELF_ABSENCEREASON, SUBSTITUTION_PLANNING, SP_ASK_TEACHER, OWN_ASK_TEACHER_REQUEST, TODOPERDIODSQUERY, LS_STUD_ASSIGNMENT, PERIODINFO, …` (85 in total). |

Observed on the probed school's anonymous login page: `tenantId` equals the school number. That answers how to derive `Tenant-Id`.

### 0.4 API docs check

`GET /WebUntis/v3/api-docs`, `/WebUntis/api/docs` and `/WebUntis/swagger-ui/index.html` all returned 302 (login redirect). `/WebUntis/api/rest/view/openapi.json` returned 404. No public schema.

---

## 1. Grades / Notenbuch (legacy frontend, cookie session) — **new**

All endpoints below live under `https://<server>/WebUntis/api/classreg/...`. Source files are `middle-age-frontend/src/classreg/grade/**` and `src/classreg/gradesmatrix/**`. UI: the lesson's grade matrix (route `#/classreg/gradesmatrix?lsId=<lessonId>`), the single-grade dialog, the final-grade dialog, the "add column" dialog, the grading-model editor and the student's grading result. All are **[R]**: real function names, with fields taken from the calling components.

### 1.1 Grade matrix of a lesson

| Function (source name) | Request | Response fields the UI reads |
|---|---|---|
| `getGradesMatrixPageMetaData` | `GET /api/classreg/gradesmatrix/meta?lessonId=<lsId>` | `{schoolyear:{id,name,semesters:[{id,name,…}]}, lesson:{id,subjects}, possiblePerformanceLevels:[{id,…}], canCreateGrade, canWriteGrade, canDeleteGrade, canAdministrateGradingModelOfLesson}` |
| `getGradesMatrix` | `GET /api/classreg/gradesmatrix/data?lsId=<lessonId>&schoolyearOrSemesterId=<id>` | `{gradeColumns:[{gradeKey, exam:{id,name,date}\|null, examType:{id,longname}, markSchema:{id}, gradeDate, groupIndex}], rows:[{student:{id,name,gradeProtection,disadvantageCompensation}, grades:{<gradeKey>:{id, mark:{id,name}, …}}, finalMark:{assignedMark:{name,markDisplayValue}, suggestedMark}, performanceLevel, absenceTimesTotal, absenceTimesNotExcused, zeugnisbemerkungSchoolyear, zeugnisbemerkungSemester1}]}` |
| `savePerformanceLevel` | `POST /api/classreg/gradesmatrix/performancelevel` body `{studentId, schoolyearOrSemesterId, lessonId, performanceLevelEnumValue}` | errors only |
| `saveZeugnisbemerkung` (report-card remark) | `POST /api/classreg/gradesmatrix/zeugnisbemerkung` body `{studentId, schoolyearOrSemesterId, lessonId, textSchoolyear, textSemester1}` | errors only |

Grade columns are keyed by `gradeKey`. Columns added in the UI but not yet saved use `"0_<examTypeId>_<markSchemaId>_<n>"`, and a column only persists once a grade is saved in it.

### 1.2 Single grade: read, create, edit, delete

| Function | Request | Notes |
|---|---|---|
| `getGradeEditorData` | `GET /api/classreg/grade/gradeEditor/meta?lessonId=&studentId=&examId=&examTypeId=&gradeId=&periodId=` (`-1` or absent when unknown) | → `{grade:{id, markSchemaId, mark:{id,name}, examTypeId, text, date(yyyymmdd)}\|null, markSchemata:[{id,name,marks:[{id,name,…}]}], examTypes:[{id,name,markSchemaId}], defaultMarkSchemaId, studentName, lessonName, examName, gradeProtection, disadvantageCompensation}` |
| **`saveGrade`** | **`POST /api/classreg/grade/grade`** body `{periodId, gradeId (-1 = new), studentId, lessonId, examId (-1 = none), examTypeId, markSchemaId, markId, text, date: yyyymmdd}` | → the saved grade (truthy `data`). Success message `LBL_GRADED [student, mark, exam]`. |
| **`deleteGrade`** | **`DELETE /api/classreg/grade/grade`** with JSON body `{gradeId}` | |
| `getAddColumnEditorData` | `GET /api/classreg/grade/addColumnEditor/meta?lessonId=…` | → `{markSchemata, examTypes, defaultMarkSchemaId, lessonName, schoolyearName}` |

Rules visible in the UI: if `examId > 0` the date is read-only (the exam date). Picking an exam type with `markSchemaId > -1` forces that mark schema.

### 1.3 Final grade (Zeugnisnote / Endnote)

| Function | Request | Notes |
|---|---|---|
| `getFinalGradeEditorData` | `GET /api/classreg/grade/finalGradeEditor/meta?lessonId=&periodId=&studentId=&schoolyearId=` | → `{finalGrade:{id?, text, assignedMark:{id,…}}, markSchemaId, markSchemata, studentName, lessonName, schoolyearName, gradeProtection, disadvantageCompensation}` |
| `saveFinalGrade` | `POST /api/classreg/grade/finalMark` body `{id, studentId, lessonId, schoolYearId, markSchemaId, markId, text}` | → `{finalGrade:{…}}` |
| `saveFinalMark` (grading-result view) | `POST /api/classreg/grade/finalMark` body `{lessonId, studentId, schoolYearId, markId, markSchemaId}` | same endpoint, smaller body |
| `deleteFinalMark` | `DELETE /api/classreg/grade/finalMark?lessonId=&studentId=&schoolYearId=` | |

### 1.4 Grading model / calculated result

| Function | Request |
|---|---|
| `getGradingData` | `GET /api/classreg/grade/grading/meta?lessonId=&studentId=` → `{studentName, klasseNames, subjectNames, teacherNames, schoolYearId, gradingModels:[…]}` |
| `getGradingResult` | `GET /api/classreg/grade/grading?lessonId=&studentId=&schoolYearId=&gradingModelId=` → a tree of nodes with `grades` (see `gradingTreeUtil.ts`) |
| `getGradingModelEditorData` | `GET /api/classreg/grade/gradingModel/editor/meta` (admin of a lesson's grading model) |
| `getGradingForStudentAndLesson` | `GET /api/classreg/grade/grading/lesson?studentId=&lessonId=` (per-student detail rows; `GradeRowType` = `GRADE`, `FINAL_MARK`) |
| (student list) | `GET /api/classreg/grade/grading/list?studentId=&schoolyearId=` |
| (student widget, already in Stundo) | `GET /api/classreg/grade/gradeList?personId=&startDate=&endDate=` |

### 1.5 Competences (Kompetenzraster) [R]
`/api/classreg/competence/...`: `GET view?…` (`getCompetenceViewData`), `GET competenceRating?…`, `POST`/`PUT competenceItemRating`, `POST`/`PUT competenceTextRating`, `POST report` (returns HTML). Bodies not traced.

### 1.6 Exam grades (new UI, bearer) [G+R]
- `GET /api/rest/view/v1/exam-grades?exam=<examId>` → `{studentGrades:[{student:{id,displayName}, grade:{id,displayName,…}, note}], examStatistics:{grades:[{id,displayName,weight}], numParticipants, countPerGrade:[{grade:{id,…},count}], averageGrade, …}}`
- `PATCH /api/rest/view/v1/exam-grades?exam=<examId>` body `examGradesDto` = `{studentGrades:[{student:{id,displayName}, grade:{id,displayName,shortName,longName}, note}], examStatistics:{…, averageGrade, countPerGrade:[{count, grade:{id,displayName,shortName,longName}}]}}`. An unset grade is sent as `grade:{id:-1,displayName:""}`.
- The grading scale is changed via `PUT /exams` with `gradingScale` (§2). Rights: `exam.canWriteGrades`, `PERFORMANCEASSESSMENT` (R/W).

---

## 2. Exams (Prüfungen), new UI, bearer — **new, full CRUD** [G+R]

`ExamsApi` (generated). UI: Lessons → Exams list (`/exams`), the "create exam" wizard from a lesson or period in the timetable detail, the exam form, the grades modal and exam statistics.

| Op | Method + path | Params / body |
|---|---|---|
| `getExamList` | `GET /api/rest/view/v1/exams` | query `start, end` (`YYYY-MM-DD`), `type, klasse, subject, teacher` (ids, optional), `withDeleted` → `{exams:[ExamRow]}` |
| `getExamListFilterData` | `GET /exams/filter?start=&end=` | filter options |
| `getExamListForClass` / `ForStudent` / `ForGuardian` | `GET /exams/for-class` etc. `?start=&end=` | |
| `getExam` | `GET /exams/{id}` | → `ExamDto` |
| `getExamForm` | `GET /exams/{id}/form` | → `{exam:ExamDto, examTypes:[{id,displayName,gradingScaleId,…}], rooms, students, invigilators, users, gradingScales:[{id,displayName}], selectExaminationRoom, selectExaminationTeacher, hasGrades, destroysIndividualAssignments}` |
| `getExamWizardForPeriod` | `GET /exams/wizard-for-period?period=<periodId>&start=&end=&blockCheck=<bool>` | same shape as the form. Create an exam from a lesson in the timetable. |
| `getExamWizardForLesson` | `GET /exams/wizard-for-lesson?lesson=<lessonId>&start=&end=` | same |
| **`createExam`** | **`POST /api/rest/view/v1/exams`** body `examDto` | see below, with `examId:-1` |
| **`updateExam`** | **`PUT /api/rest/view/v1/exams`** body `examDto` | |
| `updateExams` | `PATCH /exams` body `examUpdateListDto` | bulk update (body fields unknown) |
| `updateExamForm` | `PATCH /exams/{id}/form` body `updateExamFormDto` | (fields unknown) |
| **`deleteExam`** | **`DELETE /exams/{id}`** | |
| `deleteExams` | `DELETE /exams?ids=1,2,3` (CSV, the UI sends batches of 100) | |
| `getExamHistory` | `GET /exams/{id}/history` | admin only |
| `getExamStatistics` / `…/report` | `GET /exams/statistics?start&end&klasse&subject&teacher&type[&format]` | |
| Exam types | `GET /exam-types`, `GET /exam-types/{id}`, `GET /exam-types/form`, `POST`/`PUT /exam-types` (`examTypeDto`), `DELETE /exam-types/{id}`, `DELETE /exam-types?ids=` | master data (`MASTERDATA:…:39`) |
| Exam locks (Sperrzeiten) | `GET`/`POST`/`PUT`/`DELETE /exam-locks…`, `POST /exam-locks/conflicts`, `GET /exam-locks/form?schoolyear=` | `EXAMLOCK` |
| Settings | `GET`/`PUT /exam-settings` | |
| Report | `/WebUntis/reports.do?name=ExamDetails&format=pdf\|csv\|xls&examId=` | |

`ExamDto`, as `formExamToExamDto` builds it. The UI spreads the fetched exam (`...exam`) and overwrites these fields:
```json
{"examId": -1,                         // -1 on create
 "examName": "Schularbeit 2", "examText": "Kapitel 4–6",
 "examStart": "2026-12-10T08:00:00", "examEnd": "2026-12-10T09:40:00",   // dayjs format "YYYY-MM-DDTHH:mm:ss"
 "examType": {"id": 3, "displayName": "SA", "shortName": "SA", "longName": "Schularbeit"},
 "rooms":    [{"id": 304, "displayName": "R304", "shortName": "R304", "longName": "R304"}],
 "students": [{"id": 1001, "displayName": "…", "shortName": "…", "longName": "…"}],
 "invigilators": [{"start": "2026-12-10T08:00:00", "end": "2026-12-10T09:40:00", "teachers": [{"id":101,"displayName":"Sch"}]}],
 "exported": false, "deleted": false, "isUntisExam": false,
 "examReturned": "2026-12-17T00:00:00", "examReturnedUser": {"id":…}, "examBookedUser": {"id": <userId>,…},
 "examModifiedUser": {"id": <userId>, "displayName": "<userName>", "shortName": "…", "longName": "…"},
 "gradingScale": {"id": 2, "displayName": "1–6"},
 "subject": {"id":…, "displayName":"M"}, "lesson": …}        // kept from the wizard's exam object
```
Fields of the exam list and the exam itself that the UI reads: `examId, examName, examType{shortName}, classes[{shortName}], teachers[], rooms[], subject{shortName,displayName}, isUntisExam, userCanEditExam, userCanDeleteExam, isDeleted/deleted, canEdit, canDelete, canWriteGrades, exported`.

Exams imported from Untis desktop (`isUntisExam`) are read-only in the web UI.

Rights: the delete button needs `EXAMINATION` with D on element type 0, plus `exam.canDelete`. Edit needs `exam.canEdit`. On a calendar entry the wizard is gated by `CREATE_EXAM` / `EDIT_EXAM` in `permissions`. HTTP 403 means no right.

---

## 3. Homework, class register events, deletes

### 3.1 What the web frontends do
- **No REST write for homework or class register events exists in the new UI.** The generated client only has:
  - `GET /api/rest/view/v4/calendar-entry/new/homework/form?periodId=` (v1 GET and v3 POST with body `calendarEntryNewHomeworkFormRequestDto` also exist) [G]: form data for a new homework. No consumer was found in the web UI; the mobile app uses it.
  - `POST /api/rest/view/v1/classreg/homework/list` body `{classId?, teacherId?, subjectId?, dateRange:{start:"YYYY-MM-DD", end}, dateRangeType:"DAY|WEEK|MONTH|SCHOOL_YEAR"}` → `{homeworkList:[{id, date, dueDate, subject{name}, homework, attachments, createdByUser, …}]}` [G+R]. `GET /classreg/homework/meta` → `{classes, subjects, teachers, schoolYears}` [G+R]. This is the read-only "Homework" list page (`/homework`).
  - `DELETE /api/rest/view/v1/test/classregister/homework/{homeworkId}` [G], `DELETE /test/classregister/grades`, `DELETE /test/classregister/periods/{periodId}/absences-check`, `DELETE /test/messages`, `DELETE /test/officehour/registration?from&to`. These are under `/test/`, so they are probably test-only controllers and are disabled in production [I]. **Do not use.**
- **Homework writes go through legacy JSON-RPC**, which the page config of every WebUntis page advertises [P: service and method names only]:
  - `POST /WebUntis/jsonrpc_web/jsonHomeworkService` with method **`save`** or **`deleteHomework`**. The params are not in any reachable bundle: the server-rendered class register page (`classregpage.do`) calls them. Likely `deleteHomework(homeworkId)` [I].
- **Class register events (remarks)**: the per-lesson page is `classregpage.do` (server-rendered). The list page is `#classregeventlist` (server-rendered). The only REST call in JS is the parent or student confirming a remark: `POST /WebUntis/api/classreg/classregevents/confirm` body `{classregEventId}` [R]. **Create, edit and delete of remarks are not in the JS** (still unknown, see §16).
- Delete of a calendar entry: `DELETE /api/rest/view/v1/calendar-entry/{id}` [G+R]. The web UI uses it only for additional periods and overbookings it created ("delete calendar entry"), not for lessons.

### 3.2 Generic calendar-entry creation (new) [G+R]
- `POST /api/rest/view/v1/calendar-entry/additional-period/` body `{startDateTime, endDateTime, subjectId?, klassen:[ids], teachers:[ids], rooms:[ids]}` (additional lesson).
- `POST /api/rest/view/v1/calendar-entry/event/` (event; body not traced).
- `GET /calendar-entry/new/form?startDateTime=&endDateTime=`, `GET /calendar-entry/types`, `GET /calendar-entry/new/rooms/form?startDateTime=&endDateTime=`.

---

## 4. Attendance and the class register

### 4.1 Per-lesson attendance (Abwesenheiten erfassen)
The web UI has **no JSON API for per-lesson attendance**. The lesson detail's "Class register" tab is an iframe of the server-rendered `classregpage.do?ttid=<periodId>&isBlockSelected=<bool>`. The "Students" tab is an iframe of `lessonstudentlist.do?lsid=<lessonId>`, and "Student period assignment" is one of `#studentlessonperiodmatrix?lessonId=`. The iframe reports back with `postMessage` payloads `{periodId, topic, isAbsencesChecked}` (event `CR_OVERVIEW_PERIOD_DETAILS_UPDATE`). That supports mathlab's working fallback (`POST classregpage.do … absencechecked=absencechecked`, see TEACHER-API §4.7) as the web's real mechanism.

Related JSON-RPC services advertised in the page config [P]: `jsonStudentgroupService.getStudentLessonPeriodMatrix` and `.submitStudentLessonPeriodData` (student-to-period assignment), and `jsonStudentLessonMatrixService.getFilter`, `.load` and `.save`.

### 4.2 Open periods (missing checks or topics) — corrections to TEACHER-API §4.7 [G+R]
- `GET /api/rest/view/v1/classreg/open-periods/meta` → `{allowedFilters:[…], defaultFilter, canReadAll, canSeeHistory, classes, teachers, subjects, …}`
- `POST /api/rest/view/v1/classreg/open-periods` body `{classId?, teacherId?, subjectId?, filter, dateRange:{start:"YYYY-MM-DD", end}}` → `{periods:[Row], total, teachers:[{id(userId), personId, …}]}`
  - **`filter` enum (`ClassRegOpenPeriodsFilterEnum`) = `TOPIC_OPEN | ABSENCE_OPEN | TOPIC_OR_ABSENCE_OPEN`.** The mathlab test used `LESSONTOPIC_OPEN`, `ALL` and `ABSENCE_CHECKED`, which do not exist. The values the server accepts for a given user are in `meta.allowedFilters`.
  - Row: `{period:{id, dtRange:{start,end}, subject:{el:{id,name,nameShort}}, classes:[{el}], teachers:[{el}], rooms:[{el}]}, type ("ACTIVITY"), absCheckNeeded, absChecked, topicNeeded, topicShort, topicId, canAccessTopic}`
  - Without `canReadAll`, a teacher or class filter is required.
- Report: `/WebUntis/reports.do?name=OpenPeriod&format=pdf&rpt_sd=<yyyymmdd>&rpt_ed=<yyyymmdd>…`.

### 4.3 Class register overview (class teacher, week grid) [G+R]
- `GET /api/rest/view/v2/classreg-overview/meta` → `{teachers, classes, subjects, allowedStartDate, allowedEndDate, …}`
- `POST /api/rest/view/v2/classreg-overview` body `{dateRange:{start,end}, teacherId?, classId?}` (one of the two is required). Response not traced in detail.

### 4.4 Student absence administration (SAA), REST [G]
`ClassRegAbsencesViewApi` is in the web's generated client, but **nothing in the web UI calls it**; only the mobile app uses it. Operations, confirming and extending TEACHER-API §4.9:
`GET v1/classreg/absences/meta`; `POST v1|v2/|v3|v4/classreg/absences` (`classRegStudentAbsencesListRequestDto[V2|V3]`); `PUT v1/classreg/absences/{absenceId}` (`classRegStudentAbsenceDto`); `PUT v2/classreg/absences/` (`classRegStudentAbsenceSaveRequestDto`); `PUT v3/classreg/absences` (`…SaveRequestDtoV3`); `DELETE v1/classreg/absences/{absenceId}`; `GET v1/classreg-absence/{absenceId}/times` → `{absenceTimes:[{startDateTime,endDateTime,excuse:{status,counts},…}]}` (the web uses this one).
Enums: `ClassRegStudentAbsenceSaveStrategy = ABSENCE_WRITE | ABSENCE_COMBINE | ABSENCE_WRITE_SEPARATE`, `ClassRegExcuseStatusTypeEnum = OPEN | NOT_EXCUSED | EXCUSED`, `ClassRegDateRangeTypeEnumV2 = DAY | WEEK | MONTH | SCHOOL_YEAR | LAST_WEEK | LAST_14_DAYS | LAST_30_DAYS`, `StudentAbsenceParentManualNotificationStatusEnum = NOTIFIED | NOT_NOTIFIED`, `StudentAbsenceParentAutoNotificationStatusEnum = NO_AUTO_PARENT_NOTIFICATION_AND_NO_ATTEMPT | PARENT_AUTO_NOTIFICATION_SUCCESSFUL | PARENT_AUTO_NOTIFICATION_FAILED`, `AbsenceReasonPrivilegeEnum = LOW | NORMAL | HIGH`.

### 4.5 Legacy absence REST (cookie) [R]
Source `classreg/absences/widget/absence.ts`. Paths are under `/WebUntis/api/classreg/absences/`. Dates are `yyyymmdd` and times `hhmm`.

| Function | Request |
|---|---|
| `loadAbsenceMetaData` | `GET meta` → `{absenceReasons, excuseStatuses, canAbsenceReasonChange, isAbsenceReasonAndTextHidden, …}` |
| list | `GET students?startDate=&endDate=&studentId=&excuseStatusId=(-3 = all)&includeTodaysAbsence=` |
| `createStudentAbsence` (self or parent report) | `POST students/self` body `{studentId, startDate, startTime, endDate, endTime, text, reasonId}` → `{result, conflicts:[]}` |
| `updateStudentAbsence` | `POST students/edit` (same body + `absenceId`) |
| `deleteStudentAbsence` | `DELETE students` JSON body `{absenceIds:[…]}` |
| `getStudentAbsence` | `GET student?absenceId=` → `{absence:{startDate,startTime,endDate,endTime,text,reasonId,…}, meta}` |
| **`createTeacherAbsence`** (own absence) | **`POST teachers/self`** body `{teacherId, startDate, startTime, endDate, endTime, text, reasonId}` |
| `updateTeacherAbsence` | `POST teachers/edit` |
| `getTeacherAbsence` | `GET teachers?absenceId=` |
| `deleteTeacherAbsence` | `DELETE teachers` JSON body `{absenceIds:[…]}` |
| absence times | `GET /api/classreg/absencetimes/meta`, `GET /api/classreg/absencetimes/student?…` |

Other student-scoped widgets: `GET /api/classreg/exemptions?…` and `GET /api/classreg/classservices?…`.

---

## 5. Lehrstoff (teaching content) and lesson notes

### 5.1 Teaching content, new REST — **this is what the web UI uses** [G+R]
`ClassRegLessonTopicViewApi`. UI: the "Teaching content" sidebar (from open periods and lesson detail).

| Op | Request | Response |
|---|---|---|
| `getLessonTopicsMetaData` | `GET /api/rest/view/v1/classreg/lesson-topics/meta` | `{teachingMethods:[{id,name}], futureTopicAllowed, oneDriveAllowed}` |
| `getPeriodLessonTopics` | `GET /api/rest/view/v1/classreg/lesson-topics/period/{periodId}?nearbyCount=<±n>&exceptThis=<bool>` (the UI sends `-5` = this and 5 previous periods; positive = following periods) | `{periodTopics:[{period:{id, dtRange:{start,end}, subject:{el:{name}}, classes, teachers, rooms}, topic:{id, periodId, methodId, text, attachments:[{id, driveId, name, url}]}\|null, backColor, canSave, blockRange}]}` |
| **`saveOrUpdateLessonTopic`** | **`PUT /api/rest/view/v1/classreg/lesson-topics`** body `{forceBlock: bool, topic:{id (absent = new), periodId, text, methodId, attachments:[{id:0, driveId, name, url}]}}` | `{topics:[{periodId, topicId, text, …}]}`, one per period of the block when `forceBlock` |
| `getLessonTopicHistory` | `GET /api/rest/view/v1/classreg/lesson-topics/{topicId}/history` | `{changes:[…]}` (needs `meta.canSeeHistory`) |
| (suggestions) | `GET /api/rest/view/v1/calendar-entry/{id}/recent-teaching-contents?cnt=<n>` [G] | |

Legacy read: `GET /WebUntis/api/classreg/lessontopic?periodId=` [R] (confirms TEACHER-API §3.4). Legacy JSON-RPC: `jsonLessonTopicService.renumberLessonTopics` [P].

### 5.2 Calendar-entry PATCH — **body shape confirmed by calling code** [G+R]
Ops `updateCalendarEntry` (v1) and `updateCalendarEntryV2`: `PATCH /api/rest/view/{v1|v2}/calendar-entry/{id}?blockCheck=<bool>`. `updateBlockCalendarEntry[V2]`: `PATCH /api/rest/view/{v1|v2}/calendar-entry/{id}/block`. Both accept an optional `User-Agent` header parameter. The web uses **v2** and uses `/block` when a block is selected and `singleEntries.length > 1`. Bodies sent by the web UI (each field optional, `{value:…}` wrapper confirmed):
```json
{"notesStaff": {"value": "Beamer defekt"}}
{"notesAll":   {"value": "Taschenrechner mitbringen"}}
{"notesStaffFiles": {"value": [FileDescriptor…]}}      // note: the whole array is wrapped, not each item
{"notesAllFiles":   {"value": [FileDescriptor…]}}
{"rooms":    {"value": [304, 305]}}
{"teachers": {"value": [101]}}
{"isCancelled": {"value": "CANCEL"}}                    // CancelEnum = CANCEL | UNCANCEL
{"videoCall": {"value": {"isActive": true, "videoCallUrl": "https://…"}}}
```
The web UI does **not** write `teachingContent` through PATCH; it uses §5.1. Errors come back as `response.data.errorMessage`. File uploads: `POST /api/rest/view/v2/files` (multipart `fileContent`) [G]. `FileDescriptor` = `{storageId, name, downloadUrl, storageProvider: ONEDRIVE|ONEDRIVE_V8|STORAGE_SERVICE}`.

### 5.3 `calendar-entry/detail` teacher fields
`GET /api/rest/view/{v1|v2}/calendar-entry/detail?elementType=&elementId=&startDateTime=&endDateTime=&homeworkOption=RELEVANT|DUE` and `GET …/calendar-entry/{id}/detail?homeworkOption=` [G].
**`CalendarPermissionsEnum` (actual wire values)**: `EDIT_ROOM, MOVE, EDIT_TEACHERS, ACCESS_CLASS_REGISTER, CANCEL, RECOVER, EDIT_RESOURCE, WRITE_NOTES_ALL, WRITE_NOTES_STAFF, WRITE_VIDEO_CALL, WRITE_HOMEWORK, WRITE_STUDENT_ABSENCE, WRITE_TEACHING_CONTENT, WRITE_CLASS_REGISTER_ENTRIES, CREATE_EXAM, EDIT_EXAM, READ_STUD_ABSENCE, READ_HOMEWORK, READ_CLASSREGEVENT, ACCESS_STUDENT_ASSIGN, ACCESS_STUDENT_PERIOD_ASSIGNMENT, SHOW_LESSON_NUMBER`. This corrects TEACHER-API §3.1: the web enum has **`WRITE_STUDENT_ABSENCE`** (not `WRITE_STUD_ABSENCE`) and **no `CUSTOM_DELETE_CLASS_REGISTER_ENTRIES`**; it adds `SHOW_LESSON_NUMBER`.
The UI reads `permissions`, `singleEntries`, `lesson.lessonId`, `status`, `notesAll(Files)`, `notesStaff(Files)`, `videoCall`, `rooms` and `teachers`. Also `GET /calendar-entry/platform-application/tabs?id=&blockSelected=` (third-party tabs). `CalendarDtoStatusEnum` adds `MOVED_AWAY, MOVED_HERE` to the values in TEACHER-API.

---

## 6. Messages (bearer) — mostly confirms TEACHER-API §9 [G+R]
New or corrected operations:
- **Send** `POST /api/rest/view/v2/messages`, multipart: part `request` = `{subject, content, recipientOption, recipientPersonIds, recipientGroupIds, copyToStudent, requestConfirmation, draftMessageId?, oneDriveAttachments:[{downloadUrl, driveId, id, fileName}], forbidReply}`, plus `attachments` file parts. **For `recipientOption` ∈ {CUSTOM, STAFF, TEACHER}** the UI uses `POST /api/rest/view/v2/messages/users` with `{subject, content, requestConfirmation, recipientUserIds, draftMessageId?, oneDriveAttachments, forbidReply}`.
- Reply `POST v2/messages/{id}/reply` (multipart `request` = `{subject, content, oneDriveAttachments}`).
- Drafts `POST v2/messages/drafts`, `PUT v2/messages/drafts/{id}` (multipart `request` + `attachments`); `GET v1/messages/drafts[?searchText]`, `GET v1/messages/drafts/{id}?contentAsHtml=`.
- `GET v1/messages/{id}?contentAsHtml=`, `GET v1/messages/sent/{id}?contentAsHtml=`, `GET v1/messages/{id}/reply-form?contentAsHtml=`, `GET v1/messages/{id}/attachment` (blob).
- **New**: `POST v1/messages/bulk-delete` (`messageBulkDeleteRequestDto`), `DELETE v1/messages` (bulk), `POST v1/messages/recipients/static/users` body `{userIds:[…]}` → `{users}`, `GET v1/messages/recipients/static/teachers`, quick filters `GET|POST v1/messages/recipients/quickfilters`, `GET|PUT|DELETE …/quickfilters/{id}`, `GET|POST v1/messages/recipients/quickfilters/standard/restore`, dynamic filters `GET|POST v2/messages/recipients/quickfilters/dynamic`, `GET|PUT|DELETE …/dynamic/{id}`, `GET v1/messages/recipients/{recipientOption}/filter?includeQuickFilters=`.
- Enums: `MessageRecipientOption = PARENTS, STUDENTS, STAFF, TEACHER, CUSTOM`; `MessageFilterTypeV2 = CLASS, ROLE, DEPARTMENT, USER_GROUP, QUICK, DYNAMIC`; `MessagePersonSectionDtoType = CLASS_TEACHERS, TEACHERS, OTHERS`.
- Rights: `MESSAGES` C on element type 0 (send). The open-periods page can send to the teachers of the selected periods.

---

## 7. Teacher's own absences, substitutions, ask-teacher, office hours, seating, class services

### 7.1 Own absence [G+R]
- WebUntis REST (`TeacherAbsenceViewApi`): `GET /api/rest/view/v1/teacher-absences/form`. `POST /api/rest/view/v1/teacher-absences` body `{id:-1, teacherId, startDateTime, endDateTime, reasonId, note}`; **HTTP 409 means it overlaps an existing absence**. `POST /teacher-absences/{id}` body `{startDateTime, endDateTime, reasonId, note}` (update). `DELETE /teacher-absences/{id}`. `GET /teacher-absences/count/{reasonId}`. Reasons: `GET|PUT /teacher-absence-reasons`, `DELETE /teacher-absence-reasons/{id}`.
- SP host: `GET https://substitution.webuntis.com/api/v2/view/teacher-absences?startDate=&endDate=&groupBy=CAUSE|NONE` (op `getTeacherOwnAbsences`, "My absences" page `/substitution-planning/my-absences`). `GET /api/v2/view/teacher-absences/teacher/?teacherId=&start=&end=` (`CoreDataControllerApi.getTeacherAbsences`) → `[{wuAbsenceId, startDateTime, …}]`.
- Legacy alternative: `POST /WebUntis/api/classreg/absences/teachers/self` (§4.5).
- Rights: `OWN_TEACHER_ABSENCE`, `SELF_ABSENCEREASON`, `TEACHER_ABSENCE`, `TEACHER_ABSENCE_VIEW_RESTRICTED`.

### 7.2 Substitution requests ("ask teacher") [G+R]
On `https://substitution.webuntis.com` with bearer and `Tenant-Id`:
- `GET /api/v2/view/ask-teacher-requests-view` (op `getTeacherInformation`), the teacher's inbox.
- `POST /api/v2/periods/{periodId}/changes/ask-teacher/teacher/accept` and `…/decline` (no body).
- Planner side: `POST /api/v2/periods/{periodId}/changes/ask-teacher` body = array of teacher ids; `DELETE /api/v2/periods/{periodId}/changes/ask-teacher`; `DELETE …/ask-teacher/teacher/{teacherId}`.
- Enums: `AskTeacherRequestStateEnum = ACCEPTED, DECLINED, PENDING, EXPIRED, TAKEN`, `TeacherProposalOptionTypeEnum = CANCELLATION, NO_SUBSTITUTION, SUBSTITUTION, SUPERVISION, ASK_TEACHER, SHIFT`, `OptionNotAvailableEnum = NOT_SUPPORTED_FOR_TEAM_TEACHING, IN_THE_PAST, NO_TEACHER_USERS, NO_TEACHERS_AVAILABLE`.
- Rights: `SP_ASK_TEACHER`, `OWN_ASK_TEACHER_REQUEST`.
- Planner-only (out of scope): `PUT /api/v2/periods/{id}/changes[/rooms|/teachers]`, `…/publish`, `…/unpublish`, `GET /api/v2/view/period-groups`, `…/teacher-proposal-view?periodId&teacherId`, `…/room-proposal-view`, `/api/v2/reports/counter/*`, `GET /api/v2/periods/day-states?date_from&date_to`.

### 7.3 Office hours
- Legacy public: `GET /WebUntis/api/public/officehours/settings`, `/classes`, `/hours?…`, `/registrations` [R paths].
- The teacher's registration list is server-rendered: `officehourteacher/userregistrations?teacherId=<personId>` (iframe) [P].
- Parents' day for a teacher: `parentsdayteacher?selId=` (iframe), `GET /api/rest/view/v1/parent-teacher-day/dashboard` [G], and the legacy JSON-RPC `jsonParentsDayService` (31 methods, e.g. `getTeacherData`, `saveTeacherAbsence`, `saveTeacherRoom`, `getMatrixData`) [P].

### 7.4 Seating plans
No string `seating`/`Sitzplan` in any bundle. **Not in the web JS.**

### 7.5 Class services (Klassendienste)
- Master data: `GET|POST /api/rest/view/v1/student-duties`, `PUT|DELETE /student-duties/{id}`, `…/custom-order` [G]. These define the duty types; nothing here assigns them to students.
- Assignment is server-rendered (`#studentduty`). `jsonStudentDutyService` is advertised with an **empty** method list [P].

### 7.6 Other useful reads [G]
- `GET /api/rest/view/v1/app/data` → `{user, tenant, permissions:[right strings], settings, currentSchoolYear, …}`
- `GET /api/rest/view/v1/teachers/{id}/timetable?date=` (`SubstitutionDataViewApi.getTeacherLessonData`)
- `GET /api/rest/view/v1/calendar-entry-today/?startDate&endDate&classId&studentPersonId&teacherPersonId`
- `GET /api/rest/view/v2/home`; `HomeCellTypeEnum = MY_EVENTS, CLASS_TEACHER, PARENTS_DAYS, CONTACT_HOURS, STUDENT_ABSENCES, STUDENT_ABSENCES_ADMINISTRATION, TEACHER_ABSENCES, SUBSTITUTION_REQUESTS`
- `GET /api/rest/view/v1/dashboard/cards[/status|/detail]`, `PUT /dashboard/cards/{id}` (mark read)
- `GET /api/rest/view/v1/students/{id}/lessons`, `GET /students/student-groups`

---

## 16. Fills these gaps in TEACHER-API.md §16

| Gap in TEACHER-API §16 | Result |
|---|---|
| **Grades entry: no API known** | **Found (legacy cookie REST, [R])**: `GET /api/classreg/gradesmatrix/meta?lessonId=`, `GET /api/classreg/gradesmatrix/data?lsId=&schoolyearOrSemesterId=`, `GET /api/classreg/grade/gradeEditor/meta?…`, **`POST /api/classreg/grade/grade`** `{periodId, gradeId, studentId, lessonId, examId, examTypeId, markSchemaId, markId, text, date}`, **`DELETE /api/classreg/grade/grade`** `{gradeId}`, final marks (`POST`/`DELETE /api/classreg/grade/finalMark`), performance level, report-card remarks. Mark schemes come from `gradeEditor/meta.markSchemata[].marks[]`. The marking period is `schoolyearOrSemesterId` (from `gradesmatrix/meta.schoolyear.semesters`). Exam grades also have a bearer REST: `GET`/`PATCH /api/rest/view/v1/exam-grades?exam=`. Response shapes are partial (fields read by the UI). Needs `X-CSRF-TOKEN` on writes. |
| **Exam creation: no API known** | **Found ([G+R])**: `POST`/`PUT /api/rest/view/v1/exams` with `ExamDto`, `DELETE /exams/{id}`, `DELETE /exams?ids=`, `GET /exams/wizard-for-period?period=&start=&end=&blockCheck=` to prefill from a lesson, `GET /exams/{id}/form`, exam types, locks, statistics. |
| **Deleting homework and class register events** | **Partly.** Homework: `POST /WebUntis/jsonrpc_web/jsonHomeworkService` methods `save` and `deleteHomework` exist (from page config) [P]. Params unknown. REST has only `/test/…/homework/{id}` (do not use). Class register events: create, edit and delete are **still unknown** (server-rendered `classregpage.do` / `#classregeventlist`). The REST has only `POST /api/classreg/classregevents/confirm {classregEventId}` (parent confirmation). |
| `submitAbsencesChecked2017` no-op | No REST tick exists in the web either. The web ticks inside the iframed `classregpage.do`, which confirms mathlab's form-post fallback. **New**: open-periods `filter` values are `TOPIC_OPEN, ABSENCE_OPEN, TOPIC_OR_ABSENCE_OPEN`, gated by `meta.allowedFilters`. The `LESSONTOPIC_OPEN` mathlab tried is not a valid value. |
| **REST calendar PATCH wrapper unverified** | **Confirmed by calling code**: `{field:{value:…}}`, with `isCancelled:{value:"CANCEL"\|"UNCANCEL"}` as a plain string and file arrays wrapped whole (`notesStaffFiles:{value:[…]}`). The web uses **v2** (`PATCH /api/rest/view/v2/calendar-entry/{id}[?blockCheck]` and `/{id}/block`). Teaching content is **not** written via PATCH but via `PUT /api/rest/view/v1/classreg/lesson-topics` `{forceBlock, topic:{id?, periodId, text, methodId, attachments}}`. |
| `studentAssignments` | Not in the web bundles (the web uses the iframed `#studentlessonperiodmatrix` and JSON-RPC `jsonStudentgroupService.getStudentLessonPeriodMatrix` / `submitStudentLessonPeriodData` [P]). Still unknown. |
| Class-wide class services and events | Class services: still unknown (server-rendered `#studentduty`; `jsonStudentDutyService` has no methods). Class-wide overview: `POST /api/rest/view/v2/classreg-overview {dateRange, classId\|teacherId}` [G+R]. |
| **Substitution host and `X-TenantID`** | **Resolved**: the host is the fixed `https://substitution.webuntis.com` (`/environment.json` `spApiURL`), the header is **`Tenant-Id`**, and its value is `tenantId` (page config / JWT `tenant_id`), which on the probed school equals the school number. |
| Privacy: lean student list | `calendar-entry/detail` still has no visible `students` consumer in the web. The leanest lists are `GET /api/rest/view/v1/exams/wizard-for-period` (`students`), `gradesmatrix/data.rows[].student`, and `GET /api/rest/view/v1/students/{id}/lessons` (reverse direction). Per-lesson roster for attendance: still `getPeriodData2017` or the server page. |
| No teacher response captures | Unchanged: this file adds the fields the web UI reads, not real responses. |
| Verify with `untis-probe` | Still needed. Highest value: `POST /api/classreg/grade/grade`, `PUT /api/rest/view/v1/classreg/lesson-topics`, `POST /api/rest/view/v1/exams`, `PATCH /api/rest/view/v2/calendar-entry/{id}`. |

### Still unknown after this pass
- Per-lesson attendance create/edit/delete, lateness and the "checked" tick over a JSON API (the web uses the server-rendered `classregpage.do`). The mobile RPC (`createImmediateAbsence2017` etc.) remains the API path.
- Class register event (remark) create, edit and delete.
- `jsonHomeworkService.save` / `deleteHomework` parameter shapes.
- Seating plans (no web code).
- Class service assignment.
- Bodies of `examUpdateListDto`, `updateExamFormDto`, `classRegStudentAbsenceSaveRequestDtoV3` (types are erased; no web caller).

## 17. Most valuable new endpoints for a Stundo teacher UI
1. `PUT /api/rest/view/v1/classreg/lesson-topics` + `GET …/lesson-topics/period/{periodId}?nearbyCount=-5` + `GET …/lesson-topics/meta`. This is the web's own Lehrstoff path, with history, teaching methods and block support.
2. `POST /api/rest/view/v1/classreg/open-periods` with `filter: TOPIC_OR_ABSENCE_OPEN` (after `…/meta`) for an "open tasks" badge, covering both missing topics and missing absence checks.
3. `PATCH /api/rest/view/v2/calendar-entry/{id}` for notes (all/staff), cancel and uncancel, and room changes.
4. Exams: `GET /exams/wizard-for-period` → `POST /exams`; `PUT /exams`; `DELETE /exams/{id}`; grades via `GET`/`PATCH /exam-grades?exam=`.
5. Grade book (cookie + CSRF): `gradesmatrix/meta` → `gradesmatrix/data` → `grade/gradeEditor/meta` → `POST`/`DELETE grade/grade`.
6. `GET /api/rest/view/v1/app/data` for the user's right strings (`EXAMINATION:CRUD:0` style) to gate the UI.
7. Own absence: `POST /api/rest/view/v1/teacher-absences` (409 = overlap). Ask-teacher inbox: `GET https://substitution.webuntis.com/api/v2/view/ask-teacher-requests-view` + accept/decline.
