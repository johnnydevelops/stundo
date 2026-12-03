# WebUntis teacher API: resolving the open gaps (third pass)

> Paths like `repos/…`, `umfull/…` and `webuntis-js/…` refer to local analysis copies of the public sources listed below (cloned repositories, the decompiled Untis Mobile 6.2.3 app, the WebUntis web bundles); they are not part of this repository.

Research date: 2026-12-03. Static analysis only. No request went to any WebUntis server, and no downloaded code was executed.

This file follows `docs/TEACHER-API.md` (TA) and `docs/WEBUNTIS-WEB-API.md` (WA) and resolves or narrows their open items.

## Sources used in this pass

| Short name | What | Where |
|---|---|---|
| **UM** | Full apktool output of Untis Mobile 6.2.3 (Android). Earlier passes had only `api/**`. This pass adds `ui/**`, `services/**`, `calendar/**`, `persistence/**`, the mappers `o4/*` and `res/values*/strings.xml`. | Sparse clone of github.com/JeffScripter/UntisDecompiledSept2025 at `umfull/repo/Sept2025Build/` |
| **WA bundles** | Web JS already on disk: `webuntis-js/main.js` (legacy "middle-age" frontend), the new-UI `index-*.js`, and `login.html` (page config with `serviceDescriptors`) | `analysis/webuntis-js/` |
| **EigenPlan** | Live probe of `getPeriodData2017` on a teacher account (key sets only) | `repos/Lasslos_EigenPlan/docs/api/spec/openapi.yaml`, `NOTES.md` |
| **UltraUntis / BetterUntis** | Kotlin clients | `repos/danloGIT_UltraUntis/core/api/...` |
| **Web and code search** | GitHub code and issue search for every method name (see the end of this file), plus web search | — |

Paths below are relative to `Sept2025Build/`. On disk, apktool writes a lowercase class whose name clashes with an uppercase one as `X.1.smali` (for example `z$c` is `z$c.1.smali`), because the macOS filesystem ignores case.

### Confidence tags (this file)

- **[B] built in code**: the app's own request builder fills these fields from these sources, with this method name. The wire field names are the DTO field names (Gson, no renaming), so they are reliable.
- **[F] flow in code**: the UI and service code path that uses the request was traced, for example how delete works.
- **[D] typed DTO**: the field exists in the request or response class, but no caller was traced.
- **[C] capture**: a live capture or probe published by a third party.
- **[I] inferred**.

---

## 1. Homework writes

### 1.1 Mobile `submitHomeWork`: create, edit and delete all use one method [B, F]

**Builder**: `smali_classes3/com/untis/mobile/api/JsonRpcRequestBuilder.smali` → `createSubmitHomeWorkRequest(Profile profile, long periodId, HomeWork homeWork)`, method string `"submitHomeWork"`. The `homeWork` object comes from the mapper `smali_classes2/o4.1/a.smali` → `i(HomeWork)`.

The request:
```json
{"id":"untis-mobile-android-6.2.3","jsonrpc":"2.0","method":"submitHomeWork",
 "params":[{
   "ttId": 6503426,
   "homeWork": {
     "id": 0,
     "lessonId": 880,
     "startDate": "2026-12-03",
     "endDate": "2026-12-10",
     "text": "S. 45 Nr. 3",
     "remark": "",
     "completed": false
   },
   "auth": {"user":"MUE","otp":123456,"clientTime":1796290000000}
 }]}
```

Field by field:

| Field | Type | Source in code |
|---|---|---|
| `ttId` | long | `HomeWork.getPeriodId()` (`UmApiService.lambda$submitHomeWork$36`). It is the period (calendar entry) id of the lesson the homework belongs to. |
| `homeWork.id` | long | `HomeWork.getId()`. **0 for new homework**: the UI builds `new HomeWork()` with all defaults, so `id=0` (`calendar/ui/period/classbook/homework/CalendarPeriodHomeworkFragment$a.smali`). |
| `homeWork.lessonId` | long | `CalendarPeriod.getLesson().getLessonId()`, or 0 when the period has no lesson. |
| `homeWork.startDate` | `yyyy-MM-dd` | `HomeWork.getStart()`. A new homework starts at the period's start date. |
| `homeWork.endDate` | `yyyy-MM-dd` | `HomeWork.getEnd()`. The due date picker offers the lesson's next occurrences (`z.T` → `z$h`). The fallback default is the start plus N days. |
| `homeWork.text` | string | trimmed |
| `homeWork.remark` | string | trimmed. The UI says this is "Not visible for students and parents" (`homework_remarkNotVisible_text`). |
| `homeWork.completed` | bool | `HomeWork.getCompleted()`. A teacher sends `false`. |

Attachments are **not** sent. `JsonHomeWork` has no attachment field, although `UMHomeWork` (the read side) has `attachments`.

The response (`SubmitHomeWorkResponse`) [D]:
```json
{"result":{"success":true,"submittedHomeWorkId":4001}}
```
What the app does with it [F] (`services/classbook/r$b0.smali` `a(SubmitHomeWorkResponse)` and `services/classbook/usecase/a$l.smali`):
- It copies the local homework with `id = submittedHomeWorkId` and `synced = true`.
- If the old local id was `< 1` or the `periodId` was 0, it deletes the old local row.
- If the `periodId` is not 0, it saves the copy.

So **the server returns the id of the homework it created or updated**, and the client replaces its temporary id 0 with it.

**Edit** [F]: the detail screen (`CalendarPeriodHomeworkDetailFragment` → `z.B0` → `z$B`) sends the same `HomeWork` object back with its **existing `id`** and its original `ttId`.

**Delete** [F]: there is no delete method. The client sets **`ttId` to 0** and resends the homework with its existing id:
- `calendar/ui/period/z$c.1.smali` (the coroutine behind the "Delete homework" button, `homework_deleteHomework_button`):
  1. `classBookService.m0(hw)` deletes the local copy.
  2. If `hw.local` is true (a student's private local homework), it removes a local placeholder only.
  3. Otherwise it calls `hw.setPeriodId(0)`, `hw.setSynced(false)` and `classBookService.L(hw)`, which is `ApiService.submitHomeWork`. That call becomes `{ttId: 0, homeWork: {id: <existing>, …all other fields unchanged…}}`.
- The offline sync queue (`services/classbook/usecase/a.smali`) replays queued items with the same builder, so a queued delete is also `ttId: 0`.

The delete request:
```json
{"jsonrpc":"2.0","id":"…","method":"submitHomeWork",
 "params":[{"ttId":0,
   "homeWork":{"id":4001,"lessonId":880,"startDate":"2026-12-03","endDate":"2026-12-10","text":"S. 45 Nr. 3","remark":"","completed":false},
   "auth":{…}}]}
```
→ `{"success":true,"submittedHomeWorkId":…}`. The value of `submittedHomeWorkId` on a delete is unknown (probably the same id or 0), and the client ignores it.

Rights: `WRITE_HOMEWORK` in `getPeriodData2017.can` (and `READ_HOMEWORK` to read).

Error handling [F]: `a$l` treats one specific `JsonRpcErrorType` as "delete local copy". Other errors go through `findErrorOrReturnResponse`. The error codes are in §7.3.

**Still unknown**:
- The value of `submittedHomeWorkId` on a delete.
- Whether the server accepts a `startDate` other than the period's date.
- What a failed right check returns (probably `-8509 NoRight`).

### 1.2 Web `jsonrpc_web/jsonHomeworkService` (`save` / `deleteHomework`)

- **Transport** [B, `webuntis-js/main.js` module 93256 `src/common/jsonrpc.ts`]: `POST /WebUntis/jsonrpc_web/<service>` with body `{id:<counter>, method, params:[...positional arguments...], jsonrpc:"2.0"}`.
  - `params` is the **positional argument array** of the JS call.
  - The response is `{data:…}` or `{errors:[{message, data:{is:{validationError|argumentRuntimeException}, messageId, messageArgs}}]}`.
  - The CSRF and tenant headers are the same as for the other legacy calls.
- `jsonHomeworkService` is advertised in the page config (`login.html` `serviceDescriptors`) with methods `["save","deleteHomework"]`. **No JS in either bundle calls it.** Its only caller is the server-rendered Dojo class register page (`classregpage.do`), whose scripts are not in the downloaded material. Fetching them would mean contacting a WebUntis host, which was out of bounds.
- GitHub code search for `jsonHomeworkService` found only a German design doc (NairolfDev/Schoolsync `docs/DESIGN.md`) that mentions the name. No parameters there.
- **Still unknown**: the parameter shapes. By analogy with `jsonAddressService.save`/`deleteAddress` and the usual Untis Java JSON-RPC beans, `deleteHomework(<homeworkId>)` and `save(<homeworkBean>)` are likely [I], but unverified. **Recommendation**: use the mobile `submitHomeWork`, which is fully specified above.

---

## 2. Klassenbucheinträge (class register events / remarks)

### 2.1 `submitClassRegEvents`: create, edit and delete all use one method [B, F]

**Builder**: `JsonRpcRequestBuilder.createSubmitClassRegEventsRequest(Profile profile, long periodId, Event event)`, method string `"submitClassRegEvents"`.

```json
{"jsonrpc":"2.0","id":"…","method":"submitClassRegEvents",
 "params":[{
   "ttId": 6503426,
   "event": {
     "id": 0,
     "reasonId": 65,
     "element": {"id": 1004, "type": 5},
     "date": "2026-12-03",
     "startTime": "T08:20",
     "text": "Handy im Unterricht"
   },
   "auth": {…}
 }]}
```

| Field | Type | Source |
|---|---|---|
| `ttId` | long | `Event.getPeriodId()` (`services/classbook/r.T` → `ApiService.submitEvents(profile, event.getPeriodId(), event)`) |
| `event.id` | long | `Event.getId()`, which is 0 for a new event |
| `event.reasonId` | long | `Event.getEventReason().getId()`, or **0 when no reason (category) is chosen** |
| `event.element.type` | long (numeric) | `EntityType.getWebuntisId()`: 1 = class, 5 = student (the standard WebUntis element-type numbers) |
| `event.element.id` | long | `Event.getEntityId()`, the student id or class id |
| `event.date` | `yyyy-MM-dd` | `Event.getDateTime()` |
| `event.startTime` | `'T'HH:mm` | `Event.getDateTime()` |
| `event.text` | string | trimmed |

- **No list of students in the request.** When the teacher picks several students, the client sends **one request per student** [F] (`services/classbook/r.T(Event, List additionalEntityIds)`):
  1. If the event's own `entityId` is set, it submits the event.
  2. For each further id it builds `new Event(id=0, periodId, entityType, entityId=<that id>, dateTime, text, eventReason)` and submits that.
  3. It merges the results with `rx.Observable.merge`.
- **Edit** [F]: `EventDetailActivity` resubmits the event with its existing `id`.
- **Delete** [F]: the same trick as homework. `EventsActivity.Z(Event)` / `.g0(Event)` and `EventDetailActivity.a0(Event)` call `event.setPeriodId(0)` and `setSynced(false)`, then `classBookService.T(event, …)`. That sends **`ttId: 0`** with the existing `event.id`. A confirmation dialog (`shared_alert_delete_button`) guards it.
  ```json
  {"method":"submitClassRegEvents","params":[{"ttId":0,"event":{"id":77,"reasonId":65,"element":{"id":1004,"type":5},"date":"2026-12-03","startTime":"T08:20","text":"Handy"},"auth":{…}}]}
  ```
- Response (`SubmitClassRegEventsResponse`) [D]:
  ```json
  {"result":{"success":true,"classRegEvent":{"id":77,"eventReasonId":65,"elementId":1004,"elementType":"STUDENT","text":"Handy","dateTime":"2026-12-03T08:20","write":true,"delete":true}}}
  ```
  `elementType` in the **response** is the enum **string** (`ElementType` = `CLASS|TEACHER|SUBJECT|ROOM|STUDENT|PARENT|LEGAL_GUARDIAN|APPRENTICE_REPRESENTATIVE`). In the **request** it is the number. On a delete, `classRegEvent` is probably null or the old event [I].
- Rights: create and edit need `WRITE_CLASSREGEVENT` (period-level `can`). Delete needs `DELETE_CLASSREGEVENT`. The per-event `write` and `delete` booleans in `UMClassRegEvent` gate edit and delete of individual existing events (for example a colleague's entry) [I from naming; the app shows the delete button accordingly].
- **Still unknown**:
  - Which `dateTime` a new event gets (now, or the period start). The UI picks it; the server accepts any time inside the period [I].
  - The exact response on delete.

### 2.2 Event reason master data [D, C]

`getUserData2017.masterData`:
- `eventReasons: [{id, name, longName, elementType, groupId, active}]`. `elementType` is the enum string: `STUDENT` or `CLASS`.
- `eventReasonGroups: [{id, name, longName, active}]`.

These are the full DTO field lists of `UMEventReason` and `UMEventReasonGroup`. The UI (`EventReasonGroupActivity` → `EventReasonActivity`) picks a group first, then a reason. Offer only `active` reasons whose `elementType` matches the target.

### 2.3 Web
Creating, editing and deleting remarks is server-rendered (`classregpage.do`, `#classregeventlist`). There is no JSON-RPC service for it in `serviceDescriptors` (full list: `jsonBookingService, jsonStudentLessonMatrixService, jsonStudentgroupService, jsonTeacherService, jsonLessonTopicService, jsonUserProfileService, jsonHomeworkService, jsonStudentDutyService(empty), jsonAddressService, jsonKlasseService`). **Use the mobile RPC.**

---

## 3. Attendance details

All request field lists below are the complete DTO field lists. Builder citations are methods of `smali_classes3/com/untis/mobile/api/JsonRpcRequestBuilder.smali`.

### 3.1 `createImmediateAbsence2017` [B, F]
Builder: `createImmediateAbsenceRequest(profile, periodId, studentId, start, end)`.
```json
{"method":"createImmediateAbsence2017","params":[{
  "periodId":6503426,"studentId":1003,"startTime":"T08:00","endTime":"T08:45","auth":{…}}]}
```
- The DTO also has `manualNotificationStatus` (`NOTIFIED|NOT_NOTIFIED`), but **the builder never sets it**, so it is sent as null or left out.
- Times are `'T'HH:mm` with no date: the date comes from the period.
- The caller (`ui/activities/classbook/classbook/repository/b$d.smali`) uses **`Period.getStart()` / `Period.getEnd()`** of the period shown, so the whole lesson, or the whole block when the period is a block [F].
- The server applies the reason, so the client sends no reason id. The default is presumably `settings.defaultAbsenceReasonId` [I].
- Response `CreateImmediateAbsenceResponse`: `{"absences":[UMStudentAbsence…]}`. The client maps each item (`p4.b.l`) into the period's absence list.

### 3.2 `createImmediateLateness2017` [B, F]
Builder: `createImmediateLatenessRequest(profile, periodId, studentId)`.
```json
{"method":"createImmediateLateness2017","params":[{"periodId":6503426,"studentId":1003,"auth":{…}}]}
```
- `manualNotificationStatus` exists in the DTO but is not set.
- The server computes the interval and the reason; presumably lesson start until now, with `defaultLatenessReasonId` [I].
- Response: `{"absences":[UMStudentAbsence…]}`.

### 3.3 `createAbsences2017` [B, no UI caller in 6.2.3]
Builder: `createAbsencesRequest(profile, strategy, periodId, studenIds, start, end, absenceReasonId, text, excuseStatusId, excuseText, manualNotificationStatus)`.
```json
{"method":"createAbsences2017","params":[{
  "periodId":6503426,"studentIds":[1003,1004],
  "startDateTime":"2026-12-03T08:00Z","endDateTime":"2026-12-03T15:50Z",
  "absenceReasonId":47,"text":"","excuseStatusId":0,"excuseText":"",
  "manualNotificationStatus":"NOT_NOTIFIED","strategy":"WRITE","auth":{…}}]}
```
- The DateTime format is literally `yyyy-MM-dd'T'HH:mm'Z'`, school-local time with a fake `Z`.
- `strategy` takes the `CreateAbsenceStrategy` enum: `WRITE | COMBINE | WRITE_SEPARATE`.
- Response `CreateAbsencesResponse`:
  ```json
  {"resultPerStudent":{"1003":{"absences":[UMStudentAbsence],"attendances":[{"studentId":1003,"startDateTime":"…","endDateTime":"…"}],"conflicts":[UMStudentAbsence],"separateSaveAllowed":true}}}
  ```
  - The map is `Map<Long, UMAbsenceResult>`.
  - `conflicts` holds **UMStudentAbsence objects** (the existing overlapping absences).
  - `attendances` are `UMStudentAttendance{studentId,startDateTime,endDateTime}`.
- Only `UmApiService.createAbsences` references this call. No UI or service class calls it in 6.2.3, so the absence detail UI uses `editAbsence2017` and the immediate calls. [B] for the shape, not exercised.

### 3.4 `editAbsence2017` [B, F]
Builder: `editAbsenceRequest(profile, StudentAbsence, strategy)`. The caller is `classbook/repository/b$g`.
```json
{"method":"editAbsence2017","params":[{
  "absenceId":9001,"periodId":6503426,
  "startDateTime":"2026-12-03T08:00Z","endDateTime":"2026-12-03T09:30Z",
  "absenceReasonId":47,"manualNotificationStatus":"NOT_NOTIFIED","text":"",
  "excuseStatusId":0,"excuseText":"","strategy":"WRITE","auth":{…}}]}
```
- `absenceReasonId` is 0 when no reason is set.
- `excuseStatusId` comes from `getExcuseStatusIdOrDefault(0)`.
- `excuseText` comes from `getExcuseStatusTextOrDefault("")`, trimmed.
- Response `EditAbsenceResponse`: `{"result":{"absences":[…],"attendances":[…],"conflicts":[…],"separateSaveAllowed":bool}}`. Note the extra `result` wrapper inside the JSON-RPC `result`.
- On conflicts the UI resends with `COMBINE` or `WRITE_SEPARATE` (the latter only if `separateSaveAllowed`) [I from the enum and flags].

### 3.5 `deleteAbsence2017` [B, F]
Builder: `deleteAbsenceRequest(profile, absenceId)`. The caller is `classbook/repository/b$c`.
`{"absenceId":9001,"auth":{…}}` → `{"success":true}`.

### 3.6 "Absences checked": the field is `ttIds`, not `periodIds` [B, F]
Builder: `createSubmitAbsenceCheckedRequest(profile, List periodIds)`.
- It writes into **`SubmitAbsencesCheckedRequest.ttIds`** (a `Set<Long>`), method `submitAbsencesChecked2017`.
- The caller (`ui/activities/classbook/classbook/ui/a.smali` around line 1866) passes **`Period.getAllPeriodIds()`**: every period id of the block, not only the first.

```json
{"method":"submitAbsencesChecked2017","params":[{"ttIds":[6503426,6503427],"auth":{…}}]}
```
- The response DTO `SubmitAbsencesCheckedResponse` has **no fields**, so the result is `{}`.
- BetterUntis and its forks (UltraUntis `TimetableJsonrpcApi.kt:172`, `SubmitAbsencesCheckedParams(periodIds=…)`) send **`periodIds`**. The server ignores unknown keys, so their call does nothing. That explains mathlab's "returns {} but changes nothing". **Use `ttIds`.** [B; the live effect is still unverified]

### 3.7 Legacy `submitAbsences` (unchanged)
`{periodId, studentAbsenceCollection:[{studentId, studentPeriodStateCollection:[JsonAbsence{id,startDate,startTime,endDate,endTime,reasonId,text,manualNotificationStatus,autoNotificationStatus,studentOfAge}]}]}` → `{success, absences}`. In 6.2.3 only the offline sync use case (`services/classbook/usecase/a`) sends it, to replay offline edits [F].

### 3.8 Excuse (`submitExcuse2017`) [B]
`{absenceId, excuseStatusId, text, date:null}`. The builder sets `date` to null explicitly.
→ `{absence:UMStudentAbsence, errors:[UMError{code,title,details,source,meta{category}}]}`.

### 3.9 `UMStudentAbsence`, complete [D]
`{id, studentId, klasseId, startDateTime, endDateTime, owner, excused, excuse:{id,excuseStatusId,text,number,date}, absenceReasonId, absenceReason, text, manualNotificationStatus, autoNotificationStatus, studentOfAge}`.

Enums:
- `manualNotificationStatus`: `NOTIFIED|NOT_NOTIFIED`
- `autoNotificationStatus`: `NO_AUTO_PARENT_NOTIFICATION_AND_NO_ATTEMPT|PARENT_AUTO_NOTIFICATION_SUCCESSFUL|PARENT_AUTO_NOTIFICATION_FAILED`

**Still unknown**:
- Whether `createImmediateAbsence2017` accepts times inside the period (partial absence); the client always sends the full period.
- The server's exact conflict behaviour for `WRITE`.

---

## 4. `getPeriodData2017` response, complete field list

Request [B] (`createGetPeriodDataRequest`): `{"ttIds":[…]}`. The field is `ttIds`, a `Set<Long>`.

Response (`GetPeriodDataResponse`): `{referencedStudents: Set<UMStudent>, dataByTTId: Map<"ttId", UMPeriodData>}`.

**`UMStudent`** [D] (extends `UMPerson{id, firstName, lastName}`): `{id, firstName, lastName, klasseId, birthDate, imageUrl, studentOfAge, medicalCertSince}`.
- `birthDate` is a `String` with no default.
- EigenPlan's teacher probe saw the key present [C], but whether it is **always** filled is unknown. Treat it as nullable, and don't store it.

**`UMPeriodData`**, all fields as of 6.2.3 [D], plus one from 6.7.0 [C]:

| Field | Type |
|---|---|
| `ttId` | long |
| `absenceChecked` | bool |
| `studentIds` | List<Long> |
| `absences` | List<UMStudentAbsence> (§3.9) |
| `classRegEvents` | List<UMClassRegEvent{id,eventReasonId,elementId,elementType,text,dateTime,write,delete}> |
| `classRoles` | List<UMClassRole{dutyId,studentId,klasseId,startDate,endDate,text}> |
| `exemptions` | List<UMStudentExemption{id,studentId,subjectId,startDate,endDate,startTime,endTime,weekDay,exemptionReason,subjectGroup,text}> |
| `homeWorks` | List<UMHomeWork{id,lessonId,startDate,endDate,text,remark,completed,attachments}> |
| `prioritizedAttendances` | List<UMPrioritizedAttendance{periodId,subjectId,studentId,activityType:ACTIVITY\|EXAM,startDateTime,endDateTime,teacherIds,klassenIds,roomIds}> |
| `seatingPlan` | UMSeatingPlan{id,name,numberOfColumns:int,numberOfRows:int,students:[{studentId,colIndex,rowIndex}]} |
| `text` | UMPeriodText{lesson,substitution,info,attachments} |
| `topic` | UMLessonTopic{periodId,text,startDateTime,endDateTime,teachingMethodId,attachments} |
| `can` | List<UMPeriodRight> |
| `studentAssignments` | 6.7.0 only: `[{studentId, assignmentType}]` [C EigenPlan keys; classi treats `"REMOVED"` as not in the lesson] |

**`can`: the complete `UMPeriodRight` enum** (13 values): `READ_STUD_ABSENCE, WRITE_STUD_ABSENCE, READ_LESSONTOPIC, WRITE_LESSONTOPIC, READ_HOMEWORK, WRITE_HOMEWORK, READ_CLASSREGEVENT, WRITE_CLASSREGEVENT, DELETE_CLASSREGEVENT, READ_CLASSROLE, READ_PERIODINFO, WRITE_PERIODINFO, ACTION_CHANGE_ROOM`.
- There is no `DELETE_HOMEWORK`: a homework delete is covered by `WRITE_HOMEWORK`.
- Newer servers may add values. Parse unknown values leniently.

`attachments` items are `UMDriveFileDescriptor` (OneDrive descriptors).

**Still unknown**:
- The values of `studentAssignments.assignmentType` other than `REMOVED` (probably also `ADDED`).
- Whether `birthDate` is ever null.
- A real filled `seatingPlan` or `exemptions` (still always empty in EigenPlan's probe).

---

## 5. `getClassregData2017` and teacher master data

### 5.1 `getClassregData2017` [B, F]
Builder: `createGetClassRegDataRequest(profile, klasseId, start, end)`.
```json
{"method":"getClassregData2017","params":[{"klasseId":501,"startDate":"2026-11-30","endDate":"2026-12-04","auth":{…}}]}
```
→ `{"absences":[UMStudentAbsence], "classRegEvents":[UMClassRegEvent], "referencedStudents":[UMStudent]}`. These are the complete `GetClassregDataResponse` fields.

- **The only caller is the Info Center** (`services/infocenter/t.smali:3682`): the class teacher's "my class" view of absences and remarks.
- `klasseId` should come from `userData.klassenIds` [I].
- A BetterUntis-iOS issue (PythonTilk/BetterUntis-iOS#8) claims it also carries homework and exams. **The DTO has no such fields**, so treat that claim as wrong.

### 5.2 `getUserData2017`: teacher-relevant parts, complete DTO fields [D]

- **`masterData`** (`UMMasterData`):
  - Lists: `absenceReasons, departments, duties, eventReasonGroups, eventReasons, excuseStatuses, holidays, klassen, rooms, schoolyears, subjects, teachers, teachingMethods`
  - Plus `timeGrid` and `timeStamp`.
- Item shapes:
  - `absenceReasons`: `{id, name, longName, active, automaticNotificationEnabled}`
  - `excuseStatuses`: `{id, name, longName, excused, active}`
  - `eventReasons`: `{id, name, longName, elementType, groupId, active}`
  - `eventReasonGroups`: `{id, name, longName, active}`
  - `duties`: `{id, name, longName, type: STEWARD|PREFECT|PREFECT_SUBST|CUSTOM}`
  - `teachingMethods`: `{id, name, longName}` (used by `topic.teachingMethodId`)
- **`settings`** (`UMSettings`): `absenceCheckRequired, customAbsenceEndTime, defaultAbsenceEndTime (END_OF_PERIOD|END_OF_DAY|CUSTOM), defaultAbsenceExcuseStatusId, defaultAbsenceReasonId, defaultLatenessReasonId, showAbsenceReason, showAbsenceText, showCalendarDetails`
- **`userData`** (`UMUserData`): `elemType, elemId, displayName, schoolName, departmentId, klassenIds, children, rights`
- **`UMRight`**, complete: `CLASSREGISTER, R_MY_ABSENCES, R_OFFICEHOURS, W_OWN_ABSENCE, W_OWN_ABSENCEREASON, R_EXCUSE, W_EXCUSE, R_PARENTSDAY`. The `MESSENGER` value that BetterUntis has is not in 6.2.3.

This matches the EigenPlan teacher capture in TA §2.2 field for field. No new fields.

---

## 6. Seating plans and class services (Klassendienste)

- **Mobile app, no write**:
  - Every REST path string in the full 6.2.3 smali was enumerated: `classreg/absences*`, `calendar-entry/*`, `messages/*`, `teacher-absences*`, `timetable/*`, `profile/*`, `home`, `mobile/data`, and on the substitution host `periods` and `ask-teacher-requests-view`. None is about seating or duties.
  - The `ui/activities/classbook/duty/*` classes display `classRoles` read-only.
  - `UMSeatingPlan` is read-only from `getPeriodData2017`.
- **Web, no JSON write**: `jsonStudentDutyService` has an empty method list. The new-UI REST has only duty *type* master data (`/api/rest/view/v1/student-duties` CRUD, see WA §7.5). Assigning duties to students happens in the server-rendered `#studentduty` page. There is no seating code in any bundle.
- **Conclusion**: no client-usable write API exists for seating plans or class-service assignment. Both are read-only through `getPeriodData2017` (`seatingPlan`, `classRoles`) and `masterData.duties`. Confidence: high for the mobile app (every path checked); for the web, only the JS bundles were checked, not the server-rendered pages.

---

## 7. Write-call authentication (the `auth` object)

### 7.1 Shape and computation [B]
Builder: `JsonRpcRequestBuilder.createUmAuthenticationToken(Profile)`. TOTP: `smali_classes2/com/untis/mobile/utils/D.smali`.

```json
"auth": {"user": "<profile.userLogin>", "otp": 123456, "clientTime": 1796290000000}
```
- `clientTime = System time (w4.a.d()) + profile.schoolServerDelta` (ms, long).
- `otp = D.a(clientTime, appSharedSecret)`. The **same corrected `clientTime`** feeds the OTP. In detail:
  1. Base32-decode `secret.toUpperCase()` (Apache commons-codec `Base32`).
  2. Counter = `clientTime / 30000`.
  3. HMAC-SHA1 over the 8-byte big-endian counter.
  4. Dynamic truncation: offset = `hash[19] & 0xF`, then `& 0x7FFFFFFF`.
  5. Result `% 1_000_000` (6 digits). It is sent as a **number**, so leading zeros are dropped.
- The envelope is `{"id":"untis-mobile-android-6.2.3","jsonrpc":"2.0","method":…,"params":[{…}]}`. `id` is a constant string, not a counter.
- `auth` sits inside the single params object (`AuthenticatedRequest.auth`), next to the method's own fields.

### 7.2 Clock skew [B, F]
- The server answers `-8524 InvalidClientTime` with `error.data.serverTime` (ms).
- The client stores `schoolServerDelta = serverTime − localNow` on the profile (`UmApiService` around line 3570, `DynamicApiCallCreator` lines 185/285, and `JsonRpcResponseExtKt` building `JsonRpcErrorInvalidClientTime(serverTime)`), then retries.
- **Recommendation for Stundo**: keep a per-account delta, apply it to both `clientTime` and the OTP counter, and on `-8524` update it and retry once.
- The allowed drift window is unknown.

### 7.3 JSON-RPC error codes relevant to writes [D] (`JsonRpcErrorType`, complete)

| Code | Name |
|---|---|
| -8500 | InvalidSchool |
| -8502 | NoSpecifiedUser |
| -8504 | InvalidPassword |
| -8508 | NoPeriod |
| **-8509** | **NoRight** |
| -8511 | LockedAccess |
| **-8514** | **AbsenceInvalidStartTime** |
| **-8515** | **AbsenceInvalidEndTime** |
| -8519 | Require2FactorAuthenticationToken |
| -8520 | RequiredAuthentication |
| -8521 | AuthenticationError |
| -8523 | NoPublicAccess |
| **-8524** | **InvalidClientTime** |
| -8525 | InvalidUserStatus |
| -8526 | InvalidUserRole |
| -7001 | InvalidTimeTableType |
| -7002 | InvalidElementId |
| -7003 | InvalidPersonType |
| -7004 | InvalidDate |
| -7510 | RequestPasswordResetInvalidCredentials |
| -7511 | RequestPasswordResetNoResetAllowed |
| -7512 | RequestPasswordResetEmailCouldNotBeSend |
| -6003 | TooManySchoolSearchResults |
| -42000 | AccessDenied |
| -42001 | AccessDeniedCustom |
| -42002 | AccessDeniedApp |
| -42003 | AccessDeniedServerMaintenance |
| -42100 | RollBackToLegacyApi |
| -50001 | ApiKeyChangedAndWorkingOffline |
| -32601 | MethodNotFound |
| -8998 | UnspecifiedError |
| 9000 | NoSuccess |
| 10000 | NoResult |

---

## 8. Search results for third-party users of these methods

- **GitHub code search** (2026-12-03) for each of `submitClassRegEvents`, `createImmediateLateness2017`, `editAbsence2017`, `createAbsences2017` and `getClassregData2017`: **only** the JeffScripter decompile.
- `createImmediateAbsence2017`, `deleteAbsence2017`, `submitAbsencesChecked2017`: BetterUntis, UltraUntis, rxnzolaf/UntisX (a fork), SnotyMe/Snoty (constants only), better-betteruntis docs, mathlab.
- `submitHomeWork`: unrelated projects only.
- `jsonHomeworkService`: one German design doc, mentioning the name only.
- **GitHub issue search**: nothing for the write methods.
- **Web search** (including forums and Postman/HAR): nothing beyond the known wrappers. The `diklabu` PowerShell module (PowerShell Gallery) uses only public `jsonrpc.do` reads plus `lessonstudentlist.do` scraping.
- **Conclusion**: nobody has published a live request or response for any teacher write except mathlab (`submitLessonTopic` and the `classregpage.do` tick). Everything in §1–§3 rests on the decompiled app's own request builders.

---

## 9. Updated list of remaining gaps

**Resolved in this pass:**
- Homework create, edit and delete via `submitHomeWork`, including **delete = `ttId:0`**.
- Remark create, edit and delete via `submitClassRegEvents`, including **delete = `ttId:0`**, with one request per student.
- The exact attendance request bodies.
- The `ttIds`-vs-`periodIds` answer for the absences-checked tick, plus "send all block period ids".
- The complete `can` enum and the `UMPeriodData` / `UMStudent` fields.
- `getClassregData2017` params and response.
- Teacher master data and settings fields.
- The OTP algorithm and the clock-skew protocol.
- The error code table.
- Confirmation that no seating or class-service write API exists.

**Still open (all need one live test on a teacher test account):**
1. Live confirmation that `submitHomeWork` and `submitClassRegEvents` with `ttId:0` delete on current servers (WebUntis 2027.x).
2. The `submittedHomeWorkId` value on delete, and the `submitClassRegEvents` response on delete.
3. Live confirmation that `submitAbsencesChecked2017 {ttIds:[…]}` sets the tick. If it does not, fall back to the `classregpage.do` form post.
4. The `jsonrpc_web/jsonHomeworkService.save` / `deleteHomework` parameter shapes. They need the Dojo scripts of `classregpage.do` (not analysed: fetching them would contact a WebUntis host) or a browser HAR.
5. Web (server-rendered) remark create, edit and delete: no JSON API exists. The mobile RPC is the only API path.
6. The `studentAssignments.assignmentType` enum (6.7.0+), whether `birthDate` is always present, and real filled `seatingPlan` / `exemptions` data.
7. Whether `createImmediateAbsence2017` accepts partial-period times, and the server's conflict behaviour under `WRITE` for `createAbsences2017` / `editAbsence2017`.
8. The allowed `clientTime` drift before `-8524`.
9. Seating plan and class-service assignment writes: none exist in any client API. Only the server-rendered web pages can do them; not pursued.
10. REST bodies with types erased in the web bundle (`classRegStudentAbsenceSaveRequestDtoV3`, exam DTOs), unchanged from WA.
