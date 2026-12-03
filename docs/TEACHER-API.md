# WebUntis API surface for teacher accounts: reference for a Stundo teacher UI

Research date: 2026-12-03. This was static research only. No request was sent to any WebUntis server.

## 0. How to read this document

### Confidence levels

| Tag | Meaning |
|---|---|
| **[C] confirmed in code** | An open-source client calls it against live servers, or a published live capture shows request and response. Shapes are trustworthy. |
| **[S] seen in decompiled app** | Untis Mobile 6.2.3 (Android, Sept 2025 build) has the method name, DTO class and field names. The request field names are reliable, because the DTOs are plain Gson/Jackson objects with public fields and no renaming. Nobody has published a live response, so response nesting and enum values are reliable but example values are invented. |
| **[I] inferred** | Guessed from naming, from neighbouring calls, or from web UI behaviour. Verify before use. |

### Sources (short names used below)

| Short name | What | Where |
|---|---|---|
| **UM-6.2.3** | Decompiled Untis Mobile Android 6.2.3 (versionCode 1889, manifest package `com.grupet.web.app`), smali. I read only the class and field names, plus the strings in `com/untis/mobile/api/**`, `…/calendar/network/**`, `…/messages/**`, `…/studentabsenceadministration/**`, `…/substitutionplanning/**`, `com/untis/wu/rest/**`. I ran nothing from it. I did not download an APK: this public repo already holds the apktool output. | github.com/JeffScripter/UntisDecompiledSept2025 (e.g. `Sept2025Build/smali_classes3/com/untis/mobile/api/JsonRpcRequestBuilder.smali`, `…/api/dto/*.smali`) |
| **BetterUntis** | Kotlin client: absence check UI, lesson topic, `getPeriodData2017` | github.com/SapuSeven/BetterUntis, `api/src/main/kotlin/com/sapuseven/untis/api/client/TimetableApi.kt`, `…/model/**`, `app/…/ui/pages/timetable/details/AbsenceCheck.kt` (commit 250d629, 2026-04-20) |
| **classi** | Flutter teacher app ("Classi"). Imports class lists, topics and attendance through `getPeriodData2017`. | github.com/openpatch/classi `lib/features/webuntis/webuntis_api.dart`, `webuntis_models.dart` (5fe0a07, 2026-12-01) |
| **mathlab** | A teacher's Node tool and Supabase function that write the Lehrstoff and tick "Anwesenheit kontrolliert" on a live school (`ibb-ggmbh`). Behaviour was measured and is dated in the comments. | github.com/malvers/mathlab `tools/webuntis.js`, `supabase/functions/webuntis/index.ts` |
| **EigenPlan** | HTTP Toolkit captures of app 6.7.0 against WU 2027.0.2, **including a teacher account** (`wolfsburger-oberschule`) | github.com/Lasslos/EigenPlan `docs/api/captures/**`, `docs/api/spec/{openapi.yaml,NOTES.md}` |
| **bbu** | better-betteruntis API notes (format table, error codes, parent absence REST) | github.com/Brandart1/better-betteruntis `docs/API.md` |
| **python-webuntis** | Public JSON-RPC (`jsonrpc.do`) wrapper | github.com/python-webuntis/python-webuntis `webuntis/session.py`, `objects.py` |
| **npm webuntis** | SchoolUtils/WebUntis (student-centric; covers the login, cookie and bearer mechanics) | github.com/SchoolUtils/WebUntis `src/base.ts` |
| **Untis partner API** | `/WebUntis/api/rest/extern/v1/...` (lessons with students, class register absences). Only integration partners with client credentials can use it, so it is not usable from a user login. Mentioned for completeness only. | help.untis.at/hc/de/articles/4886785534354 |

I looked for the official "WebUntis JSON-RPC API" PDF. It is not publicly downloadable: the help-center attachment returns 404 and wrapper authors say Untis hands it out only on request. Its methods are covered here through python-webuntis and the npm module.

### The three transports (all relative to `https://<server>`)

1. **Mobile JSON-RPC**: `POST /WebUntis/jsonrpc_intern.do?school=<login>[&m=<method>&v=a6.7.0]`. The body is `{"id":"…","jsonrpc":"2.0","method":"…","params":[{ …, "auth":{"user":"<username>","otp":<TOTP int>,"clientTime":<ms>} }]}`. The params object always sits inside a one-element list. Each call authenticates itself with the app shared secret (TOTP, 30 s step, HMAC-SHA1). The server rejects a drifting `clientTime` with `-8524` and reports `error.data.serverTime`. mathlab uses that value to measure the offset. **All teacher writes to the class register in this protocol live here.** Stundo already does the OTP auth for `getUserData2017` in `qr.rs`.
2. **WebUntis REST (bearer)**: `/WebUntis/api/rest/view/...`, with the JWT from `GET /WebUntis/api/token/new` (cookie session) or from JSON-RPC `getAuthToken`. Untis Mobile builds these URLs as `<school>/WebUntis/api/rest/` + `view/v…/…` (`Profile.getWuRestApiUrl`). This is where the new calendar-entry edit API, messages, student absence administration and teacher absences live.
3. **Classic cookie endpoints**: `/WebUntis/api/...` (no `rest`), `{"data":…}` envelope, JSESSIONID plus the `schoolname` cookie. Some writes also need the CSRF header from `/WebUntis/api/app/config` (`csrfHeader`/`csrfToken`, see bbu). There are also legacy `*.do` form posts such as `classregpage.do`.

There is also a fourth, separate host for substitution planning: `<scheme>://substitution<domain-suffix>/api/v2/...` (UM-6.2.3 `utils/H$a`: `"://substitution"` plus the school domain suffix; `Profile.getSpUrl` appends `/api/`) [S/I].

### Date and time formats (mobile JSON-RPC) [C, bbu and BetterUntis serializers]

| Kind | Format | Example |
|---|---|---|
| Date | `yyyy-MM-dd` | `2026-12-03` |
| DateTime (responses) | `yyyy-MM-dd'T'HH:mm[:ss][Z]`, **school-local time** even when it carries `Z` | `2026-12-03T08:00Z` |
| DateTime (absence create/edit requests) | `yyyy-MM-dd'T'HH:mm'Z'` (UM `JsonRpcRequestBuilder`) | `2026-12-03T08:00Z` |
| Time | `'T'HH:mm` | `T08:45` |

The classic cookie endpoints use `yyyymmdd` ints and `hhmm` ints instead, like the ones Stundo already uses.

---

## 1. Already in Stundo vs. new

### Already in Stundo (student/parent oriented; they all work for teacher sessions too, though with different semantics)

| Stundo `Backend` method | Endpoint | Teacher relevance |
|---|---|---|
| `app_data` | `GET /api/rest/view/v1/app/data` (bearer) | `user.roles` contains `TEACHER`, and `user.permissions.views` lists the web views the teacher may open. Use it for feature gating. Teacher capture (`v3/mobile/data`): `role:"TEACHER"`, `permissions:["READ_MESSAGES","CLASS_REGISTER","CHANGE_OWN_PASSWORD"]` [C EigenPlan]. |
| `timegrid` | JSON-RPC (public) `getTimegridUnits` | same |
| `timetable` | `GET /api/rest/view/v1/timetable/entries` (`resourceType=TEACHER&resources=<own id>&timetableType=MY_TIMETABLE`) | **The teacher's own timetable, including substitutions.** Already works because `resolve_element` uses `person_type`; teacher = 2. |
| `lesson_detail` | `GET /api/rest/view/v2/calendar-entry/detail` | For teachers the response also carries `permissions`, `students`, `notesStaff`, `teachingContentFiles`, `blockPeriods`, `absenceReasonId` and more (see §3.1). Stundo's `CalendarEntry` ignores these today. |
| `homework` | `GET /api/homeworks/lessons` | Teachers get the homework of their own lessons [I]. |
| `exams` | `GET /api/exams` | Stundo sends `klasseId=<own class>`. A teacher has `klasse_id` 0, so this call needs a teacher variant (§7). |
| `absences` | `GET /api/classreg/absences/students?studentId=` | Student-scoped. Class teachers need the class-wide version (§4.6). |
| `classreg_events` | `GET /api/classreg/classregevents?studentId=` | Student-scoped. |
| `class_services` | `GET /api/classreg/classservices?studentId=` | Student-scoped. |
| `grades` | `GET /api/classreg/grade/gradeList?personId=` | Student-scoped. No teacher gradebook API is known (§10). |
| `news` | `GET /api/public/news/newsWidgetData` | same |
| `inbox`, `message`, `download` | `GET /api/rest/view/v1/messages[/{id}]`, attachments | same; teachers can also **send** (§9) |
| `timetable_elements` | `GET /api/rest/view/v1/timetable/{menu,filter}` | Teachers usually see all classes, teachers and rooms. |
| `office_hours` | `GET /api/public/officehours/{settings,hours}` | same |
| `lesson_topics` | `GET /api/rest/view/v1/classreg/lesson-topics/period/{id}?nearbyCount=` and `GET /api/rest/view/v1/calendar-entry/{id}/recent-teaching-contents?cnt=` | Read only. The teacher writes Lehrstoff elsewhere (§3). |
| `free_rooms` | `GET /api/rest/view/v2/timetable/availableRooms` | Useful for room changes (§8.3). |
| login | public `authenticate`; `getUserData2017` (OTP) via `jsonrpc_intern.do` in `qr.rs` | A teacher needs the **app shared secret** for every mobile write. Password logins can obtain it once through `getAppSharedSecret` (§2.1). |

### New (none of this exists in Stundo)

| Area | Call(s) | Transport | Conf. |
|---|---|---|---|
| Session and master data for teachers | `getAppSharedSecret`, `getUserData2017` (masterData with absence reasons, excuse statuses, event reasons, duties, teaching methods; `settings`; `rights`), `getAuthToken` | mobile RPC | C |
| Lesson register snapshot (students, absences, topic, homework, events, seating plan, rights) | `getPeriodData2017` | mobile RPC | C |
| Lehrstoff write | `submitLessonTopic`; `PATCH view/v1/calendar-entry/{id}[/block]` | mobile RPC / REST | C / S |
| Lehrstoff read (single) | `GET /api/classreg/lessontopic?periodId=` | cookie | C |
| Lehrstoff suggestions | `getLessonTopic2017` | mobile RPC | S (C that it returns suggestions only) |
| Attendance | `createImmediateAbsence2017`, `createImmediateLateness2017`, `createAbsences2017`, `editAbsence2017`, `deleteAbsence2017`, `submitAbsences` (legacy), `submitAbsencesChecked2017`, `classregpage.do` tick, `POST view/v1/classreg/open-periods` | RPC / REST / form | C/S |
| Excuses | `submitExcuse2017`; SAA REST `view/v{1,3,4}/classreg/absences…` | RPC / REST | S |
| Class register for a class (class teacher) | `getClassregData2017` | mobile RPC | S |
| Klassenbucheinträge write | `submitClassRegEvents` | mobile RPC | S |
| Homework write | `submitHomeWork` | mobile RPC | S |
| Lesson info and notes | `submitPeriodInfo2017`; `PATCH calendar-entry` (`notesAll`, `notesStaff`) | RPC / REST | S |
| Cancel, room and teacher change | `getRoomChangeData2017`/`submitRoomChange2017`; `GET view/v1/calendar-entry/rooms/form`; `PATCH calendar-entry` (`isCancelled`, `rooms`, `teachers`) | RPC / REST | S |
| Substitution planning (ask-teacher requests, own absence) | substitution host `v2/view/ask-teacher-requests-view`, `v2/periods/{id}/changes/ask-teacher/teacher/{accept,decline}`; `view/v1/teacher-absences[/form,/{id}]` | REST | S |
| Messages: send, reply, drafts, recipients, read receipts | `view/v{1,2}/messages/**` | REST | S (+ C for inbox and status from EigenPlan) |
| Office-hour registrations, parents' day | `getOfficeHourRegistrations2017`, `submit…`/`delete…`, `getPDayAppointments` | mobile RPC | S |
| Substitutions (public API, needs rights) | `getSubstitutions`, `getClassregEvents`, `getTimetableWithAbsences`, `getStudents`, `getExams` | public RPC | C (python-webuntis) |

---

## 2. Session, role detection, master data

### 2.1 `getAppSharedSecret` (mobile RPC) [C BetterUntis, classi, bbu]

Gets the long-lived TOTP secret, so the app can store the secret and drop the password. It sends no `auth` object.

```json
{"id":"stundo","jsonrpc":"2.0","method":"getAppSharedSecret",
 "params":[{"userName":"MUE","password":"…","token":null}]}
```
Response: `{"result":"ABCDEFGHIJKLMNOP"}` (a plain string). `-8519` means 2FA is required: retry with `token` = the 2FA code. UM DTO: `GetAppSharedSecretRequest{password,token,userName}`.

### 2.2 `getUserData2017` (mobile RPC) [C EigenPlan teacher capture; S UM]

Request: `{elementId:0, elementType?, deviceOs:"AND"|"IOS"|"WIN", deviceOsVersion:"", currentFcmToken?, oldFcmToken?, imei?, auth}`.

The response for a **teacher** is a real capture, abridged:
```json
{"result":{
 "masterData":{"timeStamp":1786797145149,
   "absenceReasons":[{"id":35,"name":"krank","longName":"Krankmeldung durch Eltern","active":true,"automaticNotificationEnabled":false}],
   "excuseStatuses":[{"id":1,"name":"entsch.","longName":"entschuldigt","excused":true,"active":true},
                     {"id":2,"name":"nicht entsch.","longName":"nicht entschuldigt","excused":false,"active":true}],
   "eventReasons":[{"id":65,"name":"anderer Verstoß","longName":"anderer Verstoß","elementType":"STUDENT","groupId":4,"active":true}],
   "eventReasonGroups":[{"id":2,"name":"SV","longName":"Sozialverhalten","active":true}],
   "duties":[{"id":1,"name":"Ordner","longName":"Klassenordner","type":"STEWARD"},{"id":2,"name":"KS","longName":"Klassensprecher","type":"PREFECT"}],
   "teachingMethods":[], "klassen":[…], "rooms":[…], "subjects":[…], "teachers":[…],
   "departments":[…], "holidays":[…], "schoolyears":[…],
   "timeGrid":{"days":[{"day":"MON","units":[{"label":"1","startTime":"T07:55","endTime":"T08:40"}]}]}},
 "userData":{"elemType":"TEACHER","elemId":134,"displayName":"ML","schoolName":"Wolfsburger Oberschule",
   "departmentId":1,"children":[],"klassenIds":[1139],"rights":["CLASSREGISTER","R_MY_ABSENCES"]},
 "settings":{"showAbsenceReason":true,"showAbsenceText":true,"absenceCheckRequired":true,
   "defaultAbsenceReasonId":47,"defaultLatenessReasonId":45,"defaultAbsenceEndTime":"CUSTOM",
   "customAbsenceEndTime":"T15:50","showCalendarDetails":false,"defaultAbsenceExcuseStatusId":4}}}
```

Notes:
- `userData.klassenIds` for a teacher = **the classes they lead** (Klassenvorstand) [I, strongly suggested: a teacher with one class id].
- `rights` (enum `UMRight`): `CLASSREGISTER, R_MY_ABSENCES, R_OFFICEHOURS, W_OWN_ABSENCE, W_OWN_ABSENCEREASON, R_EXCUSE, W_EXCUSE, R_PARENTSDAY` (+ `MESSENGER` in BetterUntis). `CLASSREGISTER` gates the whole class register UI.
- `settings` drives the attendance UI: the default reason for absent and for late, the default end of an absence (`END_OF_PERIOD|END_OF_DAY|CUSTOM` + `customAbsenceEndTime`), whether reason and text fields are shown, and whether the "absences checked" tick is required (`absenceCheckRequired`).
- `masterData` is incremental. Send `masterDataTimestamp` in `getTimetable2017` to receive deltas (bbu rule 4).
- Teachers in master data: `{id,name,firstName,lastName,departmentIds,foreColor,backColor,entryDate,exitDate,active,displayAllowed}`. **Do not drop inactive ones**; `active` defaults to false (bbu).

### 2.3 Role detection in Stundo

`Session.person_type == 2` (public `authenticate`), `userData.elemType == "TEACHER"` (mobile), or `app/data user.roles ∋ "TEACHER"`. The REST role enum (`WuCurrentUserDtoRolesEnum`, UM): `ADMIN, DIRECTORATE, KLASSE, OTHER, PARENT, STAFF, STUDENT, TEACHER, UNTIS`.

### 2.4 `getAuthToken` (mobile RPC) [C]
`{auth}` → `{"token":"<JWT>"}`. The JWT works for `/api/rest/view/**`. Stundo gets its JWT from `/api/token/new` with the cookie session, which works equally well.

---

## 3. Lesson detail, Lehrstoff (teaching content), lesson info

### 3.1 Read: `GET /WebUntis/api/rest/view/v2/calendar-entry/detail` (bearer) [C for students (Stundo); S for the teacher fields]

Query: `elementType, elementId, startDateTime, endDateTime[, homeworkOption]`. There is also `GET view/v2/calendar-entry/{id}/detail` [S].

UM-6.2.3 `CalendarPeriod` lists these JSON keys: `id, startDateTime, endDateTime, type, status, color, subject, teachers[{id,shortName,longName,displayName,status}], rooms[...status], klasses, students[{id,displayName}], mainStudentGroup{id,name}, resources, lesson{lessonId,lessonNumber}, lessonInfo, substText, notesAll, notesAllFiles, notesStaff, notesStaffFiles, teachingContent, teachingContentFiles, homeworks[{id,text,remark,dateTime,dueDateTime,completed,attachments}], exam{id,name,description}, booking{id,bookingText}, videoCall{isActive,videoCallUrl}, originalCalendarEntry{originalCalendarEntryId,calculatedTitle}, subType{id,displayName,displayInPeriodDetails}, singleEntries, blockPeriods[{id,startDateTime,endDateTime,permissions,teachingContent,teachingContentFiles}], absenceReasonId, integrationsSection, permissions[...]`.

`permissions` (enum `CalendarPeriodPermission`, wire values): `ACCESS_CLASS_REGISTER, ACCESS_STUDENT_ASSIGN, ACCESS_STUDENT_PERIOD_ASSIGNMENT, CANCEL, CREATE_EXAM, CUSTOM_DELETE_CLASS_REGISTER_ENTRIES, EDIT_EXAM, EDIT_RESOURCE, EDIT_ROOM, EDIT_TEACHERS, MOVE, READ_CLASSREGEVENT, READ_HOMEWORK, READ_STUD_ABSENCE, RECOVER, WRITE_CLASS_REGISTER_ENTRIES, WRITE_HOMEWORK, WRITE_NOTES_ALL, WRITE_NOTES_STAFF, WRITE_STUD_ABSENCE, WRITE_TEACHING_CONTENT, WRITE_VIDEO_CALL` [S].
`status`: `TAKING_PLACE, CANCELLED, MOVED, SUBSTITUTION, MAYBE`. `type`: `NORMAL_TEACHING_PERIOD, ADDITIONAL_PERIOD, BREAK_SUPERVISION, STAND_BY_PERIOD, OFFICE_HOUR, EXAM, EVENT, MEETING, CUSTOM`. Teacher and room `status`: `REGULAR, SUBSTITUTION, REMOVED` [S].

Teacher example [S fields, values invented]:
```json
{"calendarEntries":[{"id":6503426,"startDateTime":"2026-12-03T08:00","endDateTime":"2026-12-03T08:45",
 "type":"NORMAL_TEACHING_PERIOD","status":"TAKING_PLACE",
 "subject":{"id":12,"shortName":"M","longName":"Mathematik","displayName":"M"},
 "klasses":[{"id":501,"shortName":"10b","longName":"10b","displayName":"10b"}],
 "students":[{"id":1001,"displayName":"Beispiel Alex"}],
 "teachingContent":"Lineare Funktionen – Steigung","notesAll":null,"notesStaff":"Beamer defekt",
 "homeworks":[], "permissions":["ACCESS_CLASS_REGISTER","WRITE_TEACHING_CONTENT","WRITE_HOMEWORK","WRITE_STUD_ABSENCE","WRITE_NOTES_ALL","WRITE_NOTES_STAFF"],
 "blockPeriods":[{"id":6503426,"startDateTime":"2026-12-03T08:00","endDateTime":"2026-12-03T08:45","permissions":["WRITE_TEACHING_CONTENT"],"teachingContent":"Lineare Funktionen – Steigung","teachingContentFiles":[]}]}]}
```
This is the **REST-only path to a lesson's student list**: names and ids, with no birth dates. That matters for GDPR (see §4.1). Whether `students` gets filled for teachers is unverified [S/I].

### 3.2 Write (REST, new app): `PATCH /WebUntis/api/rest/view/v1/calendar-entry/{id}` and `PATCH …/{id}/block` (bearer) [S]

UM-6.2.3 `calendar/network/a.smali`. Retrofit `@PATCH` takes a `CalendarPeriodUpdate` body and returns a `CalendarPeriod`. `/block` applies the change to the whole double or block lesson. Each field is optional and uses a `{"value":…}` wrapper (Gson `@SerializedName`):

```json
{"teachingContent":{"value":"Lineare Funktionen – Steigung"},
 "teachingContentFiles":[{"value":{"storageId":"…","name":"AB1.pdf","downloadUrl":"…"}}],
 "notesAll":{"value":"Bitte Taschenrechner mitbringen"},
 "notesAllFiles":[],
 "notesStaff":{"value":"Beamer defekt"},
 "notesStaffFiles":[],
 "isCancelled":{"value":"CANCEL"},          // or "UNCANCEL"
 "rooms":{"value":[304]},                   // room ids
 "teachers":[{"value":101}],
 "videoCall":{"value":{"isActive":true,"videoCallUrl":"https://…"}}}
```
Rights: `WRITE_TEACHING_CONTENT`, `WRITE_NOTES_ALL`, `WRITE_NOTES_STAFF`, `CANCEL`, `EDIT_ROOM`, `EDIT_TEACHERS`, `WRITE_VIDEO_CALL` in the entry's `permissions`. `isCancelled` has a custom Gson adapter (`n4/a`), so it may actually be serialized as a bare string [I]. File uploads need the storage service (`getDriveCredentials` / storage URLs), which I did not research.

Related: `GET view/v1/calendar-entry/rooms/form?startDateTime=&endDateTime=` → `{rooms[{id,shortName,longName,displayName,capacity,status,availability:"BOOKABLE|RESERVABLE|NONE",building,department,roomType}],buildings,departments,roomTypes}` [S].

### 3.3 Write (mobile RPC, legacy, proven): `submitLessonTopic` [C BetterUntis, mathlab live]

```json
{"jsonrpc":"2.0","id":"stundo","method":"submitLessonTopic",
 "params":[{"ttId":6503426,"lessonTopic":"Lineare Funktionen – Steigung","auth":{…}}]}
```
→ `{"result":{"success":true}}`.
Gotchas measured by mathlab (Sept 2026):
- The key is `ttId`. `periodId` gives "period 0 not found".
- `lessonTopic` is a flat string.
- `success` comes back even when the server truncates or drops the text, so read it back.
- Texts longer than about 250 characters get cut.
- In BetterUntis it is marked `@Deprecated` ("legacy").
- Rights: `WRITE_LESSONTOPIC` in the period's `can` list.

### 3.4 Read one topic: `GET /WebUntis/api/classreg/lessontopic?periodId=<ttId>` (cookie) [C mathlab]
- 200 → `{"data":{"lessonTopic":{"id":…,"date":…,"startTime":…,"endTime":…,"subject":…,"teacher":…,"klasse":…,"text":"…"}}}`.
- 500 = no entry yet (not an error). An empty entry gives 200 with `text:""`.
- The response carries no student data.

### 3.5 Suggestions: `getLessonTopic2017` [S; C that it gives suggestions only]
`{periodId, auth}` → `{"previousTopics":[UMLessonTopic…]}`, where `UMLessonTopic = {periodId, text, startDateTime, endDateTime, teachingMethodId, attachments[{id,name,url}]}`. mathlab: "only ever returns the suggestion list, never the stored text". Use it for "repeat last topic" chips.

### 3.6 Lesson info ("Stundeninfo"): `submitPeriodInfo2017` [S]
`{periodId, periodInfo:"…", auth}` → `{success}`. Needs `WRITE_PERIODINFO`. The REST equivalent is `notesAll` in §3.2 [I].

---

## 4. Attendance (Abwesenheiten erfassen)

### 4.1 Lesson register snapshot: `getPeriodData2017` [C BetterUntis, classi, EigenPlan]

The core call for a teacher lesson screen: one request returns students, absences, topic, homework, events, seating plan and rights for one or more periods.
```json
{"jsonrpc":"2.0","id":"stundo","method":"getPeriodData2017",
 "params":[{"ttIds":[6503426,6503427],"auth":{…}}]}
```
Response (shape from UM `UMPeriodData` and BetterUntis; the student capture in EigenPlan has the nulls filled):
```json
{"result":{
 "referencedStudents":[{"id":1001,"firstName":"Alex","lastName":"Beispiel","birthDate":"2010-04-01",
     "klasseId":501,"imageUrl":null,"studentOfAge":false,"medicalCertSince":null}],
 "dataByTTId":{"6503426":{
   "ttId":6503426,"absenceChecked":false,
   "studentIds":[1001,1003,1004],
   "absences":[{"id":9001,"studentId":1003,"klasseId":501,"startDateTime":"2026-12-03T08:00","endDateTime":"2026-12-03T08:45",
       "owner":true,"excused":false,"excuse":null,"absenceReasonId":47,"absenceReason":"krank","text":"",
       "manualNotificationStatus":"NOT_NOTIFIED","autoNotificationStatus":"NO_AUTO_PARENT_NOTIFICATION_AND_NO_ATTEMPT","studentOfAge":false}],
   "classRegEvents":[{"id":77,"eventReasonId":65,"elementId":1004,"elementType":"STUDENT","text":"Handy","dateTime":"2026-12-03T08:20","write":true,"delete":true}],
   "exemptions":[{"id":5,"studentId":1004,"subjectId":20,"startDate":"…","endDate":"…","startTime":"…","endTime":"…","weekDay":"THU","exemptionReason":"Attest","subjectGroup":"","text":""}],
   "prioritizedAttendances":[{"periodId":6503999,"subjectId":30,"studentId":1005,"activityType":"ACTIVITY","startDateTime":"…","endDateTime":"…","teacherIds":[],"klassenIds":[],"roomIds":[]}],
   "studentAssignments":[{"studentId":1006,"assignmentType":"REMOVED"}],
   "text":{"lesson":"","substitution":"","info":"","attachments":[]},
   "topic":{"periodId":6503426,"text":"Lineare Funktionen","startDateTime":"…","endDateTime":"…","teachingMethodId":0,"attachments":[]},
   "homeWorks":[{"id":4001,"lessonId":880,"startDate":"2026-12-03","endDate":"2026-12-05","text":"S. 45/3","remark":null,"completed":false,"attachments":[]}],
   "seatingPlan":{"id":3,"name":"Standard","numberOfColumns":6,"numberOfRows":5,"students":[{"studentId":1001,"colIndex":0,"rowIndex":0}]},
   "classRoles":[{"dutyId":1,"studentId":1001,"klasseId":501,"startDate":"2026-11-30","endDate":"2026-12-04","text":""}],
   "channel":null,
   "can":["READ_STUD_ABSENCE","WRITE_STUD_ABSENCE","READ_LESSONTOPIC","WRITE_LESSONTOPIC","READ_HOMEWORK","WRITE_HOMEWORK",
          "READ_CLASSREGEVENT","WRITE_CLASSREGEVENT","DELETE_CLASSREGEVENT","READ_CLASSROLE","READ_PERIODINFO","WRITE_PERIODINFO","ACTION_CHANGE_ROOM"]}}}}
```
Notes:
- `can` (enum `UMPeriodRight`) is the per-lesson permission set. A student account only gets `READ_HOMEWORK, READ_PERIODINFO` [C EigenPlan].
- `studentAssignments` appears in app 6.7.0 captures, not in 6.2.3 DTOs. classi treats `assignmentType:"REMOVED"` students as not part of the lesson [C classi].
- `prioritizedAttendances` lists students away at a school activity or writing an exam elsewhere (`activityType: ACTIVITY|EXAM`) [C classi].
- Lateness is stored as an absence that starts with the lesson and ends before it does [C classi].
- An absence can span beyond the lesson, so filter by overlap [C classi].
- **Privacy**: `referencedStudents` includes birth dates, even for colleagues' lessons. mathlab dropped the call for that reason. Keep the data in memory only.
- `exemptions` field shape comes from BetterUntis and UM. `weekDay` uses `MON…SUN`.

### 4.2 Mark absent now: `createImmediateAbsence2017` [C BetterUntis UI; S UM]
`{periodId, studentId, startTime:"T08:00", endTime:"T08:45", manualNotificationStatus?:"NOT_NOTIFIED"|"NOTIFIED", auth}` → `{"absences":[UMStudentAbsence…]}`. The server picks the default reason (`settings.defaultAbsenceReasonId`) [I]. Right: `WRITE_STUD_ABSENCE`.

### 4.3 Mark late: `createImmediateLateness2017` [S]
`{periodId, studentId, manualNotificationStatus?, auth}` → `{"absences":[…]}`. It presumably uses `defaultLatenessReasonId` and the time "from lesson start until now" [I].

### 4.4 Full absence create and edit: `createAbsences2017` / `editAbsence2017` [S]
Create (many students at once):
```json
{"periodId":6503426,"studentIds":[1003,1004],
 "startDateTime":"2026-12-03T08:00Z","endDateTime":"2026-12-03T15:50Z",
 "absenceReasonId":47,"text":"","excuseStatusId":0,"excuseText":"",
 "manualNotificationStatus":"NOT_NOTIFIED","strategy":"WRITE","auth":{…}}
```
→ `{"resultPerStudent":{"1003":{"absences":[…],"attendances":[{"studentId":…,"startDateTime":…,"endDateTime":…}],"conflicts":[…],"separateSaveAllowed":true}}}`.
`strategy`: `WRITE` (the default in UM), `COMBINE` (merge with an overlapping absence) or `WRITE_SEPARATE` (save alongside a conflict). On conflicts the UI asks and resends with another strategy. This matches `separateSaveAllowed` [S/I].
Edit: `{absenceId, periodId, startDateTime, endDateTime, absenceReasonId, text, excuseStatusId, excuseText, manualNotificationStatus, strategy}` → `{"result":UMAbsenceResult}`.

### 4.5 Delete: `deleteAbsence2017` [C BetterUntis]
`{absenceId, auth}` → `{"success":true}`. Only absences with `owner:true` are deletable [I].

### 4.6 Legacy bulk write: `submitAbsences` [S]
`{periodId, studentAbsenceCollection:[{studentId, studentPeriodStateCollection:[{id, startDate:"2026-12-03", startTime:"T08:00", endDate, endTime, reasonId, text, manualNotificationStatus, autoNotificationStatus, studentOfAge}]}], auth}` → `{success, absences:[…]}`. This is the full state per student for a period. Prefer §4.2–4.5.

### 4.7 "Absences checked" tick

- **`submitAbsencesChecked2017`** [C BetterUntis; UM DTO `SubmitAbsencesCheckedRequest{ttIds}`]: `{ttIds:[6503426], auth}` → `{}`. BetterUntis sends `periodIds`, but the UM DTO field is **`ttIds`**, which probably explains the next point. **mathlab measured (2026-09-14) that it answered `{}` but changed nothing** on its server. They likely used the BetterUntis key `periodIds`, so retest with `ttIds` [I].
- **Working fallback** [C mathlab, live]: `POST /WebUntis/classregpage.do?ttid=<ttId>` as form `reload=0&ttid=<ttId>&_csrf=<token>&absencechecked=absencechecked`, with headers `X-CSRF-TOKEN`, `X-Requested-With: XMLHttpRequest`. The CSRF token is the `"csrfToken"` value in `GET /WebUntis/embedded.do?isEmbeddedInModal=true`. The response is `{args, method, success, onSuccessCall}`. One POST ticks the whole block.
- **Read open checks** [C mathlab]: `POST /WebUntis/api/rest/view/v1/classreg/open-periods` (bearer) with body `{"teacherId":134,"filter":"ABSENCE_OPEN","dateRange":{"start":"2026-12-01","end":"2026-12-05"}}` → `{"periods":[{"period":{"id":6503426,…},"absCheckNeeded":true,"absChecked":false,…}]}`. Only the `ABSENCE_OPEN` filter is accepted; `ALL`, `ABSENCE_CHECKED`, `LESSONTOPIC_OPEN` and a missing filter all return 400. The list includes lessons that have not started yet. Good for a "Offene Stunden" badge.

### 4.8 Class register for a whole class (class teacher): `getClassregData2017` [S]
`{klasseId:501, startDate:"2026-11-30", endDate:"2026-12-04", auth}` → `{absences:[UMStudentAbsence], classRegEvents:[UMClassRegEvent], referencedStudents:[UMStudent]}`.

### 4.9 Excuses (Entschuldigungen)

- **`submitExcuse2017`** [S]: `{absenceId, excuseStatusId, text, date:"2026-12-03", auth}` → `{absence:UMStudentAbsence, errors:[UMError]}`. Rights: `W_EXCUSE` (user right), class teacher. `UMExcuse = {id, excuseStatusId, text, number, date}`.
- **Student Absence Administration (SAA)**, the class teacher and secretariat screen, REST bearer [S UM `SaaApi`]:
  - `GET  view/v1/classreg/absences/meta` → `{reasons[{id,name,automaticNotificationEnabled}], excuseStatuses[{id,name,type:"EXCUSED|NOT_EXCUSED|OPEN"}], classes[{id,name}], assignmentGroups[{id,name}], defaultReasonId, defaultExcuseStatusId, canEditReason, filterIsActiveForMissingAbsenceParentNotification}`
  - `POST view/v4/classreg/absences` body `{dateRangeType:"DAY|WEEK|MONTH|LAST_WEEK|LAST_14_DAYS|LAST_30_DAYS|SCHOOL_YEAR", dateRange:{start,end}, classId?, studentGroupId?, studentId?, excuseStatusType?, filterForMissingLGNotifications?}` → `{absences:[SaaAbsence], dateRange, dateRangeType}`. Here `SaaAbsence = {id, student{id,name,imageUrl,classes,assignmentGroups,studentOfAge,medicalCertSince}, duration{start,end}, reason{id,name}, text, excuseStatus{id,name,type}, excuseText, excuseStatusEditable, editable, deletable, parentAutoNotificationStatus, parentManualNotificationStatus, studentOfAge}`.
  - `PUT  view/v3/classreg/absences` body `{itemToSave:{id, studentId, duration{start,end}, reasonId, text, excuseStatusId, excuseText, parentManualNotificationStatus, …}, saveStrategy:"ABSENCE_WRITE|ABSENCE_COMBINE|ABSENCE_WRITE_SEPARATE"}` → `{modifiedAbsences, conflicts, attendances, separateSaveAllowed}`
  - `DELETE view/v1/classreg/absences/{absenceId}`
  - The classic cookie variant `GET /api/classreg/absences/meta` and `GET/POST/DELETE /api/classreg/absences/students` was confirmed for parents (bbu). Teachers can presumably use the GET with `klasseId` in the web UI [I].

---

## 5. Klassenbucheinträge (class register events / remarks)

- **Read**: through `getPeriodData2017.classRegEvents` per lesson, or `getClassregData2017` per class (§4.8). Public RPC `getClassregEvents {startDate,endDate[, id,type]}` → `[{studentid, surname, forname, date, subject, reason, text, categoryId}]` [C python-webuntis]. Categories come from `getClassregCategories` / `getClassregCategoryGroups` (public RPC) or from `masterData.eventReasons` / `eventReasonGroups` (mobile).
- **Write**: `submitClassRegEvents` (mobile RPC, legacy) [S]:
```json
{"ttId":6503426,
 "event":{"id":0,"reasonId":65,"element":{"id":1004,"type":5},"date":"2026-12-03","startTime":"T08:20","text":"Handy im Unterricht"},
 "auth":{…}}
```
→ `{success, classRegEvent:{id,eventReasonId,elementId,elementType,text,dateTime,write,delete}}`. `element.type` is numeric (1 = class, 5 = student). `id:0` creates; an existing id presumably edits [I]. Delete is not in the mobile API; it may be an edit or the `CUSTOM_DELETE_CLASS_REGISTER_ENTRIES` REST permission [I]. Rights: `WRITE_CLASSREGEVENT` / `DELETE_CLASSREGEVENT`.
- Only event reasons with `elementType` matching the target (STUDENT/CLASS) and `active:true` should be offered.

## 6. Klassendienste (class services / duties)

Read-only from the mobile API: `getPeriodData2017.classRoles[{dutyId, studentId, klasseId, startDate, endDate, text}]` with `masterData.duties[{id,name,longName,type:"STEWARD|PREFECT|PREFECT_SUBST|CUSTOM"}]` [S/C]. Stundo's `/api/classreg/classservices` takes `studentId`. A class-wide variant (`klasseId`) is plausible [I]. No write API was found.

## 7. Homework and exams

### 7.1 Homework write: `submitHomeWork` (mobile RPC, legacy) [S]
```json
{"ttId":6503426,
 "homeWork":{"id":0,"lessonId":880,"startDate":"2026-12-03","endDate":"2026-12-05","text":"S. 45 Nr. 3","remark":"","completed":false},
 "auth":{…}}
```
→ `{"success":true,"submittedHomeWorkId":4001}`. `lessonId` is the period's `lessonId` (`getTimetable2017` periods) or `lesson.lessonId` (REST). `startDate` is the day it is given, `endDate` the due date. Editing resends with the existing `id` [I]. **No delete method was found** in the mobile API [S]. Right: `WRITE_HOMEWORK`. The REST calendar API (§3.2) has no homework field, so the new app still uses this RPC [S].

### 7.2 Homework read for teachers: `getHomeWork2017 {id,type:"TEACHER",startDate,endDate}` → `{homeWorks:[UMHomeWork], lessonsById:{"880":{id,subjectId,klassenIds,teacherIds}}}` [C BetterUntis for students; S]. Or Stundo's `/api/homeworks/lessons`.

### 7.3 Exams
- Read: `getExams2017 {id, type:"TEACHER", startDate, endDate}` → `{exams:[{id,examType,startDateTime,endDateTime,departmentId,subjectId,klasseIds,roomIds,teacherIds,invigilators[{id,startTime,endTime}],name,text}]}` [C/S]. Public RPC: `getExams {startDate,endDate,examTypeId}` and `getExamTypes` (rights "Stammdaten/Prüfungsart") [C python-webuntis]. Cookie: `GET /api/exams?...&klasseId=-1&teacherId?` [I].
- **Create and edit**: no client API found. Only `CREATE_EXAM` / `EDIT_EXAM` exist as calendar-entry permissions [S], and there is no matching DTO in the mobile app, so the web UI is the only place to do it. **Gap.**

## 8. Timetable, substitutions, room changes, own absence

### 8.1 Own timetable
- REST (Stundo today): `timetable/entries` with `resourceType=TEACHER` and `timetableType=MY_TIMETABLE`.
- Mobile: `getTimetable2017 {id:<elemId>, type:"TEACHER", startDate, endDate, masterDataTimestamp, timetableTimestamp:0, timetableTimestamps:[], auth}` → `{timetable:{displayableStartDate,displayableEndDate,periods:[{id,lessonId,startDateTime,endDateTime,foreColor,backColor,innerForeColor,innerBackColor,text{lesson,substitution,info,attachments},elements[{type,id,orgId}],can[...],is[...],homeWorks,exam,isOnlinePeriod,blockHash}]}, masterData}` [C].
  - `is` ∈ `REGULAR, IRREGULAR, CANCELLED, EXAM, BREAK_SUPERVISION, OFFICE_HOUR, OFFICE_HOUR_REGISTRATION`.
  - `elements[].orgId ≠ id` marks a substituted element.
  - **`can` on each period gives the class register rights without an extra call.** That makes it a cheap way to know which lessons show an "Klassenbuch" button.

### 8.2 Substitutions (Vertretungsplan)
- Public RPC `getSubstitutions {startDate:20261203, endDate:20261203, departmentId:0}` → `[{type:"cancel|subst|add|shift|rmchg", lsid, date, startTime, endTime, kl[], te[{id,name,orgid}], su[], ro[{id,name,orgid}], txt, reschedule{date,startTime,endTime}}]` [C python-webuntis]. Needs the "Vertretungen" read right (typically teachers and admins).
- Teacher-facing substitution planning, on the separate host `https://substitution.<domain>/api/` [S/I]:
  - `GET  v2/view/ask-teacher-requests-view` (headers `Authorization: Bearer <JWT>`, `X-TenantID`) → `{substitutionRequests:[{period:{wuId,startDateTime,endDateTime,unitOfDay,subject{displayName},klassen,rooms,teachers,periodType,isCanceled,isPending,isGlobalSolutionPublished}, periodConflict:{id,originalTeacher,teamTeachers,askTeacherStats{asked,declined},solution,…}, state}]}`. These are the "Kollege fragen" requests sent to this teacher.
  - `POST v2/periods/{periodId}/changes/ask-teacher/teacher/accept` and `…/decline`.
- Own absence reporting, WebUntis REST with `?school=` [S]:
  - `GET  view/v1/teacher-absences/form` → `TeacherAbsenceViewDto{startDateTime,endDateTime,teachers:[TeacherRefDto{id,displayName,imageUrl}],reasons:[{id,displayName}]}`
  - `GET  view/v1/teacher-absences` (list)
  - `POST view/v1/teacher-absences` body `TeacherAbsenceDto{teacherId,startDateTime,endDateTime,reasonId,note}` (+ `id`, `reasonText` in responses)
  - `POST view/v1/teacher-absences/{id}` body `TeacherAbsenceUpdateDto{startDateTime,endDateTime,reasonId,note}` (the obfuscated Retrofit letter maps to POST)
  - `DELETE view/v1/teacher-absences/{id}`
  - Rights: `W_OWN_ABSENCE` / `W_OWN_ABSENCEREASON` from `userData.rights` [I].

### 8.3 Room change
- Mobile: `getRoomChangeData2017 {periodIds:[…]}` → `{availableRoomIds:[…], errors:[UMError]}`; `submitRoomChange2017 {periodIds:[…], orgRoomId, roomId}` → `{periods:[UMPeriod], errors}` [S]. Right: `ACTION_CHANGE_ROOM`.
- REST: `PATCH calendar-entry/{id}` with `rooms` (§3.2) + `rooms/form`. Also `getAvailableRooms2017 {startDateTime,endDateTime}` → `{roomIds}`.

## 9. Messages (Nachrichten)

All bearer REST under `/WebUntis/api/rest/` [S UM `MessagesApi`, `SendMessageApi`, `DraftMessagesApi`; C EigenPlan for inbox, status and permissions captures]:

| Purpose | Method + path | Body / query → response |
|---|---|---|
| Permissions | `GET view/v1/messages/permissions` | → `{recipientOptions:["STUDENTS","PARENTS","STAFF","TEACHER","CUSTOM",…], allowRequestReadConfirmation, canForbidReplies, maxFileCount, maxFileSize, recipientSearchMaxResult, showDraftsTab, showSentTab}` |
| Inbox | `GET view/v1/messages?searchText=` | → `{incomingMessages:[…], readConfirmationMessages:[…]}` (already in Stundo) |
| Unread count | `GET view/v1/messages/status` | → `{unreadMessagesCount}` |
| Sent | `GET view/v1/messages/sent`, `GET view/v1/messages/sent/{id}` | → `{sentMessages:[Message]}` |
| Read receipts | `GET view/v1/messages/sent/{id}/request-confirmation-status` | → `[{recipientId,recipientDisplayName,recipientClassName,confirmationStates:[{userId,userDisplayName,date}]}]` |
| Recipients of an option | `GET view/v1/messages/recipients/{recipientOption}` | → `{sections:[{sectionType,groups:[{groupId,title,subtitle,details,personIds}]}], persons:[{type:"CLASS_TEACHERS|TEACHERS|OTHERS",persons:[Recipient]}]}` |
| Recipient search | `GET view/v1/messages/recipients/{recipientOption}/search?searchText=` | → `{users:[Recipient{id,personId,userId,displayName,className,imageUrl,role,tags}]}` |
| Custom filters | `GET`/`POST view/v2/messages/recipients/{recipientOption}/filter` | POST body `{filters:[{type:"CLASS|DEPARTMENT|ROLE|USER_GROUP|QUICK|DYNAMIC|SELECTED", items:[{name,referenceId}]}], searchText}` → `{users:[…]}` |
| Static persons | `GET view/v1/messages/recipients/static/persons` | → `{teachers:[…], type}` |
| **Send** | `POST view/v2/messages` (multipart, part `request` = JSON) or `POST view/v2/messages/users` for STAFF/TEACHER options | `request` = `{recipientOption:"STUDENTS"/…, recipientPersonIds:[…], recipientGroupIds:[…], recipientUserIds:[…], subject, content, requestConfirmation, forbidReply, copyToStudent, draftMessageId?, attachmentIdsToDelete:[], oneDriveAttachments:[]}` + file parts → `{numberOfRecipients, numberOfCCRecipients}` |
| Reply | `POST view/v2/messages/{id}/reply` (multipart `request` = `{subject,content}`); `GET view/v1/messages/{id}/reply-form` | |
| Drafts | `GET view/v1/messages/drafts[/{id}]`, `POST view/v2/messages/drafts`, `PUT view/v2/messages/drafts/{id}` | |
| Revoke / delete / confirm | `POST view/v1/messages/{id}/revoke`, `DELETE view/v1/messages/{id}`, `POST view/v1/messages/{id}/read-confirmation` | |
| Attachment | `GET view/v1/messages/{id}/attachmentstorageurl` | → `{downloadUrl, additionalHeaders:[{key,value}]}` (Stundo already) |

Message JSON keys: `id, subject, content, contentPreview, sentDateTime, sender{userId,displayName,className,imageUrl}, recipients, recipientGroups, recipientPersons, numberOfRecipients, isMessageRead, isReply, isReplyAllowed, isReportMessage, isRevoked, allowMessageDeletion, hasAttachments, attachments, blobAttachment, storageAttachments, requestConfirmation, requestConfirmationStatus{confirmedRequestCount,totalRequestCount}, replyHistory`.

Legacy messenger: `getUserMessages2017 {}` → `{messages:[{id,subject,body,sender,dateTime,expirationDate,read,receivers}], can:["CREATE","READ","UPDATE","DELETE"]}` [S].

## 10. Grades (Noten / Notenbuch)

**No teacher API was found** in Untis Mobile 6.2.3: no grade DTOs and no grade endpoints. Stundo's `GET /api/classreg/grade/gradeList?personId=` is the student and parent view. The web gradebook endpoints (e.g. something like `/api/classreg/grade/grading/lesson?lessonId=`) are **unknown** [I]. Finding them needs a HAR capture from a teacher's browser session (the "Noten" tab under a lesson). **Biggest gap.**

## 11. Seating plans

Read-only through `getPeriodData2017.seatingPlan` `{id,name,numberOfColumns,numberOfRows,students:[{studentId,colIndex,rowIndex}]}` [C BetterUntis model; S]. No write API was found.

## 12. Office hours (Sprechstunden), parents' day

- `getOfficeHours2017 {klasseId, startDate}` → `{officeHours:[{id,startDateTime,endDateTime,teacherId,imageId,email,phone,displayNameRooms,displayNameTeacher,registrationPossible,registered}]}` [C BetterUntis/bbu].
- `getOfficeHourRegistrations2017 {periodId, teacherId}` → `{teacherText, userText, timeSlots:[{startTime,endTime,state:"FREE|OTHER|SELF"}]}` [S]. On the teacher's side, `teacherText` is their note. Whether a teacher sees *who* registered is unknown [I].
- `submitOfficeHourRegistration2017 {periodId, teacherId, startDateTime, endDateTime, userText, teacherText}`, `deleteOfficeHourRegistration2017 {periodId, teacherId, userText}` → `{errors, timeSlots}` [S] (parent and student side).
- Parents' day: `getPDayAppointments {}` → `{pDay:{id,name,startDateTime,endDateTime}, appointments:[{id,startDateTime,endDateTime,teacherId,roomId,cancelled,studentSubjects:[{studentId,subjectIds}]}]}` [S] (response nesting inferred). Right: `R_PARENTSDAY`.

## 13. Public JSON-RPC (`/WebUntis/jsonrpc.do`, session cookie) calls that need teacher or admin rights [C python-webuntis, npm webuntis]

| Method | Params | Notes |
|---|---|---|
| `getStudents` | `{}` | `[{id,key,name,foreName,longName,gender}]`. Needs the "Schüler" read right. Usually works for teachers and admins, usually fails for students. No class assignment. |
| `getTeachers` | `{}` | needs the right |
| `getSubstitutions` | `{startDate,endDate,departmentId}` | §8.2 |
| `getClassregEvents` | `{startDate,endDate[,element{id,type}]}` | §5 |
| `getClassregCategories`, `getClassregCategoryGroups` | `{}` | remark categories |
| `getTimetableWithAbsences` | `{options:{startDate,endDate}}` | `periodsWithAbsences[{studentId,subjectId,teacherIds,studentGroup,checked,date,startTime,endTime,absenceReason,absentTime,excuseStatus}]`. Admin or class-teacher reporting. |
| `getExams`, `getExamTypes` | §7.3 | |
| `getPersonId` | `{type:2|5, sn, fn, dob}` | search for a teacher or student |
| `getTimetable` (extended) | `{options:{element{id,type},startDate,endDate,showLsText,showInfo,showSubstText,showLsNumber,showStudentgroup,showBooking,klasseFields,…}}` | the teacher timetable as the public API sees it |

mathlab measured that the public API has **no write methods at all**.

## 14. Admin-only and out of scope

- Partner REST API `/WebUntis/api/rest/extern/v1/{lesson,classreg/students/absencetimes,classreg/students/lessonabsences,teachers,…}`: client-credential access for integration partners only. It is the only official way to get "lessons with their students".
- `getColors2017` (school colour scheme), `getAppInfo` → `{wuVersion, mobileApiVersion, wuMobileApiVersion}`, `isPremiumAvailable`, `getDriveCredentials` → `{driveToken}` (OneDrive attachments), `requestPasswordReset`.
- WebSocket `wss://events.<domain>` (`WsTopic`/`WsEventType`): live updates. Not researched.

---

## 15. What a first teacher UI needs (recommended call set)

1. **Login**: obtain the app secret (`getAppSharedSecret` for password logins; QR already has it). Then `getUserData2017` (master data, settings, rights, `klassenIds`). Keep the JWT path as is.
2. **My week**: existing `timetable/entries` (TEACHER, MY_TIMETABLE). Optionally `getTimetable2017` for each period's `can` list. Add an "open attendance checks" badge from `POST view/v1/classreg/open-periods`.
3. **Lesson screen**: `getPeriodData2017 {ttIds:[block ids]}` is the single source for students, absences, topic, homework, events, seating plan and rights.
4. **Attendance**: tap = `createImmediateAbsence2017` (lesson times); long-press = late (`createImmediateLateness2017`); undo = `deleteAbsence2017`; details = `editAbsence2017` / `createAbsences2017` with strategy on conflict; finish = `submitAbsencesChecked2017 {ttIds}`, falling back to the `classregpage.do` tick if open-periods still lists the lesson.
5. **Lehrstoff**: `submitLessonTopic {ttId, lessonTopic}`, then read back (`getPeriodData2017` or `/api/classreg/lessontopic`). Later move to `PATCH calendar-entry/{id}/block` once someone verifies it live. Use `getLessonTopic2017` suggestions.
6. **Homework**: `submitHomeWork {ttId, homeWork{id:0,lessonId,startDate,endDate,text,remark}}`.
7. **Remarks**: `submitClassRegEvents` with `masterData.eventReasons`.

## 16. Biggest gaps and uncertainties

- **Grades entry**: no API known (§10).
- **Exam creation**: no API known; permissions exist (§7.3).
- **Deleting homework and class register events**: no mobile method seen.
- **`submitAbsencesChecked2017`**: reported as a no-op on one server, probably because of the `periodIds`/`ttIds` mix-up. Verify.
- **REST calendar PATCH**: field names come from DTOs. Whether the wrapper `{value:…}` and the `isCancelled` adapter produce exactly what the server expects is unverified.
- **`studentAssignments`**: newer than 6.2.3. Shape is only partly known (`studentId`, `assignmentType`).
- **Class-wide class services and events**: student-scoped cookie endpoints may also accept `klasseId` [I].
- **Substitution host**: `substitution.<domain>` derivation and `X-TenantID` value (from `tenantId` in school search / app config) are inferred.
- **Privacy**: `getPeriodData2017`/`getClassregData2017` return student birth dates (DSGVO). `calendar-entry/detail.students` would be a leaner list if it gets filled for teachers.
- No public **teacher** response capture exists for: `createImmediateAbsence2017`, `createAbsences2017`, `submitHomeWork`, `submitClassRegEvents`, `getClassregData2017`, or any REST write. The only exceptions are `submitLessonTopic` and the tick paths, which mathlab measured.
- Before implementing, verify everything with `untis-probe` against a real teacher test account. Note that `untis-probe rpc` targets `jsonrpc.do`, so it needs an `intern` variant that adds the OTP `auth` object.

## 17. Offline "Teacher demo" backend: what each call should return

Build on `untis-core/src/demo.rs` conventions: deterministic per date, wire-format JSON run through the real serde models, invented names. Suggested persona: **"Schneider" (teacher id 101, short `Sch`)**, who is already the 10b class teacher in `CLASSES` (index 1 → SUBJECTS[1]) and teaches several classes (10a, 10b, 10c, 9a). Writes in the demo should mutate an in-memory `HashMap` (keyed by `ttId`) so the UI round-trips within a session, then reset on relaunch.

| Call | Demo should return |
|---|---|
| `getUserData2017` / session | `elemType:"TEACHER", elemId:101, displayName:"Sch", klassenIds:[501], rights:["CLASSREGISTER","R_OFFICEHOURS","W_OWN_ABSENCE","W_EXCUSE","R_EXCUSE","MESSENGER"]`; `settings` with `absenceCheckRequired:true`, `defaultAbsenceReasonId`, `defaultLatenessReasonId`, `defaultAbsenceEndTime:"END_OF_PERIOD"`. masterData: 4–5 `absenceReasons` (krank, Arzt, unentschuldigt, verspätet, Schulveranstaltung), 3 `excuseStatuses` (entsch./nicht entsch./offen), 6–8 `eventReasons` in 2 groups (Hausaufgaben vergessen, Material vergessen, Handy, Lob, Störung…), `duties` (Ordner STEWARD, Klassensprecher PREFECT, Tafeldienst CUSTOM), 2 `teachingMethods`. |
| `app_data` | `user.roles:["TEACHER"]`, `permissions.views` including the class register and messages views. |
| `timetable` (TEACHER, 101) | Schneider's lessons across 10a/10b/10c/9a, built from the existing per-class plans where `teacher == "Sch"`. Include one cancellation, one substitution where Schneider *covers* for someone (`elements[].orgId ≠ id`), one room change, a break supervision (`BREAK_SUPERVISION`) and an office hour. |
| `getTimetable2017` `can` | Past and current own lessons: the full write set. Substituted-away lessons: read only. Future: `WRITE_LESSONTOPIC`, `WRITE_HOMEWORK`, no `WRITE_STUD_ABSENCE` (WebUntis only allows attendance once the lesson has begun). |
| `getPeriodData2017` | Per `ttId`: `studentIds` = 22–26 invented students of that class (stable ids `20000 + class*100 + n`). `referencedStudents` with first/last names and `birthDate` (can be null in the demo). Deterministic 0–3 `absences` (one late: start = lesson start, end = +10 min). `absenceChecked` true for most past lessons, false for today. `topic` from the existing demo topic text. `homeWorks` from the existing demo homework. 0–2 `classRegEvents`. One `exemptions` entry (sport). One `prioritizedAttendances` (ACTIVITY). A `seatingPlan` 6×5. `classRoles` for 10b. `can` as above. |
| `createImmediateAbsence2017` / `…Lateness2017` / `createAbsences2017` / `editAbsence2017` / `deleteAbsence2017` | Mutate the in-memory register. Return the `absences` / `{success:true}` / `resultPerStudent` shapes. Simulate one conflict when a student already has an absence that day, with `separateSaveAllowed:true`, to exercise the strategy dialog. |
| `submitAbsencesChecked2017` / open-periods | Set `absenceChecked`. `open-periods` returns today's begun and unchecked own lessons. |
| `submitLessonTopic` / `getLessonTopic2017` / `lessontopic` | Store text (truncate at 250 like the server). Suggestions = the last 5 topics of the same lesson. |
| `submitHomeWork` | Assign `submittedHomeWorkId` (≥ 90000), and make it appear in `homework()` and `lesson_detail()` for that class's students too. That shows cross-view consistency. |
| `submitClassRegEvents` | Append the event with `write:true, delete:true`. It should also show in the student demo's `classreg_events` for that student if they share ids (optional). |
| `getClassregData2017` (10b) | Week of absences and events for the 10b students, consistent with `getPeriodData2017`. |
| SAA `absences/meta` + `v4/classreg/absences` | 10b absences of the chosen range, several with `excuseStatus.type:"OPEN"`, so the class teacher can excuse them. PUT changes the status in memory. |
| `submitExcuse2017` | Flip `excused`, set `excuse{id,excuseStatusId,text,date}`. |
| `calendar-entry/detail` (teacher) | Existing demo detail plus `permissions`, `students` (id, displayName), `notesStaff`, `blockPeriods`. |
| `PATCH calendar-entry/{id}` | Apply `teachingContent`, `notesAll`, `notesStaff`, `isCancelled` to the in-memory entry. Return the updated entry. |
| `getSubstitutions` | Today's school-wide list built from the demo's change generator (cancel, subst, rmchg). |
| ask-teacher requests | One pending request ("Kann jemand 9a, 4. Stunde, Mathe übernehmen?"). Accept/decline flips `state` and adds or removes the period from the timetable. |
| teacher-absences | The form with 3 reasons (Krankheit, Fortbildung, Dienstlich). POST adds to a list. |
| messages | `permissions` with `recipientOptions:["STUDENTS","PARENTS","STAFF","CUSTOM"]`. Recipients = classes 10a–9a as groups plus colleague teachers. `send` appends to a demo `sent` list and returns `{numberOfRecipients:n}`. Sent read-receipt status shows 18/25 confirmed. |
| `getOfficeHours2017` / registrations | Schneider's weekly office hour with 6 slots, 2 of them `OTHER` (booked). |
| `getExams2017` (TEACHER) | Existing demo exams filtered to Schneider's subjects and classes. |
| grades (teacher) | Mark unsupported (`Error::Unsupported`) until an API is known. Optionally a read-only demo gradebook per lesson for UI design only. |

---

### Source links
- Untis Mobile 6.2.3 smali: https://github.com/JeffScripter/UntisDecompiledSept2025 (`Sept2025Build/smali_classes3/com/untis/mobile/api/`, `…/calendar/network/`, `smali_classes2/com/untis/mobile/{messages,studentabsenceadministration,substitutionplanning}/`, `com/untis/wu/rest/model/`)
- BetterUntis: https://github.com/SapuSeven/BetterUntis/tree/main/api/src/main/kotlin/com/sapuseven/untis/api
- classi: https://github.com/openpatch/classi/tree/main/lib/features/webuntis
- mathlab: https://github.com/malvers/mathlab/blob/main/tools/webuntis.js, https://github.com/malvers/mathlab/blob/main/supabase/functions/webuntis/index.ts
- EigenPlan captures (incl. teacher `06_wolfsburg_user_data.md`, `07_data.md`, `getPeriodData2017.md`): https://github.com/Lasslos/EigenPlan/tree/main/docs/api
- better-betteruntis notes: https://github.com/Brandart1/better-betteruntis/blob/main/docs/API.md
- python-webuntis: https://github.com/python-webuntis/python-webuntis/blob/master/webuntis/session.py
- npm webuntis: https://github.com/SchoolUtils/WebUntis/blob/master/src/base.ts
- Untis partner API overview: https://help.untis.at/hc/de/articles/4886785534354, changelog https://help.untis.at/hc/de/articles/4886890048658
