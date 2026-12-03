# WebUntis teacher API: gaps closed with a logged-in student session

Date: 2026-12-03. Server build: legacy static `2027.5.4`, same as in `docs/WEBUNTIS-WEB-API.md`.
Account: the user's own **student** account (`personType 5`, role `STUDENT`).

**Method.** Each run did one JSON-RPC `authenticate` on `/WebUntis/jsonrpc.do`, then `GET /WebUntis/api/token/new` for the bearer runs, then only GETs, then `logout`. In total that was 176 GETs over 11 sessions, sent one after another with a 0.7 s pause.
- No POST, PUT, PATCH or DELETE went to any other endpoint.
- No JSON-RPC method other than `authenticate` and `logout` was called.
- No form was submitted.
- No downloaded JS was run.

**Files.** Downloads are in webuntis-loggedin/`. Scripts and URL lists are in tools-loggedin/` (`fetch.py`, `sanitize.py`, `list*.txt`).
- Saved bodies have the CSRF token, session id, JWT and password redacted.
- Names and free text in JSON and dialog HTML were scrubbed after the fetch.
- Ids below are placeholders (`<periodId>`, `<lessonId>` …) unless a value is a server constant or an enum.

**Confidence tags.**

| Tag | Meaning |
|---|---|
| **[C]** | Read from the code that builds the call, plus the original module name. |
| **[S]** | Seen in a real server response or a server-rendered HTML form. |
| **[I]** | Inferred. |

## Key discovery: where the legacy class-register code lives

- The logged-in pages (`index.do`, `embedded.do`) load two Dojo layers that the anonymous page does not load: `static/2027.5.4/js/webuntis/main.js` and `js/webuntis-embedded/main.js`. Their `dojoConfig` has `baseUrl = https://content.webuntis.com/WebUntis/static/2027.5.4/js/`, with the packages `grupet`, `webuntis`, `webuntis-embedded`, `untis` and `pods`.
- Modules that are not in the layers load one by one from `<baseUrl>/<module>.js`. The CDN serves them to anyone who sends a WebUntis `Referer`. Examples: `grupet/widget/classreg/*`, `grupet/service/*`, `grupet/widget/app/studentdutymatrix/*`.
- The class-register dialogs are `grupet/mvc/views/basic/ServerRenderedView` subclasses. Each loads `<href>.do` from the server and renders the returned HTML form. The dialog ids map to these URLs:

| Dialog id | Server URL |
|---|---|
| `homeworkDialog` | `homeworkdlg.do` |
| `classregEventDialog` | `classregeventdlg.do` |
| `lessonTopicDialog` | `lessontopicdlg.do` |
| `absenceDialog` | `absencedlg.do` |
| `gradeDialog` | `gradedlg.do` |
| `examAssessmentDialog` | `examassessmentdlg.do` |
| `seatingPlanDialog` | `seatingplandlg.do` |
| `multipleMarkEntryDialog` | `multiplemarkentrydlg.do` |

  The full list is in `webuntis_main.js`, offset about 630 k.
- A plain GET of these `.do` URLs answers with the Spring error `Required request parameter '<name>' …`. That error gives the parameter names (see §5).
- `GET /WebUntis/jsonrpc_web/<service>` answers HTTP 400 with an empty body. **No SMD is served.** The service and method list comes only from the page config `serviceDescriptors`.

---

## 1. `jsonrpc_web/jsonHomeworkService.save` / `deleteHomework` (TEACHER-API-GAPS §1.2, §9 item 4): **RESOLVED** [C]

**Sources:**
- `grupet/service/HomeworkService.js`, which proxies `jsonHomeworkService`.
- `grupet/widget/classreg/homework/HomeworkContainer.js`, the homework dialog body.
- `grupet/inject/proxy` in `webuntis/main.js`, which defines the `GRUPET-JSON-RPC` envelope.

**Transport.**
- `POST /WebUntis/jsonrpc_web/jsonHomeworkService`, `Content-Type: application/json`.
- The CSRF header comes from `untis.common.addCsrfToken` (`middle-age-frontend/src/common/csrf.ts`): **`X-CSRF-TOKEN: <page-config csrfToken>`**, with the header name from page config `csrfHeader`.
- Body: `{"id": <n>, "method": "<name>", "params": [<positional args>], "jsonrpc": "2.0"}` (`namedParams:false`).
- The Dojo deserializer returns `response.result`. If `response.error` is set, it throws `Error(error.message)`. `handleResponse` then looks at `error.data.is.validationError` / `argumentRuntimeException` together with `messageId` / `messageArgs`.

**Save** (create, edit, and toggle "completed"): `save(homework)`.
```json
{"id":0,"jsonrpc":"2.0","method":"save","params":[{
  "id": -1,                 // -1 = new; existing id = update
  "lessonId": <lessonId>,
  "date": 20261203,         // yyyymmdd int: date given (data.currentDate for new)
  "dueDate": 20261207,      // yyyymmdd int (default data.nextDate = next period of the lesson)
  "homework": "<text>",     // required, client checks forbidden chars
  "remark": "<text>",       // maxlength 255
  "attachments": [{"id":…, "driveId":…, "name":…, "downloadUrl":…}],  // OneDrive files, [] normally
  "completed": false
}]}
```
- This exact object comes from `HomeworkContainer.homework(a)`.
- The response is read as `result.homework`, with fields `{id, attachments, lessonId, date, dueDate, homework, …}`. `homework.id < 1` (or missing) counts as **failure**.
- On success the UI posts `CR_OVERVIEW` details `{id, lessonId, date, dueDate, homework, deleted:false}`.
- If the new due date is earlier than `date`, the client also sets `date = dueDate`.

**Delete:** `deleteHomework(homeworkId)`.
```json
{"id":1,"jsonrpc":"2.0","method":"deleteHomework","params":[<homeworkId>]}
```
A truthy `result` means it was deleted. A confirm dialog (`IDS_SHOULD_DELETE_ELEM`) guards the call.

**Where `lessonId`, dates and ids come from.**
- `GET /WebUntis/homeworkdlg.do?lsid=<lessonId>&startdate=<yyyymmdd>[&id=<homeworkId>]` [S] returns a form `homeworkform` with widget `grupet/widget/classreg/homework/HomeworkContainer` and this `data`:
  `{periodId, lessonId, currentDate, nextDate, startDate, endDate (school year), periods:[yyyymmdd…], readOnly, selId, startDateTime, endDateTime, mecklenburgVorpommern, homeworks:[{id, lessonId, timetableId, lessonNo, date, dueDate, completed, homework, remark, userId, lastUpdate (epoch ms), subjectId, version, attachments, type, startDate, endDate, startTime, endTime}]}`.
- For a student `readOnly:true`.
- The "completed" tick in the item title is rendered even when `readOnly`. It calls `save` with the full object. Students can therefore probably call `save` for the tick [I], and the method sits in the student's `serviceDescriptors` too. Not tested.

**Still unknown:** the exact server error for a teacher without the right (probably a JSON-RPC error with `data.is.argumentRuntimeException` and a `messageId`). Whether the server accepts `lessonId` without a `periodId`: the client never sends a period, only `lessonId` plus dates [C].

**Verdict:** this is a usable cookie/CSRF alternative to the mobile `submitHomeWork`. It is much simpler: no `auth` OTP and no `ttId`. Delete takes only an id.

---

## 2. Web class register remarks (Klassenbucheinträge) create, edit and delete (TEACHER-API-GAPS §2.3, §9 item 5): **mostly resolved** [S + C]

There is still **no JSON API**. The web uses the server-rendered form `classregeventdlg.do`, submitted by `grupet/widget/FormAdapter`. That form is reachable with GET and is rendered even for a student, without save or delete buttons.

**Open the form:**

| Request | Result |
|---|---|
| `GET /WebUntis/classregeventdlg.do?ttid=<periodId>` | New remark for a period [S]. The form action becomes `classregeventdlg.do?ttid=<periodId>`, the time defaults to the period start, and the `studentIds` options are the period's students. |
| `GET /WebUntis/classregeventdlg.do?selId=<eventId>` | Existing remark [S]. For the student the server answered `"no right <eventId>"`, so it loaded that event. **`selId` is the edit/delete parameter.** `?id=` is ignored and gives an empty form. |

**Form fields** [S], with names exactly as in the HTML:

| Field | Value |
|---|---|
| `_csrf` | hidden; CSRF token |
| `studentIds` | multi-select; student ids. Either this or `classIds`, never both (client validation `IDS_NO_STUD_CLASS_SEL`). |
| `classIds` | multi-select; class ids |
| `eventReason` | `FilteringSelect` named `eventReason`; reason id, optional. The reasons are embedded in `data-dojo-props`: `eventReasons:[{id, name, elementType (5 student / 1 class), eventReasonGroupId}]`, `eventReasonGroups:[…]`, `eventReasonId` (-1 = none). |
| `date` | `DateTimeSelect` `pathStartDate:'date'`, a dijit `DateTextBox`. The serialised form value is ISO `yyyy-MM-dd` [I: dijit default]. |
| `time` | `pathStartTime:'time'`, a `grupet/widget/TimeSelect` with `timeFormat:"iso"`. Serialised via `grupet.time.toISO` [C]; ISO time, probably `HH:mm` [I]. |
| `text` | textarea; up to 1000 characters. Either `text` or a reason is required. |
| `lessonId`, `timetableId` | hidden; -1 on a blank form |
| `userId` | hidden; the current user id |
| `createDate`, `lastUpdate` | hidden; 0 for new. Optimistic locking on edit [I]. |

**Submit** [C, `FormAdapter._determineContent` / `onSubmit`].
- `POST` to the form `action` (`/WebUntis/classregeventdlg.do?ttid=<periodId>` or `?selId=<eventId>`).
- Body: the form values plus `{<command>: "<command>"}`, sent by dojo xhr as form-encoded data with the `X-CSRF-TOKEN` header (`grupet/framework/Request`).
- Command names used across the grupet forms: `insertnew`, `change`, `delete`, `recover`, `_cancel`.
- `ClassregEventForm.validateForm` checks `"delete"==this.buttonName` (confirm `IDS_SHOULD_DELETE_CB_EV`). So **delete = `delete=delete`** [C].
- Create and save is `change` or `insertnew` [I]. The student view renders no save button, so the exact command for this form was not seen.
- The response is JSON `{success:true, onSuccessReloadContent|onSuccessCall|…}`, or `{failure:true, messageId}` / `{errors:[…]}` for validation, or HTML (`grupet/commands/handleResponse`).

**Confidence:**
- High: URL, parameters, field names and the delete command.
- Medium: the save command name and the date/time wire formats.
- The mobile `submitClassRegEvents` stays the better-specified path. Use this one only as a fallback.

**Read side** [S]: `GET /WebUntis/api/classreg/classregevents?startDate=<yyyymmdd>&endDate=<yyyymmdd>&studentId=<id>` → `{data:{rows:[{id, elementName, subjectName, creatorName, createDate, createTime, eventReasonName, categoryName, text, elemType:"STUDENT", confirmedByUserName, confirmedByDateTime, canConfirm}]}}`. Without `studentId` it returns HTTP 500.

---

## 3. "Absences checked" tick, `classregpage.do` (§9 item 3)

- `GET /WebUntis/classregpage.do` without parameters → 500 `Required request parameter 'ttid' …`. With `?ttid=<periodId>` → **403 "no right"** for a student [S]. The page HTML (and so the tick form) is teacher-only; it could not be fetched.
- `absencedlg.do` answers 500 (generic error) without the right parameters. `ttid` and `selId` alone are not enough; the required parameter name is unknown.
- `grupet/widget/classreg/AbsenceForm.js` [C] gives these commands: `delete`, `deleteinterrupt` and `separate` (confirm `LBL_CONFIRM_SEPARATE_ABSENCE`). Successful responses carry `_data.modifiedAbsences`, `_data.removedAbsenceIds` and `_data.notifications`. The `viewModel` has `absence{id, absenceReason{id}}` and `students`.
- **Still unknown:** the tick form post itself. A teacher account or a browser HAR is still needed.

## 4. Class services (Klassendienste) assignment (§9 item 9, WEB-API §7.5): **API found** [C]

`jsonStudentDutyService` is listed with `methods: []` both anonymously and for the student. The module `grupet/widget/app/studentdutymatrix/StudentDutyService.js` shows that it has real methods. The empty list is evidently filtered by the user's rights, so a teacher with the right should see them [I].

| Method | Params (positional) | Use |
|---|---|---|
| `getStudentDutyOptions()` | none | → `{klasseOptions:[{id,label,canWrite}], dutyOptions:[{id,label}], selectedKlasse, selectedDuty, dateRangeEditorConfig:{selectedDateRange, dateRangeOptions, allowSingleDate, restrictToSchoolyear}}` |
| `getStudentDutySchedulerData(klasseId, dutyId)` | 2 ints | → `{klasseName, dutyName, matrix, config, scheduleTypeOptions, scheduleOrderOptions, studentOptions}` |
| `scheduleStudentDuties(matrix, config)` | matrix + `{dateRange:{startDate,endDate}, numberOfStudents, numberOfWeeks (1–4), scheduleType, scheduleOrder, startStudentId, ignoredStudentIds:[…], considerNumberOfWorkdays}` | Automatic plan; → `{matrix}`. Not saved until `saveStudentDuties` is called [I]. |
| `saveStudentDuties(matrix)` | the matrix object, modified | Save. `canWrite` on the class gates it. |

- Matrix shape (generic `grupet/widget/app/matrix/MatrixViewModel`): `{rows:[{id, active, relations:[columnId…], possibilities:[…], dateRanges:[{studentGroupId,…}], details}], columns:[{id, active, visible}]}`.
- A relation means "this student has the duty in this column (period or date)" [I from the code].
- Routes: `#studentduty` / `classserviceslist?klasseId=`. Report: `reports.do?name=ClassServices&rpt_sd=&rpt_ed=&klasseId=&roleId=`.

**Seating plans:** still no JSON API. `seatingplandlg.do` is server-rendered and answers 403 "no right" for a student. `SeatingPlanView` is a plain `ServerRenderedView`, and no seating-plan widget module was found.

## 5. Student-to-period assignment (`studentAssignments`, §9 item 6 / WEB-API §16) [C]

`grupet/service/StudentgroupService` together with `studentlessonperiodmatrix/StudentLessonPeriodMatrixPage.js`:
- `jsonStudentgroupService.getStudentLessonPeriodMatrix(lessonId)` → `{lessonKlassen, lessonTeachers, lessonSubject, allKlassen, allStudents:[{id, klasse, attendedPeriods:[yyyymmdd…], details:[{type:"gender", id:1 female / 2 male}]}], lessonPeriods:[{date,…}], mainStudentgroupId, startDate, endDate}`.
- `jsonStudentgroupService.submitStudentLessonPeriodData({mainStudentgroupId, lessonId, students:[{id, attendedPeriods:[…]}], startDate, endDate})`. Only the students of the selected classes are sent.
- `jsonStudentLessonMatrixService.getFilter()`, `.load(classIds[], studentIds[], subjectIds[])` and `.save(matrixData)` handle the student-to-lesson assignment matrix.

Still unknown: the `assignmentType` enum of the mobile `studentAssignments`. It is not in the web code.

## 6. Other server-rendered dialogs: parameter names [S]

| URL | Required params | Student result |
|---|---|---|
| `homeworkdlg.do` | `lsid`, `startdate` (+ optional `id`) | 200, read-only form |
| `classregeventdlg.do` | `ttid` (new) / `selId` (existing) | 200 / 403 |
| `lessontopicdlg.do` | `lsid`, `selId` (= periodId) | 200, `isEditable:false`. Fields: `topic`, `lastUpdate`, `keepOpen`, `driveFileIds`/`driveIds`/`driveFileNames`/`driveFileDownloadUrls` (repeated), plus teacher-only `remark` and `sequenceNo` (`LessonTopicForm`) |
| `multiplemarkentrydlg.do` | `lsId` | 200 (teacher dialog for entering marks; fields `examType`, `examTypeMarkSchema`, `remark`, mark schema data). |
| `gradedlg.do` | unknown (generic 500) | `GradeForm`: commands `change` (with `{mark, text}`), `delete`, `recover`; fields `grade`, `text`, `examType`, `examTypeMarkSchema`, `deleted` |
| `examwizdlg.do` | none | 200. Fields: `exam.examType`, `exam.date`, `exam.startTime`, `exam.endTime`, `_page`, `goBackTo`; props `editableExamTypeIds` |
| `examassessmentdlg.do` | `selId` | 500 with a period id |
| `absenceintdlg.do` | `intAbsenceId` | – |
| `classroleautodlg.do` | `klasseId` | – |
| `excusedlg.do`, `periodexcusedlg.do`, `exemptiondlg.do`, `seatingplandlg.do`, `classregeventlist.do` | – | 403 |

## 7. Read-only REST shapes relevant to teachers [S]

- **`GET /api/rest/view/v1/app/data`**: `permissions` entries are `NAME:CRUD:<elementType>:<scope>`, with **scope `ALL` or `ASSIGNED`**. The 4th segment is not just an optional `ALL` as WEB-API §0.3 says. Student example: `HOMEWORK:R:0:ALL`, `CLASSEVENT:R:0:ASSIGNED`, `TT_VIEW:R:5:ASSIGNED`, `CLASSREGQUERY:R:0:ALL`.
  - Also present: `user.permissions.views[]` (UI view keys such as `STUDENT_HOMEWORK`, `STUDENT_CLASSREG_ENTRIES`, `TIMETABLE_NEW_TEACHERS`) and `user.roles[]` (`STUDENT`).
  - Other top-level keys: `user.students`, `settings[]` as `"key:value"` strings, `tenant{id,name,displayName,wuHostName}`, `oneDriveData`, `holidays`, `isPlayground`, `ui2020`, `pollingJobs`, `licenceExpiresAt`, `isSupportAccessOpen`.
- **`GET /api/rest/view/v2/calendar-entry/detail?elementType=5&elementId=<id>&startDateTime=&endDateTime=&homeworkOption=DUE`** returns `calendarEntries[]` with:
  - `id`, `previousId`, `nextId`, `lesson{lessonId, lessonNumber}`, `mainStudentGroup{id,name}`, `subType{id, displayName, displayInPeriodDetails}`, `type` (`NORMAL_TEACHING_PERIOD`), `status`, `permissions:["READ_HOMEWORK"]` for a student, `klasses`, `teachers` (with `status` and `imageUrl`), `rooms` (with `status`), `subject`, `resources`, `homeworks`, `exam`, `booking`, `absenceReasonId`, `lessonInfo`, `substText`, `videoCall`, `integrationsSection`, `originalCalendarEntry`, `color`.
  - **Teacher-side fields that exist but are empty or null for a student:** `notesStaff`, `notesStaffFiles`, `notesAll`, `notesAllFiles`, `teachingContent`, `teachingContentFiles`, `students: []`, and `singleEntries[]{id, previousId, nextId, startDateTime, endDateTime, createdAt, lastUpdate, permissions, teachingContent, teachingContentFiles, integrationsSection}`.
  - **`/api/rest/view/v1/calendar-entry/detail` is retired:** HTTP 404 `"API version v1 is no longer supported. Please use /api/rest/view/v2/calendar-entry/detail"`.
- **`GET /api/rest/view/v1/classreg/lesson-topics/meta`** → `{teachingMethods:[{id,name}], blockTopicAllowed, futureTopicAllowed, oneDriveAllowed}`. `blockTopicAllowed` is new.
- **`GET /api/rest/view/v1/classreg/lesson-topics/period/<periodId>?nearbyCount=-5&exceptThis=false`** → `periodTopics[]{period{id, lsId, hr, dtRange, subject{el}, classes[{el}], teachers[{el, orgEl}], rooms[{el, orgEl}]}, topic, canSave, backColor, blockRange}`. `lsId`, `hr` and `orgEl` are new.
- **`GET /api/rest/view/v1/classreg/absences/meta`** (works for a student) → `{canEditReason, classes[{id,name}], defaultReasonId, defaultExcuseStatusId, reasons[{id,name,automaticNotificationEnabled}], excuseStatuses[{id,name,type}], assignmentGroups[], filterIsActiveForMissingAbsenceParentNotification}`.
- **Legacy `GET /api/classreg/absences/meta`** → `{data:{excuseStatuses[{id(string),label}], absenceReasons, canExcuse, canReportAbsence, canDelete, defaultAbsenceReason, excuseGroupForStudents, isAbsenceReasonAndTextHidden, canAbsenceReasonChange, defaultDate, defaultStartTime, defaultEndTime}}`.
- **403 for a student** (teacher-only, confirmed to exist): `v1/classreg/open-periods/meta`, `v2/classreg-overview/meta`, `v1/classreg/homework/meta`, `v1/exams/wizard-for-period`, `v1/teacher-absences/form`, `v1/calendar-entry/types`, `v4/calendar-entry/new/homework/form?periodId=` (v1 of the last one answers 500). `GET /api/classreg/lessontopic?periodId=` answered 500 for a student.

## 8. Gap-by-gap status

| Gap (GAPS §9 / WEB-API) | Status after this pass |
|---|---|
| 1–2: live delete via `ttId:0`, `submittedHomeWorkId` on delete | Unchanged; needs a teacher account (writes). |
| 3: absences-checked tick | Unchanged. `classregpage.do?ttid=` is teacher-only (403). |
| **4: `jsonHomeworkService` params** | **Resolved** (§1): `save({id,lessonId,date,dueDate,homework,remark,attachments,completed})` → `{homework:{id,…}}`; `deleteHomework(id)`. |
| **5: web remark CRUD** | **Mostly resolved** (§2): form post to `classregeventdlg.do?ttid=` / `?selId=`; `delete=delete`; save command `change`/`insertnew` [I]. |
| 6: `studentAssignments` enum | The web equivalent was found (§5); the enum is still unknown. |
| 7–8: partial-period absences, `clientTime` drift | Unchanged. |
| **9: seating plan / class-service writes** | **Class services: JSON-RPC API found** (§4). Seating: still server-rendered only. |
| 10: erased REST bodies | Unchanged; no new web callers. |
| WEB-API "Still unknown": attendance JSON | Unchanged: the web uses `absencedlg.do`/`classregpage.do` forms (§3). |

