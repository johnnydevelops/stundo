//! Stundo app: Slint UI + controller.
//!
//! Threading model: all UI state lives on the UI thread (`ST` thread-local). Network
//! calls run on a tokio runtime; their results come back via `invoke_from_event_loop`.
//! Every view shows its cached data first and refreshes in the background.

slint::include_modules!();

pub mod background;
mod locale;
pub mod platform;
pub mod watch;
mod store;
mod views;

#[cfg(target_os = "android")]
pub mod android;

#[cfg(target_os = "ios")]
mod ios;

use std::{
    cell::RefCell,
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use chrono::{Datelike, Days, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Model as _, Weak};
use tokio::sync::Mutex;
use untis_core::{
    AbsenceData, AppData, Backend, CalendarDetail, ClassRegEvent, ClassRole, Client, Demo,
    ElementType, Error, Exam, GradeEntry, HomeworkData, Inbox, NewsData, QrLogin, SchoolInfo,
    TimegridDay, Timetable, TimetableEntry, Untis,
};

use store::{Account, Store};
use views::{Tr, model, ss};

// ---------------------------------------------------------------------------
// Globals
// ---------------------------------------------------------------------------

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

static STORE: OnceLock<Store> = OnceLock::new();
static UI: OnceLock<Weak<AppWindow>> = OnceLock::new();
/// The logged-in client; `None` until the first request logs in.
static CLIENT: OnceLock<Arc<Mutex<Option<Client>>>> = OnceLock::new();

fn store() -> &'static Store {
    STORE.get().expect("store initialized")
}

fn client() -> Arc<Mutex<Option<Client>>> {
    CLIENT.get_or_init(|| Arc::new(Mutex::new(None))).clone()
}

/// UI-thread-only state.
#[derive(Default)]
struct UiState {
    account: Option<Account>,
    schools: Vec<SchoolInfo>,
    chosen: Option<SchoolInfo>,
    /// Sign-in options of `chosen` (Microsoft 365), once detected.
    sso: Option<untis_core::SsoInfo>,
    search_gen: u64,
    monday: Option<NaiveDate>,
    week_entries: Vec<TimetableEntry>,
    /// Geometry of the shown week's cells, for hit-testing taps: (key, day, start, end, x, w).
    week_boxes: Vec<(i32, i32, i32, i32, f32, f32)>,
    today_entries: Vec<TimetableEntry>,
    app_data: Option<AppData>,
    timegrid: Vec<TimegridDay>,
    /// Views loaded at least once this session.
    loaded: HashSet<&'static str>,
    /// Timetables already decoded this session, by cache key (avoids disk reads and
    /// JSON parsing when swiping between weeks).
    weeks: std::collections::HashMap<String, Timetable>,
    /// Timetable shown instead of the own one (class/teacher/room), with display name.
    viewing: Option<(untis_core::TimetableElement, String)>,
    homework: Option<HomeworkData>,
    grades: Vec<GradeEntry>,
    calc_hypo: Vec<f64>,
    topics: Vec<untis_core::LessonTopic>,
    office_hours: Vec<untis_core::OfficeHour>,
    elements: Vec<untis_core::TimetableElement>,
    freeroom_slots: Vec<(chrono::NaiveDateTime, chrono::NaiveDateTime)>,
    doc_attachments: Vec<untis_core::Attachment>,
    /// The open message (id, subject), for replying.
    doc_message: Option<(i64, String)>,
    compose: compose::ComposeState,
    /// The day whose registers were fetched ahead (offline mode).
    prefetched: Option<NaiveDate>,
    inbox_ids: Vec<i64>,
    children: Vec<untis_core::StudentRef>,
    /// The lesson shown in the detail page, for its homework sub-page.
    lesson: Option<(TimetableEntry, Option<CalendarDetail>)>,
    /// Teachers: master data (reasons) and the open lesson's class register.
    teacher_data: Option<untis_core::teacher::TeacherData>,
    register: Option<untis_core::teacher::LessonRegister>,
    /// The lesson's grade book, the selected column and student (grades tab).
    grade_book: Option<untis_core::teacher_web::GradeBook>,
    grade_col: usize,
    grade_student: Option<usize>,
    /// Exams of the open lesson and the form for a new one.
    lesson_exams: Vec<untis_core::teacher_web::TeacherExam>,
    exam_wizard: Option<untis_core::teacher_web::ExamWizard>,
    /// Class teachers: absences of the own class.
    class_absences: Option<untis_core::teacher::ClassAbsences>,
    /// The student whose absence the absence editor shows (index into the register).
    abs_student: Option<usize>,
    /// Entry form: targets (class or student ids), which are on, and the entry being edited.
    ev_targets: Vec<(bool, i64)>,
    ev_selected: Vec<bool>,
    ev_edit: Option<untis_core::teacher::RegisterEvent>,
    /// Rooms for the open lesson's time (teachers who may change the room).
    lesson_rooms: Vec<untis_core::teacher_web::RoomOption>,
    /// The exam the exam form changes (None: a new exam).
    exam_edit: Option<i64>,
}

/// Element whose timetable the week view shows; `None` = own timetable. Read from
/// network tasks, so it lives outside the UI-thread state.
static TARGET: std::sync::Mutex<Option<(ElementType, i64)>> = std::sync::Mutex::new(None);
/// Parent accounts: the child whose data is shown (0 = default).
static ACTIVE_CHILD: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

thread_local! {
    static ST: RefCell<UiState> = RefCell::new(UiState::default());
}

fn st<R>(f: impl FnOnce(&mut UiState) -> R) -> R {
    ST.with(|s| f(&mut s.borrow_mut()))
}

/// Runs `f` on the UI thread with the window, from any thread.
fn on_ui(f: impl FnOnce(&AppWindow) + Send + 'static) {
    if let Some(w) = UI.get() {
        let _ = w.upgrade_in_event_loop(move |ui| f(&ui));
    }
}

fn tr(ui: &AppWindow) -> Tr {
    Tr::load(&ui.global::<Strings>())
}

/// Display clock. Developer builds can pin the time of day for store screenshots
/// (`STUNDO_NOW=10:20`, or `debug.stundo.now` on Android); the date stays real.
fn app_now() -> chrono::DateTime<Local> {
    let real = Local::now();
    if cfg!(feature = "demo")
        && let Some(t) = features::dev_setting("STUNDO_NOW", "debug.stundo.now")
        && let Ok(time) = chrono::NaiveTime::parse_from_str(&t, "%H:%M")
        && let Some(pinned) = real
            .date_naive()
            .and_time(time)
            .and_local_timezone(Local)
            .single()
    {
        return pinned;
    }
    real
}

fn today() -> NaiveDate {
    app_now().date_naive()
}

fn monday_of(d: NaiveDate) -> NaiveDate {
    d - Days::new(d.weekday().num_days_from_monday() as u64)
}

fn list_state(loading: bool, error: &str, note: &str) -> ListState {
    ListState {
        loading,
        error: ss(error),
        note: ss(note),
    }
}

/// User-facing text for an error.
fn error_text(e: &Error, tr: &Tr) -> String {
    match e {
        Error::Http(_) | Error::Offline => tr.network_error.clone(),
        Error::Status { status, .. } if status.as_u16() == 403 => tr.not_available.clone(),
        Error::Rpc { code: -8504, .. } => tr.login_failed.clone(),
        Error::Unsupported => tr.not_available.clone(),
        other => other.to_string(),
    }
}

/// School year bounds from the server, or Aug 1 – Jul 31 around today.
fn school_year() -> (NaiveDate, NaiveDate) {
    if let Some(r) = st(|s| {
        s.app_data
            .as_ref()
            .and_then(|a| a.current_school_year.as_ref())
            .and_then(|y| y.date_range.clone())
    }) {
        return (r.start, r.end);
    }
    let t = today();
    let y = if t.month() >= 8 {
        t.year()
    } else {
        t.year() - 1
    };
    (
        NaiveDate::from_ymd_opt(y, 8, 1).unwrap(),
        NaiveDate::from_ymd_opt(y + 1, 7, 31).unwrap(),
    )
}

// ---------------------------------------------------------------------------
// Connecting
// ---------------------------------------------------------------------------

async fn connect(account: &Account) -> Result<Client, Error> {
    Ok(match account {
        Account::Password {
            server,
            school,
            user,
            password,
            ..
        } => {
            let mut u = Untis::new(server, school)?;
            u.login(user, password).await?;
            Client::Live(Box::new(u))
        }
        Account::Secret {
            server,
            school,
            user,
            secret,
            ..
        } => {
            let mut u = Untis::new(server, school)?;
            u.login_secret(user, secret).await?;
            Client::Live(Box::new(u))
        }
        Account::Demo => Client::Demo(Demo::default()),
        Account::DemoParent => Client::Demo(features::demo_parent()),
        Account::DemoTeacher => Client::Demo(features::demo_teacher()),
    })
}

/// Makes sure the shared client is logged in, using the saved account.
async fn ensure(slot: &mut Option<Client>) -> Result<&mut Client, Error> {
    if slot.is_none() {
        let account = store().load_account().ok_or(Error::NotLoggedIn)?;
        let mut c = connect(&account).await?;
        let child = ACTIVE_CHILD.load(std::sync::atomic::Ordering::Relaxed);
        if child != 0 {
            c.set_active_student(child);
        }
        *slot = Some(c);
    }
    Ok(slot.as_mut().unwrap())
}

/// Loads one view: shows the cache immediately, then fetches and replaces it.
///
/// `load!(Type, cache_key, set_state_fn, |client| call, |ui, data| apply)`
macro_rules! load {
    ($t:ty, $key:expr, $state:ident, |$c:ident| $call:expr, $apply:expr) => {{
        let key: String = $key;
        let apply = $apply;
        let cached_at = with_ui_now(|ui| {
            let cached = store().cache_get::<$t>(&key);
            let at = cached.as_ref().map(|(_, t)| *t);
            if let Some((data, _)) = cached {
                apply(ui, &data);
            }
            ui.global::<App>().$state(list_state(true, "", ""));
            at
        })
        .flatten();
        runtime().spawn(async move {
            let handle = client();
            let mut guard = handle.lock().await;
            let result: Result<$t, Error> = match ensure(&mut guard).await {
                Ok($c) => $call.await,
                Err(e) => Err(e),
            };
            drop(guard);
            if let Ok(data) = &result {
                store().cache_put(&key, data);
            }
            on_ui(move |ui| {
                let tr = tr(ui);
                let app = ui.global::<App>();
                match result {
                    Ok(data) => {
                        apply(ui, &data);
                        app.$state(list_state(false, "", ""));
                    }
                    Err(e) => {
                        log::warn!("load {key}: {e}");
                        let msg = error_text(&e, &tr);
                        match cached_at {
                            // Offline with saved data: say so instead of failing.
                            Some(at) if matches!(e, Error::Http(_)) => app.$state(list_state(
                                false,
                                "",
                                &Tr::x(&tr.saved_data, &at.format("%d.%m. %H:%M").to_string()),
                            )),
                            _ => app.$state(list_state(false, &msg, "")),
                        }
                    }
                }
            });
        });
    }};
}

mod compose;
mod features;
mod offline;
mod register;

/// Runs `f` synchronously when called on the UI thread.
fn with_ui_now<R>(f: impl FnOnce(&AppWindow) -> R) -> Option<R> {
    let ui = UI.get()?.upgrade()?;
    Some(f(&ui))
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone)]
struct TodayData {
    date: NaiveDate,
    entries: Vec<TimetableEntry>,
    /// The next day with lessons (within a week).
    next: Option<(NaiveDate, Vec<TimetableEntry>)>,
    homework: Option<HomeworkData>,
    exams: Option<Vec<Exam>>,
    news: Option<NewsData>,
}

/// The element the week view shows: a picked class/teacher/room, else the own one.
fn tt_element(c: &Client) -> (ElementType, i64) {
    TARGET
        .lock()
        .ok()
        .and_then(|t| *t)
        .unwrap_or_else(|| own_element(c))
}

fn own_element(c: &Client) -> (ElementType, i64) {
    // Parents: the selected child's timetable.
    let child = ACTIVE_CHILD.load(std::sync::atomic::Ordering::Relaxed);
    if child != 0 {
        return (ElementType::Student, child);
    }
    let s = c.session().cloned().unwrap_or_else(|| untis_core::Session {
        session_id: String::new(),
        person_type: 5,
        person_id: 0,
        klasse_id: 0,
    });
    (
        ElementType::from_id(s.person_type).unwrap_or(ElementType::Student),
        s.person_id,
    )
}

fn load_app_data() {
    load!(
        (AppData, Vec<TimegridDay>),
        "appdata".into(),
        set_account_state_dummy,
        |c| async {
            let a = c.app_data().await?;
            let g = c.timegrid().await.unwrap_or_default();
            Ok((a, g))
        },
        |ui: &AppWindow, data: &(AppData, Vec<TimegridDay>)| {
            st(|s| {
                s.app_data = Some(data.0.clone());
                s.timegrid = data.1.clone();
                // QR logins only know the school's login name; use the real one.
                if let (Some(Account::Secret { school_name, .. }), Some(t)) =
                    (s.account.as_mut(), data.0.tenant.as_ref())
                    && !t.display_name.is_empty()
                    && *school_name != t.display_name
                {
                    *school_name = t.display_name.clone();
                    store().save_account(s.account.as_ref().unwrap());
                }
            });
            let was_teacher = ui.global::<App>().get_teacher();
            refresh_account_rows(ui);
            // First login of a teacher: the home view loaded before the role was known.
            if !was_teacher && ui.global::<App>().get_teacher() {
                load_today();
            }
            // Parent accounts know their children only after app data loaded.
            features::refresh_profile(ui);
            // The time grid changes the week layout.
            if st(|s| s.monday.is_some()) {
                apply_week_from_cache(ui);
            }
        }
    );
}

/// The account page has no loading state; this keeps the `load!` macro uniform.
trait AccountState {
    fn set_account_state_dummy(&self, s: ListState);
}
impl AccountState for App<'_> {
    fn set_account_state_dummy(&self, _: ListState) {}
}

fn refresh_account_rows(ui: &AppWindow) {
    let tr = tr(ui);
    let app = ui.global::<App>();
    let (name, user, school, server, person_type) = st(|s| {
        let person = s
            .app_data
            .as_ref()
            .and_then(|a| a.user.as_ref())
            .and_then(|u| u.person.as_ref())
            .map(|p| p.display_name.clone());
        let user = s
            .account
            .as_ref()
            .map(|a| a.user().to_string())
            .unwrap_or_default();
        let school = s
            .account
            .as_ref()
            .map(|a| a.school_name().to_string())
            .unwrap_or_default();
        let server = match &s.account {
            Some(Account::Password { server, .. } | Account::Secret { server, .. }) => {
                server.clone()
            }
            Some(Account::Demo | Account::DemoParent | Account::DemoTeacher) => tr.demo_mode.clone(),
            None => String::new(),
        };
        let roles = s
            .app_data
            .as_ref()
            .and_then(|a| a.user.as_ref())
            .map(|u| u.roles.join(" "))
            .unwrap_or_default();
        (
            person.unwrap_or_else(|| user.clone()),
            user,
            school,
            server,
            roles,
        )
    });
    let teacher = person_type.contains("TEACHER")
        || st(|s| matches!(s.account, Some(Account::DemoTeacher)));
    app.set_teacher(teacher);
    if teacher {
        register::load_teacher_data();
    }
    let role = if person_type.contains("TEACHER") {
        tr.teacher_role.clone()
    } else if person_type.contains("PARENT") || person_type.contains("LEGAL") {
        tr.parent.clone()
    } else {
        tr.student.clone()
    };
    app.set_account_name(ss(name));
    app.set_account_user(ss(user));
    app.set_account_role(ss(role));
    app.set_school_name(ss(school));
    app.set_server_name(ss(server));
    app.set_app_version(ss(env!("CARGO_PKG_VERSION")));
}

fn load_today() {
    let date = today();
    // Teachers: the home "next exam" line shows exams they set, not a student's.
    let teacher = with_ui_now(|ui| ui.global::<App>().get_teacher()).unwrap_or(false);
    load!(
        TodayData,
        "today".into(),
        set_today_state,
        |c| async {
            let (kind, id) = own_element(c);
            let tt = c.timetable(kind, id, date, date + Days::new(7)).await?;
            let entries = tt
                .days
                .iter()
                .find(|d| d.date == date)
                .map(|d| d.grid_entries.clone())
                .unwrap_or_default();
            let next = tt
                .days
                .into_iter()
                .filter(|d| d.date > date && !d.grid_entries.is_empty())
                .min_by_key(|d| d.date)
                .map(|d| (d.date, d.grid_entries));
            // Secondary sources are optional: show what we can get.
            let homework = c.homework(date, date + Days::new(14)).await.ok();
            let exams = register::exams_for(c, teacher, date, date + Days::new(60))
                .await
                .ok();
            let news = c.news(date).await.ok();
            Ok(TodayData {
                date,
                entries,
                next,
                homework,
                exams,
                news,
            })
        },
        |ui: &AppWindow, d: &TodayData| apply_today(ui, d)
    );
}

fn apply_today(ui: &AppWindow, d: &TodayData) {
    let tr = tr(ui);
    let app = ui.global::<App>();
    let now = app_now().naive_local();
    let t = now.date();
    // Cached data from an earlier day: today's lessons are unknown.
    let (entries, next) = if d.date == t {
        (
            d.entries.as_slice(),
            d.next.as_ref().map(|(n, e)| (*n, e.as_slice())),
        )
    } else {
        (
            &[][..],
            d.next
                .as_ref()
                .filter(|(n, _)| *n > t)
                .map(|(n, e)| (*n, e.as_slice())),
        )
    };
    // Teachers: fetch today's registers ahead (once a day), so they open offline.
    if app.get_teacher() && st(|s| s.prefetched != Some(t)) {
        st(|s| s.prefetched = Some(t));
        offline::prefetch(
            entries
                .iter()
                .filter(|e| !e.ids.is_empty() && !e.is_cancelled())
                .map(|e| e.ids.clone())
                .collect(),
        );
    }
    let vm = views::home_vm(entries, next, now, &tr);
    st(|s| s.today_entries = vm.entries);
    app.set_home_lessons(model(vm.lessons));
    app.set_home_empty(ss(vm.empty));
    app.set_home_weekday(ss(&tr.weekdays[t.weekday().num_days_from_monday() as usize]));
    app.set_home_day(ss(format!("{:02}", t.day())));
    app.set_home_month(ss(&tr.months[t.month0() as usize]));
    if let Some(news) = &d.news {
        app.set_news_rows(model(views::news_rows(news)));
    }
    let due = d
        .homework
        .as_ref()
        .map(|h| {
            let done = store().homework_done();
            h.homeworks
                .iter()
                .filter(|h| {
                    !h.completed
                        && !done.contains(&h.id)
                        && h.due_date >= t
                        && h.due_date <= t + Days::new(7)
                })
                .count()
        })
        .unwrap_or(0);
    app.set_homework_hint(ss(if due > 0 {
        Tr::x(&tr.due_count, &due.to_string())
    } else {
        String::new()
    }));
    let next_exam = d.exams.as_ref().and_then(|ex| {
        ex.iter()
            // Only exams that haven't ended yet.
            .filter(|e| e.exam_date.and_time(e.end_time) > now)
            .min_by_key(|e| (e.exam_date, e.start_time))
    });
    app.set_exams_hint(ss(next_exam
        .map(|e| {
            // Teachers set exams in several classes: name the class too.
            let what = match e.student_class.join(", ") {
                c if app.get_teacher() && !c.is_empty() => format!("{} {c}", e.subject),
                _ => e.subject.clone(),
            };
            format!("{what} · {}", tr.countdown(e.exam_date, t))
        })
        .unwrap_or_default()));
    app.set_exam_countdown(ss(next_exam
        .filter(|e| (e.exam_date - t).num_days() <= 14)
        .map(|e| {
            Tr::x(
                &tr.next_exam,
                &format!(
                    "{} · {}",
                    features::exam_title(e),
                    tr.countdown(e.exam_date, t)
                ),
            )
        })
        .unwrap_or_default()));
    // Home-screen widget: today, or the next school day once today is over.
    {
        let now = app_now().naive_local();
        let today_over = entries
            .iter()
            .filter_map(|e| e.duration.as_ref())
            .all(|d| d.end <= now);
        let (day, list) = match (today_over, next) {
            (true, Some((n, l))) => (n, l.to_vec()),
            _ => (t, entries.to_vec()),
        };
        let w = views::widget_data(day, &list, now, &tr);
        if let Ok(json) = serde_json::to_vec_pretty(&w) {
            store().write_file("widget.json", &json);
        }
        // Watch: today and the next school day, open homework, upcoming exams.
        let mut days = vec![watch::WatchDay {
            date: t.to_string(),
            lessons: views::widget_data(t, entries, now, &tr).lessons,
        }];
        if let Some((n, l)) = next {
            days.push(watch::WatchDay {
                date: n.to_string(),
                lessons: views::widget_data(n, l, now, &tr).lessons,
            });
        }
        let homework = d
            .homework
            .as_ref()
            .map(|h| watch::homework(h, &store().homework_done(), t))
            .unwrap_or_default();
        let exams = d.exams.as_deref().map(|e| watch::exams(e, now)).unwrap_or_default();
        watch::WatchData::new(app_now(), days, homework, exams).write(store().dir());
        platform::get().refresh_widget();
    }
}

fn week_key(monday: NaiveDate) -> String {
    let child = ACTIVE_CHILD.load(std::sync::atomic::Ordering::Relaxed);
    if let Some((kind, id)) = TARGET.lock().ok().and_then(|t| *t) {
        return format!("week-{kind:?}{id}-{monday}");
    }
    if child != 0 {
        return format!("week-child{child}-{monday}");
    }
    format!("week-{monday}")
}

fn apply_week(ui: &AppWindow, monday: NaiveDate, tt: &Timetable) {
    // Ignore results for a week the user already navigated away from.
    if st(|s| s.monday) != Some(monday) {
        return;
    }
    let tr = tr(ui);
    let grid = st(|s| s.timegrid.clone());
    let vm = views::week_vm(tt, &grid, monday, today(), &tr);
    let app = ui.global::<App>();
    let week = monday.iso_week().week();
    app.set_week_label(ss(tr.week_label.replace("%n", &week.to_string())));
    app.set_month_label(ss(&tr.months[(monday + Days::new(3)).month0() as usize]));
    let ndays = vm.days.len() as i32;
    app.set_days(model(vm.days));
    if app.get_sel_day() >= ndays {
        app.set_sel_day(ndays - 1);
    }
    app.set_periods(model(vm.periods));
    st(|s| {
        s.week_boxes = vm
            .lessons
            .iter()
            .map(|l| (l.key, l.day, l.start, l.end, l.x, l.w))
            .collect()
    });
    app.set_lessons(model(vm.lessons));
    app.set_grid_start(vm.grid_start);
    app.set_grid_end(vm.grid_end);
    app.set_today_index(vm.today_index);
    update_now(ui);
    st(|s| s.week_entries = vm.entries);
    apply_neighbor(ui, monday, -1);
    apply_neighbor(ui, monday, 1);
}

/// A decoded week from memory, else from the disk cache (then kept in memory).
fn week_cached(key: &str) -> Option<Timetable> {
    if let Some(t) = st(|s| s.weeks.get(key).cloned()) {
        return Some(t);
    }
    let (t, _) = store().cache_get::<Timetable>(key)?;
    st(|s| s.weeks.insert(key.to_string(), t.clone()));
    Some(t)
}

/// Fills the previous/next week panels (shown while swiping) from the cache.
fn apply_neighbor(ui: &AppWindow, current: NaiveDate, offset: i64) {
    let monday = if offset < 0 {
        current - Days::new(7)
    } else {
        current + Days::new(7)
    };
    let tt = week_cached(&week_key(monday)).unwrap_or_default();
    let tr = tr(ui);
    let grid = st(|s| s.timegrid.clone());
    let vm = views::week_vm(&tt, &grid, monday, today(), &tr);
    let app = ui.global::<App>();
    if offset < 0 {
        app.set_prev_days(model(vm.days));
        app.set_prev_lessons(model(vm.lessons));
        app.set_prev_cmp(week_cmp(monday));
        app.set_prev_today_index(vm.today_index);
    } else {
        app.set_next_days(model(vm.days));
        app.set_next_lessons(model(vm.lessons));
        app.set_next_cmp(week_cmp(monday));
        app.set_next_today_index(vm.today_index);
    }
}

/// Loads a neighbouring week in the background so swiping shows it.
fn prefetch_week(monday: NaiveDate) {
    let key = week_key(monday);
    if week_cached(&key).is_some() {
        return;
    }
    let end = monday + Days::new(6);
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => {
                let (kind, id) = tt_element(c);
                c.timetable(kind, id, monday, end).await
            }
            Err(e) => Err(e),
        };
        drop(guard);
        if let Ok(tt) = result {
            store().cache_put(&key, &tt);
            on_ui(move |ui| {
                st(|s| s.weeks.insert(key.clone(), tt));
                if let Some(current) = st(|s| s.monday) {
                    if current - Days::new(7) == monday {
                        apply_neighbor(ui, current, -1);
                    } else if current + Days::new(7) == monday {
                        apply_neighbor(ui, current, 1);
                    }
                }
            });
        }
    });
}

fn apply_week_from_cache(ui: &AppWindow) {
    if let Some(monday) = st(|s| s.monday)
        && let Some(tt) = week_cached(&week_key(monday))
    {
        apply_week(ui, monday, &tt);
    }
}

fn week_cmp(monday: NaiveDate) -> i32 {
    match monday.cmp(&monday_of(today())) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

fn update_now(ui: &AppWindow) {
    let now = app_now();
    let app = ui.global::<App>();
    app.set_now_minute((now.time().hour() * 60 + now.time().minute()) as i32);
    app.set_now_text(ss(views::hm(now.time())));
    app.set_day_of_month(ss(now.day().to_string()));
    if let Some(monday) = st(|s| s.monday) {
        app.set_week_cmp(week_cmp(monday));
        let idx = (now.date_naive() - monday).num_days();
        app.set_today_index(if (0..7).contains(&idx) {
            idx as i32
        } else {
            -1
        });
    }
}

use chrono::Timelike;

/// Previous/next week, or previous/next day in day view (crossing week boundaries).
fn step(dir: i64) {
    with_ui_now(|ui| {
        let app = ui.global::<App>();
        let monday = st(|s| s.monday).unwrap_or_else(|| monday_of(today()));
        if !app.get_day_mode() {
            load_week(if dir < 0 {
                monday - Days::new(7)
            } else {
                monday + Days::new(7)
            });
            return;
        }
        let ndays = app.get_days().row_count().max(1) as i32;
        let day = app.get_sel_day() + dir as i32;
        if day < 0 {
            // Last day of the previous week; clamped once its days are known.
            app.set_sel_day(i32::MAX);
            load_week(monday - Days::new(7));
        } else if day >= ndays {
            app.set_sel_day(0);
            load_week(monday + Days::new(7));
        } else {
            app.set_sel_day(day);
        }
    });
}

fn load_week(monday: NaiveDate) {
    st(|s| s.monday = Some(monday));
    let key = week_key(monday);
    // Show what we have right away (memory first: no disk I/O while swiping).
    with_ui_now(|ui| {
        let app = ui.global::<App>();
        match week_cached(&key) {
            Some(tt) => apply_week(ui, monday, &tt),
            None => {
                app.set_lessons(model(vec![]));
                st(|s| s.week_boxes.clear());
                let tr = tr(ui);
                app.set_week_label(ss(tr
                    .week_label
                    .replace("%n", &monday.iso_week().week().to_string())));
                app.set_month_label(ss(&tr.months[(monday + Days::new(3)).month0() as usize]));
                app.set_week_cmp(week_cmp(monday));
                apply_neighbor(ui, monday, -1);
                apply_neighbor(ui, monday, 1);
            }
        }
        app.set_timetable_state(list_state(true, "", ""));
    });
    prefetch_week(monday - Days::new(7));
    prefetch_week(monday + Days::new(7));
    let end = monday + Days::new(6);
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => {
                let (kind, id) = tt_element(c);
                c.timetable(kind, id, monday, end).await
            }
            Err(e) => Err(e),
        };
        drop(guard);
        if let Ok(tt) = &result {
            store().cache_put(&key, tt);
        }
        on_ui(move |ui| {
            let tr = tr(ui);
            let app = ui.global::<App>();
            match result {
                Ok(tt) => {
                    st(|s| s.weeks.insert(key.clone(), tt.clone()));
                    // Only redraw if the user is still on this week and element.
                    if week_key(monday) == key {
                        apply_week(ui, monday, &tt);
                    }
                    app.set_timetable_state(list_state(false, "", ""));
                }
                Err(e) => {
                    log::warn!("load {key}: {e}");
                    let cached = store().cache_get::<Timetable>(&key).map(|(_, at)| at);
                    match cached {
                        Some(at) if matches!(e, Error::Http(_)) => {
                            app.set_timetable_state(list_state(
                                false,
                                "",
                                &Tr::x(&tr.saved_data, &at.format("%d.%m. %H:%M").to_string()),
                            ))
                        }
                        _ => app.set_timetable_state(list_state(false, &error_text(&e, &tr), "")),
                    }
                }
            }
        });
    });
}

fn load_homework() {
    let t = today();
    load!(
        HomeworkData,
        "homework".into(),
        set_homework_state,
        |c| c.homework(t - Days::new(14), t + Days::new(42)),
        move |ui: &AppWindow, d: &HomeworkData| {
            st(|s| s.homework = Some(d.clone()));
            features::refresh_homework(ui);
            features::schedule_reminders(d);
        }
    );
}

fn load_classreg() {
    let (start, _) = school_year();
    let t = today();
    load!(
        Vec<ClassRegEvent>,
        "classreg".into(),
        set_classreg_state,
        |c| c.classreg_events(start, t),
        |ui: &AppWindow, d: &Vec<ClassRegEvent>| {
            let rows = views::classreg_rows(d, &tr(ui));
            ui.global::<App>().set_classreg_rows(model(rows));
        }
    );
}

fn load_exams() {
    let (start, end) = school_year();
    let t = today();
    let teacher = with_ui_now(|ui| ui.global::<App>().get_teacher()).unwrap_or(false);
    load!(
        Vec<Exam>,
        "exams".into(),
        set_exams_state,
        |c| register::exams_for(c, teacher, start, end),
        move |ui: &AppWindow, d: &Vec<Exam>| {
            features::schedule_exam_reminders(d);
            let rows = views::exams_rows(d, t, &tr(ui));
            ui.global::<App>().set_exams_rows(model(rows));
        }
    );
}

fn load_grades() {
    let (start, end) = school_year();
    load!(
        Vec<GradeEntry>,
        "grades".into(),
        set_grades_state,
        |c| c.grades(start, end),
        |ui: &AppWindow, d: &Vec<GradeEntry>| {
            st(|s| s.grades = d.clone());
            let rows = views::grades_rows(d, features::grade_scale(d), &tr(ui));
            ui.global::<App>().set_grades_rows(model(rows));
        }
    );
}

fn load_absences() {
    let (start, _) = school_year();
    let t = today();
    load!(
        AbsenceData,
        "absences".into(),
        set_absences_state,
        |c| c.absences(start, t),
        |ui: &AppWindow, d: &AbsenceData| {
            let grid = st(|s| s.timegrid.clone());
            let tr = tr(ui);
            let rows = views::absences_rows(d, &grid, &tr);
            let app = ui.global::<App>();
            app.set_absence_chart(model(if d.absences.is_empty() {
                vec![]
            } else {
                views::absence_chart(d, &tr)
            }));
            app.set_absence_chart_title(ss(&tr.by_weekday));
            ui.global::<App>().set_absences_rows(model(rows));
        }
    );
}

fn load_services() {
    let t = today();
    let start = monday_of(t);
    load!(
        (Vec<ClassRole>, i64),
        "services".into(),
        set_services_state,
        |c| async {
            let me = c.session().map(|s| s.person_id).unwrap_or(0);
            Ok((c.class_services(start, start + Days::new(27)).await?, me))
        },
        move |ui: &AppWindow, d: &(Vec<ClassRole>, i64)| {
            let rows = views::services_rows(&d.0, d.1, t, &tr(ui));
            ui.global::<App>().set_services_rows(model(rows));
        }
    );
}

fn load_messages() {
    let t = today();
    load!(
        Inbox,
        "messages".into(),
        set_messages_state,
        |c| c.inbox(),
        move |ui: &AppWindow, d: &Inbox| {
            compose::load_permissions();
            st(|s| s.inbox_ids = d.incoming_messages.iter().map(|m| m.id).collect());
            let mut rows = views::messages_rows(d, t, &tr(ui));
            for (i, r) in rows.iter_mut().enumerate() {
                r.action = i as i32;
            }
            ui.global::<App>().set_messages_rows(model(rows));
        }
    );
}

fn load_news() {
    let t = today();
    load!(
        NewsData,
        "news".into(),
        set_news_state,
        |c| c.news(t),
        |ui: &AppWindow, d: &NewsData| {
            ui.global::<App>().set_news_rows(model(views::news_rows(d)));
        }
    );
}

/// Loads a view the first time it is shown (or always with `force`).
pub(crate) fn show_view(name: &'static str, force: bool) {
    let first = st(|s| s.loaded.insert(name));
    if !first && !force {
        return;
    }
    match name {
        "today" => load_today(),
        "week" => load_week(st(|s| s.monday).unwrap_or_else(|| monday_of(today()))),
        "homework" => load_homework(),
        "classreg" => load_classreg(),
        "exams" => load_exams(),
        "grades" => load_grades(),
        "absences" => load_absences(),
        "services" => load_services(),
        "messages" => load_messages(),
        "news" => load_news(),
        "account" => load_app_data(),
        "topics" => features::load_topics(),
        "officehours" => features::load_office_hours(),
        "schoolcal" => features::load_schoolcal(),
        "freerooms" => features::load_free_rooms(),
        "parentsday" => register::load_parents_day(),
        "picker" => features::load_picker(),
        _ => {}
    }
}

fn current_view(ui: &AppWindow) -> &'static str {
    let app = ui.global::<App>();
    if app.get_screen() == Screen::List {
        return match app.get_list() {
            ListKind::Homework => "homework",
            ListKind::Classreg => "classreg",
            ListKind::Exams => "exams",
            ListKind::Grades => "grades",
            ListKind::Absences => "absences",
            ListKind::Services => "services",
            ListKind::Messages => "messages",
            ListKind::News => "news",
            ListKind::Topics => "topics",
            ListKind::Officehours => "officehours",
            ListKind::Schoolcal => "schoolcal",
            ListKind::Freerooms => "freerooms",
            ListKind::Parentsday => "parentsday",
            _ => "today",
        };
    }
    match app.get_tab() {
        0 => "today",
        1 => "week",
        _ => "account",
    }
}

// ---------------------------------------------------------------------------
// Session lifecycle
// ---------------------------------------------------------------------------

/// Switches to the main screen for `account` (client may still be logging in).
fn enter_main(ui: &AppWindow, account: Account) {
    if let Ok(mut t) = TARGET.lock() {
        *t = None;
    }
    ACTIVE_CHILD.store(0, std::sync::atomic::Ordering::Relaxed);
    views::set_own_teacher(Vec::new());
    st(|s| {
        *s = UiState {
            account: Some(account.clone()),
            monday: Some(monday_of(today())),
            ..Default::default()
        }
    });
    let app = ui.global::<App>();
    app.set_demo(account.is_demo());
    app.set_tt_element_name(ss(""));
    app.set_day_mode(false);
    app.set_tab(0);
    app.set_screen(Screen::Main);
    app.set_login_busy(false);
    app.set_login_error(ss(""));
    app.set_password(ss(""));
    refresh_account_rows(ui);
    // Restore cached app data (school year, time grid) before the views need it.
    if let Some(((a, g), _)) = store().cache_get::<(AppData, Vec<TimegridDay>)>("appdata") {
        st(|s| {
            s.app_data = Some(a);
            s.timegrid = g;
        });
        refresh_account_rows(ui);
    }
    features::refresh_profile(ui);
    show_view("account", false);
    show_view("today", false);
}

fn sign_in(account: Account) {
    runtime().spawn(async move {
        let result = match connect(&account).await {
            Ok(c) => {
                *client().lock().await = Some(c);
                store().save_account(&account);
                Ok(())
            }
            Err(e) => Err(e),
        };
        on_ui(move |ui| match result {
            Ok(()) => enter_main(ui, account),
            Err(e) => {
                let app = ui.global::<App>();
                app.set_login_busy(false);
                app.set_login_error(ss(error_text(&e, &tr(ui))));
            }
        });
    });
}

fn sign_out(ui: &AppWindow) {
    let handle = client();
    runtime().spawn(async move {
        if let Some(Client::Live(mut u)) = handle.lock().await.take() {
            let _ = u.logout().await;
        }
    });
    // Only this account is removed; continue with another saved one if any.
    if let Some(next) = store().remove_active() {
        enter_main(ui, next);
        return;
    }
    // No account left: stop background checks.
    platform::get().set_background_sync(false, 0);
    st(|s| *s = UiState::default());
    let app = ui.global::<App>();
    app.set_screen(Screen::Search);
    app.set_schools(model(vec![]));
    app.set_search_hint(ss(""));
    for rows in [
        App::set_homework_rows,
        App::set_classreg_rows,
        App::set_exams_rows,
        App::set_grades_rows,
        App::set_absences_rows,
        App::set_services_rows,
        App::set_messages_rows,
        App::set_news_rows,
    ] {
        rows(&app, model(vec![]));
    }
    app.set_home_lessons(model(vec![]));
    app.set_lessons(model(vec![]));
}

fn search(text: String) {
    let generation = st(|s| {
        s.search_gen += 1;
        s.search_gen
    });
    let query = text.trim().to_string();
    with_ui_now(|ui| {
        let app = ui.global::<App>();
        if query.chars().count() < 3 {
            app.set_searching(false);
            app.set_search_hint(ss(""));
            app.set_schools(model(vec![]));
        } else {
            app.set_searching(true);
        }
    });
    if query.chars().count() < 3 {
        return;
    }
    runtime().spawn(async move {
        // Debounce typing.
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        let result = untis_core::search_schools(&query).await;
        on_ui(move |ui| {
            if st(|s| s.search_gen) != generation {
                return;
            }
            let tr = tr(ui);
            let app = ui.global::<App>();
            app.set_searching(false);
            match result {
                Ok(schools) => {
                    app.set_search_hint(ss(if schools.is_empty() {
                        tr.no_schools.clone()
                    } else {
                        String::new()
                    }));
                    app.set_schools(model(
                        schools
                            .iter()
                            .map(|s| School {
                                name: ss(&s.display_name),
                                address: ss(&s.address),
                            })
                            .collect(),
                    ));
                    st(|s| s.schools = schools);
                }
                Err(Error::Rpc { code: -6003, .. }) => {
                    app.set_search_hint(ss(&tr.too_many_schools));
                    app.set_schools(model(vec![]));
                }
                Err(e) => app.set_search_hint(ss(error_text(&e, &tr))),
            }
        });
    });
}

fn open_entry(ui: &AppWindow, entry: TimetableEntry) {
    let Some(d) = entry.duration.clone() else {
        return;
    };
    let app = ui.global::<App>();
    app.set_detail(views::detail_vm(&entry, None, &tr(ui)));
    st(|s| s.lesson = Some((entry.clone(), None)));
    app.set_detail_error(ss(""));
    app.set_detail_loading(true);
    app.set_screen(Screen::Detail);
    let key = format!(
        "detail-{}-{}",
        d.start.format("%Y%m%d%H%M"),
        entry.ids.first().copied().unwrap_or(0)
    );
    if let Some((cached, _)) = store().cache_get::<CalendarDetail>(&key) {
        app.set_detail(views::detail_vm(&entry, Some(&cached), &tr(ui)));
        st(|s| s.lesson = Some((entry.clone(), Some(cached))));
    }
    fetch_detail(entry, d, key);
}

/// Fetches the open lesson's detail again (e.g. after the teacher changed its topic,
/// homework or room in the class register), keeping the current page.
pub(crate) fn refresh_detail() {
    let Some(entry) = st(|s| s.lesson.as_ref().map(|(e, _)| e.clone())) else { return };
    let Some(d) = entry.duration.clone() else { return };
    let key = format!(
        "detail-{}-{}",
        d.start.format("%Y%m%d%H%M"),
        entry.ids.first().copied().unwrap_or(0)
    );
    fetch_detail(entry, d, key);
}

fn fetch_detail(entry: TimetableEntry, d: untis_core::Duration, key: String) {
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let result = match ensure(&mut guard).await {
            Ok(c) => {
                let (kind, id) = tt_element(c);
                c.lesson_detail(kind, id, d.start, d.end).await
            }
            Err(e) => Err(e),
        };
        drop(guard);
        if let Ok(data) = &result {
            store().cache_put(&key, data);
        }
        on_ui(move |ui| {
            let app = ui.global::<App>();
            app.set_detail_loading(false);
            match result {
                Ok(detail) => {
                    // Still the same lesson (the user may have opened another meanwhile).
                    if st(|s| s.lesson.as_ref().is_some_and(|(e, _)| e.ids == entry.ids)) {
                        app.set_detail(views::detail_vm(&entry, Some(&detail), &tr(ui)));
                        st(|s| s.lesson = Some((entry.clone(), Some(detail))));
                        features::refresh_lesson_homework(ui);
                    }
                }
                Err(e) => app.set_detail_error(ss(error_text(&e, &tr(ui)))),
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

/// Picks the UI language: a bundled translation for `lang`, else English.
fn select_language(lang: &str) {
    locale::set_current(lang);
    // Most specific catalog first ("pt_BR", then "pt"); English is built in.
    for name in locale::candidates(lang) {
        if name == "en" || slint::select_bundled_translation(&name).is_ok() {
            return;
        }
    }
    log::info!("no translation for {lang:?}, using English");
}

pub fn run(data_dir: PathBuf, lang: &str) {
    let _ = STORE.set(Store::new(data_dir));
    let ui = AppWindow::new().expect("create window");
    let _ = UI.set(ui.as_weak());
    // Insets reported before the window existed; again once the scale factor is final.
    #[cfg(target_os = "android")]
    {
        android::apply_system_insets();
        slint::Timer::single_shot(std::time::Duration::from_millis(800), android::apply_system_insets);
    }
    select_language(lang);
    let app = ui.global::<App>();

    app.on_search(|t| {
        // App Review / curious users: searching for the demo school reveals the demo
        // accounts in release builds too (developer builds always show them).
        if t.trim().eq_ignore_ascii_case("stundo demo") {
            with_ui_now(|ui| ui.global::<App>().set_show_demo(true));
        }
        search(t.to_string())
    });
    app.on_choose_school(|i| {
        with_ui_now(|ui| {
            let chosen = st(|s| s.schools.get(i as usize).cloned());
            if let Some(school) = chosen {
                let app = ui.global::<App>();
                app.set_chosen_school(ss(&school.display_name));
                app.set_chosen_address(ss(&school.address));
                app.set_login_error(ss(""));
                app.set_screen(Screen::Login);
                features::detect_sso(ui, &school);
                st(|s| s.chosen = Some(school));
            }
        });
    });
    app.on_login(|| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            let Some(school) = st(|s| s.chosen.clone()) else {
                return;
            };
            app.set_login_busy(true);
            app.set_login_error(ss(""));
            sign_in(Account::Password {
                server: school.server,
                school: school.login_name,
                school_name: school.display_name,
                user: app.get_username().trim().to_string(),
                password: app.get_password().to_string(),
            });
        });
    });
    app.on_login_qr(|| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            match QrLogin::parse(&app.get_qr_link()) {
                Ok(q) => {
                    app.set_login_busy(true);
                    app.set_login_error(ss(""));
                    sign_in(Account::Secret {
                        server: q.server,
                        school_name: q.school.clone(),
                        school: q.school,
                        user: q.user,
                        secret: q.secret,
                    });
                }
                Err(_) => app.set_login_error(ss(&tr(ui).invalid_qr)),
            }
        });
    });
    app.on_start_demo(|| sign_in(Account::Demo));
    app.on_logout(|| {
        with_ui_now(sign_out);
    });
    app.on_select_tab(|t| {
        with_ui_now(|ui| {
            ui.global::<App>().set_tab(t);
            show_view(current_view(ui), false);
        });
    });
    app.on_open_list(|k| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            app.set_list(k);
            app.set_screen(Screen::List);
            show_view(current_view(ui), false);
        });
    });
    app.on_refresh(|| {
        with_ui_now(|ui| show_view(current_view(ui), true));
    });
    app.on_prev_week(|| step(-1));
    app.on_next_week(|| step(1));
    app.on_this_week(|| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            let t = today();
            let wd = t.weekday().num_days_from_monday() as i32;
            if app.get_day_mode() && wd >= 5 {
                // Weekend in day view: show next Monday.
                app.set_sel_day(0);
                load_week(monday_of(t) + Days::new(7));
            } else {
                app.set_sel_day(wd.min(4));
                load_week(monday_of(t));
            }
        });
    });
    app.on_select_day(|i| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            app.set_sel_day(i);
            app.set_day_mode(true);
        });
    });
    app.on_toggle_mode(|| {
        with_ui_now(|ui| {
            let app = ui.global::<App>();
            if app.get_day_mode() {
                app.set_day_mode(false);
            } else {
                let t = app.get_today_index();
                app.set_sel_day(if t >= 0 { t } else { 0 });
                app.set_day_mode(true);
            }
        });
    });
    app.on_open_lesson(|k| {
        with_ui_now(|ui| {
            if let Some(e) = st(|s| s.week_entries.get(k as usize).cloned()) {
                open_entry(ui, e);
            }
        });
    });
    app.on_hit_lesson(|day, minute, xfrac| {
        st(|s| {
            s.week_boxes
                .iter()
                .find(|(_, d, start, end, x, w)| {
                    *d == day && *start <= minute && minute < *end && *x <= xfrac && xfrac < x + w
                })
                .map(|b| b.0)
                .unwrap_or(-1)
        })
    });
    app.on_row_clicked(|kind, action| {
        with_ui_now(|ui| {
            if features::row_clicked(ui, kind, action) {
                return;
            }
            if kind == ListKind::Today
                && let Some(e) = st(|s| s.today_entries.get(action as usize).cloned())
            {
                open_entry(ui, e);
            }
        });
    });

    features::wire(&ui);
    register::wire(&ui);
    register::wire_more(&ui);
    compose::wire(&ui);

    // Keep the "now" line current.
    let now_timer = slint::Timer::default();
    let weak = ui.as_weak();
    now_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(30),
        move || {
            if let Some(ui) = weak.upgrade() {
                update_now(&ui);
            }
        },
    );

    // Resume a saved session: show cached data right away, log in lazily.
    if features::screenshot_mode(&ui) || features::sso_test(&ui) {
        // Developer screenshot mode took over.
    } else if let Some(account) = store().load_account() {
        enter_main(&ui, account);
    }

    ui.run().expect("run event loop");
}

/// iOS entry point, called from `ios/Stundo/main.m`. winit takes over the main thread
/// (it runs `UIApplicationMain`), so this never returns.
#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
pub extern "C" fn stundo_ios_main() {
    let _ = env_logger::try_init();
    // The app container's Library folder: private to the app and backed up by iOS.
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let data_dir = home
        .join("Library")
        .join("Application Support")
        .join("stundo");
    let lang = sys_locale::get_locale().unwrap_or_default();
    // Skia on Metal.
    if let Err(e) = slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("skia".into())
        .select()
    {
        log::warn!("could not select winit/skia: {e}");
    }
    ios::install();
    run(data_dir, &lang);
}

/// Without a frame-rate vote, Android's adaptive refresh rate guesses one per moment
/// (often 60 Hz). Vote for the display's maximum on our window; the system ignores the
/// vote while the app is idle (no frames posted), so this costs nothing when static.
///
/// `ANativeWindow_setFrameRate` exists from API 30 while we support API 26, so it is
/// looked up at runtime instead of linked.
#[cfg(target_os = "android")]
fn request_high_refresh_rate(app: slint::android::AndroidApp) {
    type SetFrameRate = unsafe extern "C" fn(*mut std::ffi::c_void, f32, i8) -> i32;
    // SAFETY: plain dlopen/dlsym on a system library; the symbol has the documented
    // signature `int32_t ANativeWindow_setFrameRate(ANativeWindow*, float, int8_t)`.
    let set_frame_rate: Option<SetFrameRate> = unsafe {
        let lib = libc::dlopen(c"libandroid.so".as_ptr(), libc::RTLD_NOW);
        let sym = if lib.is_null() {
            std::ptr::null_mut()
        } else {
            libc::dlsym(lib, c"ANativeWindow_setFrameRate".as_ptr())
        };
        (!sym.is_null()).then(|| std::mem::transmute::<*mut libc::c_void, SetFrameRate>(sym))
    };
    let Some(set_frame_rate) = set_frame_rate else {
        log::info!("ANativeWindow_setFrameRate unavailable (Android < 11)");
        return;
    };
    std::thread::spawn(move || {
        let mut last: Option<usize> = None;
        loop {
            // The window is recreated on every resume; re-apply when it changes.
            let current = app.native_window();
            let ptr = current.as_ref().map(|w| w.ptr().as_ptr() as usize);
            if ptr != last {
                if let Some(w) = &current {
                    // SAFETY: `w` keeps the window alive for the duration of the call.
                    // 0 = ANATIVEWINDOW_FRAME_RATE_COMPATIBILITY_DEFAULT
                    let rc = unsafe { set_frame_rate(w.ptr().as_ptr().cast(), 120.0, 0) };
                    log::info!("requested 120 Hz on new window (rc={rc})");
                }
                last = ptr;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("stundo"),
    );
    let data_dir = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp/stundo"));
    let lang = app.config().language().unwrap_or_default();
    request_high_refresh_rate(app.clone());
    android::install(&app);
    slint::android::init(app).expect("init slint android backend");
    run(data_dir, &lang);
}
