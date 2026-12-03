//! Turns API models into the Slint view models. Runs on the UI thread.

use std::collections::BTreeMap;

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use slint::{Color, Model, ModelRc, SharedString, VecModel};
use untis_core::{
    AbsenceData, CalendarDetail, ClassRegEvent, ClassRole, Exam, GradeEntry, HomeworkData, Inbox,
    NewsData, TimegridDay, Timetable, TimetableEntry,
};

use crate::{
    DayHeader, DetailItem, DetailKind, HomeLesson, Lesson, LessonDetail, LessonState, Period, Row,
    Strings, Tone,
};

macro_rules! tr_strings {
    ($($f:ident),* $(,)?) => {
        /// Snapshot of the translated strings from the `Strings` global.
        #[derive(Default)]
        pub struct Tr {
            $(pub $f: String,)*
            pub weekdays: Vec<String>,
            pub months: Vec<String>,
            pub weekdays_long: Vec<String>,
            pub months_long: Vec<String>,
        }

        impl Tr {
            pub fn load(s: &Strings<'_>) -> Self {
                pastey::paste! {
                    Self {
                        $($f: s.[<get_ $f>]().to_string(),)*
                        weekdays: s.get_weekdays().iter().map(|x| x.to_string()).collect(),
                        months: s.get_months().iter().map(|x| x.to_string()).collect(),
                        weekdays_long: s.get_weekdays_long().iter().map(|x| x.to_string()).collect(),
                        months_long: s.get_months_long().iter().map(|x| x.to_string()).collect(),
                    }
                }
            }
        }
    };
}

tr_strings!(
    date_format,
    date_format_short,
    date_format_long,
    decimal_separator,
    week_label,
    today,
    tomorrow,
    yesterday,
    cancelled,
    substitution,
    room_change,
    changed,
    exam,
    event,
    holiday,
    teacher,
    instead_of,
    room,
    class,
    lesson_topic,
    homework_due,
    notes,
    notes_staff,
    video_call,
    info,
    substitution_text,
    lesson_type,
    lessons_today,
    lessons_on,
    no_lessons,
    due_soon,
    upcoming_exams,
    school_news,
    now,
    next,
    due_on,
    given_on,
    done,
    earlier,
    upcoming,
    past,
    grade,
    class_entry,
    entry,
    average,
    no_grade,
    summary,
    absences_total,
    excused,
    unexcused,
    open,
    you,
    this_week,
    school_year,
    unread,
    from,
    attachment,
    school,
    server,
    user,
    role,
    student,
    teacher_role,
    reg_absent,
    reg_late,
    reg_present,
    reg_filter_all,
    reg_filter_missing,
    reg_filter_present,
    excuse_filter_open,
    reg_add_entry,
    reg_remove_mark,
    reg_minutes,
    reg_late_by,
    reg_until,
    reg_exempt,
    reg_away_activity,
    reg_away_exam,
    reg_whole_class,
    reg_pending,
    reg_offline,
    compose_new,
    compose_reply,
    compose_count,
    compose_sent,
    compose_students,
    compose_parents,
    compose_staff,
    compose_teachers,
    class_absences_title,
    parent,
    demo_mode,
    app_version,
    license,
    source,
    disclaimer,
    about,
    not_available,
    network_error,
    login_failed,
    saved_data,
    too_many_schools,
    no_schools,
    invalid_qr,
    sso_access_disabled,
    sso_unsupported,
    no_homework,
    no_more_lessons,
    due_count,
    in_days,
    next_exam,
    missed_periods,
    by_weekday,
    holidays,
    school_year_label,
    now_slot,
    period_n,
    no_free_rooms,
    weekly,
    needed_mark,
    target_unreachable,
    target_reached,
    export_done,
    export_failed,
    classes,
    teachers,
    rooms,
    students,
    your_class,
    downloading,
    all_subjects,
    no_marks,
    possible,
    weight,
    active,
    homework_given,
    hw_reminder_title,
    exam_tomorrow,
    exam_in_days,
    days_before,
    one_day_before,
    one_week_before,
    two_weeks_before,
    hw_due_in_days,
    homework,
    due_this_lesson,
    given_this_lesson
);

impl Tr {
    fn weekday(&self, d: NaiveDate) -> &str {
        &self.weekdays[d.weekday().num_days_from_monday() as usize]
    }

    /// "Mon, Nov 30" / "Mo, 30. Nov"
    pub fn date(&self, d: NaiveDate) -> String {
        self.date_format
            .replace("%wd", self.weekday(d))
            .replace("%mon", &self.months[d.month0() as usize])
            .replace("%d", &d.day().to_string())
    }

    /// "Wednesday, November 25" / "Mittwoch, 25. November"
    pub fn date_long(&self, d: NaiveDate) -> String {
        self.date_format_long
            .replace(
                "%wd",
                &self.weekdays_long[d.weekday().num_days_from_monday() as usize],
            )
            .replace("%mon", &self.months_long[d.month0() as usize])
            .replace("%d", &d.day().to_string())
    }

    /// "Nov 30" / "30. Nov"
    pub fn date_short(&self, d: NaiveDate) -> String {
        self.date_format_short
            .replace("%mon", &self.months[d.month0() as usize])
            .replace("%d", &d.day().to_string())
    }

    /// "Today", "Tomorrow", "Yesterday" or the full date.
    pub fn rel_date(&self, d: NaiveDate, today: NaiveDate) -> String {
        match (d - today).num_days() {
            0 => self.today.clone(),
            1 => self.tomorrow.clone(),
            -1 => self.yesterday.clone(),
            _ => self.date(d),
        }
    }

    /// Like `rel_date`, for use inside a sentence ("Due tomorrow").
    pub fn rel_date_inline(&self, d: NaiveDate, today: NaiveDate) -> String {
        if (d - today).num_days().abs() <= 1 {
            let s = self.rel_date(d, today);
            let mut c = s.chars();
            match c.next() {
                Some(f) => f.to_lowercase().chain(c).collect(),
                None => s,
            }
        } else {
            self.date(d)
        }
    }

    /// "Today", "Tomorrow", "in 5 days"
    pub fn countdown(&self, d: NaiveDate, today: NaiveDate) -> String {
        match (d - today).num_days() {
            0 => self.today.clone(),
            1 => self.tomorrow.clone(),
            n => Tr::x(&self.in_days, &n.to_string()),
        }
    }

    pub fn number(&self, v: f64) -> String {
        format!("{v:.1}").replace('.', &self.decimal_separator)
    }

    pub fn x(template: &str, value: &str) -> String {
        template.replace("%x", value)
    }
}

pub fn hm(t: NaiveTime) -> String {
    format!("{:02}:{:02}", t.hour(), t.minute())
}

fn span(a: NaiveTime, b: NaiveTime) -> String {
    format!("{}–{}", hm(a), hm(b))
}

pub fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

pub fn ss(s: impl AsRef<str>) -> SharedString {
    SharedString::from(s.as_ref())
}

pub fn hex_color(hex: Option<&str>) -> Color {
    let h = hex.unwrap_or("").trim_start_matches('#');
    match u32::from_str_radix(h, 16) {
        Ok(v) if h.len() == 6 => Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8),
        _ => Color::from_rgb_u8(0x8a, 0x93, 0x9c),
    }
}

fn row() -> Row {
    Row {
        section: SharedString::new(),
        meta: SharedString::new(),
        title: SharedString::new(),
        subtitle: SharedString::new(),
        body: SharedString::new(),
        badge: SharedString::new(),
        tone: Tone::Neutral,
        accent: Color::from_argb_u8(0, 0, 0, 0),
        muted: false,
        action: -1,
        checkable: false,
        checked: false,
    }
}

fn join_nonempty(parts: &[&str], sep: &str) -> String {
    parts
        .iter()
        .filter(|p| !p.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(sep)
}

/// Very small HTML-to-text for messages of the day.
pub fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut tag = String::new();
    for c in html.chars() {
        match c {
            '<' => {
                in_tag = true;
                tag.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                let t = tag.trim_start_matches('/').to_ascii_lowercase();
                let name = t.split_whitespace().next().unwrap_or("");
                if matches!(name, "br" | "br/" | "p" | "div" | "li" | "tr") && !out.ends_with('\n')
                {
                    out.push('\n');
                }
            }
            _ if in_tag => tag.push(c),
            _ => out.push(c),
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

// ---------------------------------------------------------------------------
// Timetable
// ---------------------------------------------------------------------------

pub struct WeekVm {
    pub days: Vec<DayHeader>,
    pub periods: Vec<Period>,
    pub lessons: Vec<Lesson>,
    pub grid_start: i32,
    pub grid_end: i32,
    pub today_index: i32,
    /// Index = `Lesson.key`.
    pub entries: Vec<TimetableEntry>,
}

fn minutes(t: NaiveTime) -> i32 {
    (t.hour() * 60 + t.minute()) as i32
}

pub fn lesson_state(e: &TimetableEntry) -> LessonState {
    if e.is_cancelled() {
        LessonState::Cancelled
    } else if e.kind == "EXAM" {
        LessonState::Exam
    } else if e.kind == "EVENT" {
        LessonState::Event
    } else if e.is_changed() {
        LessonState::Changed
    } else {
        LessonState::Regular
    }
}

pub(crate) fn names(e: &TimetableEntry, kind: &str) -> String {
    e.elements(kind)
        .iter()
        .map(|x| x.short_name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn long_names(e: &TimetableEntry, kind: &str) -> String {
    e.elements(kind)
        .iter()
        .map(|x| {
            if x.long_name.is_empty() {
                x.short_name.as_str()
            } else {
                x.long_name.as_str()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn subject_short(e: &TimetableEntry) -> String {
    let s = names(e, "SUBJECT");
    if !s.is_empty() {
        return s;
    }
    e.name
        .clone()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| e.lesson_text.clone())
}

pub fn subject_long(e: &TimetableEntry) -> String {
    let s = long_names(e, "SUBJECT");
    if !s.is_empty() {
        return s;
    }
    subject_short(e)
}

/// Names of the signed-in teacher (short and long). In their own lessons the cells
/// show the class instead of the teacher's own name.
static OWN_TEACHER: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn set_own_teacher(names: Vec<String>) {
    if let Ok(mut n) = OWN_TEACHER.lock() {
        *n = names.into_iter().filter(|x| !x.is_empty()).collect();
    }
}

fn is_own_lesson(e: &TimetableEntry) -> bool {
    let Ok(own) = OWN_TEACHER.lock() else { return false };
    !own.is_empty()
        && e.elements("TEACHER")
            .iter()
            .any(|t| own.iter().any(|o| *o == t.short_name || *o == t.long_name))
}

/// Cell lines like the official app: teacher / subject / room. Returns whether the
/// first line is the teacher, and whether it is a removed teacher (a substitution
/// without a replacement: shown crossed out). In the signed-in teacher's own lessons:
/// class / subject / room.
fn cell_lines(e: &TimetableEntry) -> (String, String, String, bool, bool) {
    let own = is_own_lesson(e);
    let teacher = if own { names(e, "CLASS") } else { names(e, "TEACHER") };
    if teacher.is_empty() && !own {
        let removed: Vec<&str> = e.removed_elements("TEACHER").iter().map(|x| x.short_name.as_str()).collect();
        if !removed.is_empty() {
            let mut room = names(e, "ROOM");
            if room.is_empty() {
                room = names(e, "CLASS");
            }
            return (removed.join(", "), subject_short(e), room, true, true);
        }
    }
    let subject = subject_short(e);
    let mut room = names(e, "ROOM");
    if room.is_empty() {
        room = names(e, "CLASS");
    }
    if teacher.is_empty() {
        let extra = if e.lesson_text.is_empty() {
            names(e, "CLASS")
        } else {
            e.lesson_text.clone()
        };
        (subject, extra, room, false, false)
    } else {
        (teacher, subject, room, true, false)
    }
}

/// A replaced element (substitute teacher, new room), shown as a chip like the official app.
fn added(e: &TimetableEntry, kind: &str) -> bool {
    !e.removed_elements(kind).is_empty()
        || e.elements(kind)
            .iter()
            .any(|x| matches!(x.status.as_str(), "ADDED" | "SUBSTITUTED"))
}

/// "Donath (Don)": the full name WebUntis gives students, plus the short code used in
/// the timetable grid.
fn full_names(elements: Vec<&untis_core::EntryElement>) -> String {
    elements
        .iter()
        .map(|x| {
            if x.long_name.is_empty() || x.long_name == x.short_name {
                x.short_name.clone()
            } else {
                format!("{} ({})", x.long_name, x.short_name)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn removed_names(e: &TimetableEntry, kind: &str) -> String {
    e.removed_elements(kind)
        .iter()
        .map(|x| {
            if x.long_name.is_empty() {
                x.short_name.as_str()
            } else {
                x.long_name.as_str()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Rooms show their short name (the long one is often just "Klassenraum").
fn long_or_short_rooms(e: &TimetableEntry) -> String {
    let rooms = names(e, "ROOM");
    if rooms.is_empty() {
        names(e, "CLASS")
    } else {
        rooms
    }
}

fn cell_note(e: &TimetableEntry) -> String {
    [
        e.substitution_text.as_str(),
        e.lesson_info.as_deref().unwrap_or(""),
        e.lesson_text.as_str(),
    ]
    .iter()
    .map(|s| s.trim())
    .find(|s| !s.is_empty())
    .unwrap_or("")
    .to_string()
}

fn span_m(start: i32, end: i32) -> String {
    format!(
        "{:02}:{:02}–{:02}:{:02}",
        start / 60,
        start % 60,
        end / 60,
        end % 60
    )
}

pub fn has_homework(e: &TimetableEntry) -> bool {
    e.icons
        .iter()
        .any(|i| i.to_ascii_uppercase().contains("HOMEWORK"))
}

pub fn has_info(e: &TimetableEntry) -> bool {
    e.lesson_info
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
        || !e.notes_all.trim().is_empty()
        || e.texts.iter().any(|t| !t.text.trim().is_empty())
}

/// Assigns side-by-side lanes to overlapping entries of one day: returns (x, w) per entry.
fn lanes(times: &[(i32, i32)]) -> Vec<(f32, f32)> {
    let mut order: Vec<usize> = (0..times.len()).collect();
    order.sort_by_key(|&i| (times[i].0, times[i].1));
    let mut result = vec![(0.0, 1.0); times.len()];
    let mut cluster: Vec<usize> = Vec::new();
    let mut cluster_end = i32::MIN;
    let flush = |cluster: &mut Vec<usize>, result: &mut Vec<(f32, f32)>| {
        // greedy column assignment inside the cluster
        let mut col_end: Vec<i32> = Vec::new();
        let mut col_of = Vec::new();
        for &i in cluster.iter() {
            let c = match col_end.iter().position(|&end| end <= times[i].0) {
                Some(c) => c,
                None => {
                    col_end.push(i32::MIN);
                    col_end.len() - 1
                }
            };
            col_end[c] = times[i].1;
            col_of.push((i, c));
        }
        // Like the official app: the first lesson stays wide, parallel ones become
        // narrow strips on the right (tap them to see details).
        let n = col_end.len().max(1);
        let narrow = if n > 1 {
            (0.22f32).min(0.5 / (n - 1) as f32)
        } else {
            0.0
        };
        let wide = 1.0 - narrow * (n - 1) as f32;
        for (i, c) in col_of {
            result[i] = if c == 0 {
                (0.0, wide)
            } else {
                (wide + narrow * (c - 1) as f32, narrow)
            };
        }
        cluster.clear();
    };
    for i in order {
        if !cluster.is_empty() && times[i].0 >= cluster_end {
            flush(&mut cluster, &mut result);
            cluster_end = i32::MIN;
        }
        cluster_end = cluster_end.max(times[i].1);
        cluster.push(i);
    }
    flush(&mut cluster, &mut result);
    result
}

/// A timed entry that takes the whole day (a trip, an exchange, a project day): seven
/// hours or more, or from early morning into the evening. Shown in the day's header
/// rather than as a lesson cell, and it does not stretch the grid or add weekend columns.
pub fn is_all_day(e: &TimetableEntry) -> bool {
    let Some(d) = e.duration.as_ref() else { return false };
    let (s, t) = (minutes(d.start.time()), minutes(d.end.time()));
    t - s >= 7 * 60 || (s <= 6 * 60 && t >= 18 * 60) || d.end.date() > d.start.date()
}

/// What an all-day entry is called: its name, its text, else its subject.
fn all_day_label(e: &TimetableEntry) -> String {
    [e.name.clone().unwrap_or_default(), e.lesson_text.clone(), subject_long(e), e.substitution_text.clone()]
        .into_iter()
        .map(|x| x.trim().to_string())
        .find(|x| !x.is_empty())
        .unwrap_or_default()
}

pub fn week_vm(
    tt: &Timetable,
    grid: &[TimegridDay],
    monday: NaiveDate,
    today: NaiveDate,
    tr: &Tr,
) -> WeekVm {
    // Weekend days only if they have lessons (an all-day trip or event does not count).
    let has_lessons = |d: NaiveDate| {
        tt.days
            .iter()
            .any(|day| day.date == d && day.grid_entries.iter().any(|e| e.duration.is_some() && !is_all_day(e)))
    };
    let ndays = if has_lessons(monday + Days::new(6)) {
        7
    } else if has_lessons(monday + Days::new(5)) {
        6
    } else {
        5
    };

    let mut days = Vec::new();
    let mut lessons = Vec::new();
    let mut entries = Vec::new();
    let mut today_index = -1;
    let mut gmin = i32::MAX;
    let mut gmax = i32::MIN;

    for i in 0..ndays {
        let date = monday + Days::new(i as u64);
        if date == today {
            today_index = i as i32;
        }
        let day = tt.days.iter().find(|d| d.date == date);
        let holiday = day
            .and_then(|d| d.back_entries.iter().find(|e| e.kind == "HOLIDAY"))
            .map(|e| e.name.clone().unwrap_or_else(|| tr.holiday.clone()))
            .unwrap_or_default();
        let event = day
            .map(|d| {
                let mut names: Vec<String> = d
                    .day_entries
                    .iter()
                    .filter_map(|e| e.name.clone().or(Some(e.lesson_text.clone())))
                    .chain(d.grid_entries.iter().filter(|e| is_all_day(e)).map(all_day_label))
                    .filter(|n| !n.is_empty())
                    .collect();
                names.dedup();
                names.join(", ")
            })
            .unwrap_or_default();
        days.push(DayHeader {
            long: ss(tr.date_long(date)),
            weekday: ss(tr.weekday(date)),
            date: ss(format!("{}.{}.", date.day(), date.month())),
            today: date == today,
            holiday: ss(holiday),
            event: ss(event),
        });

        let Some(day) = day else { continue };
        let grid_entries: Vec<&TimetableEntry> = day
            .grid_entries
            .iter()
            .filter(|e| e.duration.is_some() && !is_all_day(e))
            .collect();
        let times: Vec<(i32, i32)> = grid_entries
            .iter()
            .map(|e| {
                let d = e.duration.as_ref().unwrap();
                (minutes(d.start.time()), minutes(d.end.time()))
            })
            .collect();
        let layout = lanes(&times);
        for ((e, (start, end)), (x, w)) in grid_entries.into_iter().zip(times).zip(layout) {
            gmin = gmin.min(start);
            gmax = gmax.max(end);
            let (l1, l2, l3, teacher_first, l1_removed) = cell_lines(e);
            lessons.push(Lesson {
                key: entries.len() as i32,
                day: i as i32,
                start,
                end,
                x,
                w,
                line1: ss(&l1),
                line2: ss(&l2),
                line3: ss(&l3),
                line1_removed: l1_removed,
                line1_added: !l1_removed && if teacher_first {
                    added(e, "TEACHER")
                } else {
                    added(e, "SUBJECT")
                },
                line2_added: teacher_first && added(e, "SUBJECT"),
                line3_added: added(e, "ROOM") || (names(e, "ROOM").is_empty() && added(e, "CLASS")),
                time_text: ss(span_m(start, end)),
                title: ss(subject_long(e)),
                teacher: ss(long_names(e, "TEACHER")),
                teacher_old: ss(removed_names(e, "TEACHER")),
                room: ss(long_or_short_rooms(e)),
                room_old: ss(removed_names(e, "ROOM")),
                note: ss(cell_note(e)),
                color: hex_color(e.color.as_deref()),
                state: lesson_state(e),
                homework: has_homework(e),
                info: has_info(e),
            });
            entries.push(e.clone());
        }
    }

    // Periods from the school's time grid (Monday), else from the lessons.
    let units = grid
        .iter()
        .find(|d| d.day == 2)
        .or(grid.first())
        .map(|d| d.time_units.clone())
        .unwrap_or_default();
    let periods: Vec<Period> = units
        .iter()
        .enumerate()
        .map(|(i, u)| {
            let next_start = units.get(i + 1).map(|n| n.start_time);
            let (s, e) = (minutes(u.start_time), minutes(u.end_time));
            gmin = gmin.min(s);
            gmax = gmax.max(e);
            Period {
                label: ss(&u.name),
                start: s,
                end: e,
                end_text: ss(if next_start == Some(u.end_time) {
                    String::new()
                } else {
                    hm(u.end_time)
                }),
                start_text: ss(hm(u.start_time)),
            }
        })
        .collect();
    if gmin == i32::MAX {
        gmin = 8 * 60;
        gmax = 14 * 60;
    }

    WeekVm {
        days,
        periods,
        lessons,
        grid_start: gmin - 5,
        grid_end: gmax + 5,
        today_index,
        entries,
    }
}

// ---------------------------------------------------------------------------
// Lesson detail
// ---------------------------------------------------------------------------

fn item(kind: DetailKind, label: &str, value: impl Into<String>, tone: Tone) -> DetailItem {
    DetailItem {
        kind,
        label: ss(label),
        value: ss(value.into()),
        tone,
        badge: SharedString::new(),
        nav: false,
    }
}

fn status_of(e: &TimetableEntry, tr: &Tr) -> (String, Tone) {
    match lesson_state(e) {
        LessonState::Cancelled => (tr.cancelled.clone(), Tone::Bad),
        LessonState::Exam => (tr.exam.clone(), Tone::Warn),
        LessonState::Event => (tr.event.clone(), Tone::Info),
        LessonState::Changed => {
            if !e.removed_elements("TEACHER").is_empty() {
                (tr.substitution.clone(), Tone::Changed)
            } else if !e.removed_elements("ROOM").is_empty() {
                (tr.room_change.clone(), Tone::Changed)
            } else {
                (tr.changed.clone(), Tone::Changed)
            }
        }
        LessonState::Regular => (String::new(), Tone::Neutral),
    }
}

/// Lesson detail. Without `detail` it shows what the timetable entry already knows.
pub fn detail_vm(e: &TimetableEntry, detail: Option<&CalendarDetail>, tr: &Tr) -> LessonDetail {
    let d = e.duration.as_ref().expect("grid entries have a duration");
    let date = d.start.date();
    let (status, status_tone) = status_of(e, tr);
    let c = detail.and_then(|d| d.calendar_entries.first());
    let mut items = Vec::new();

    if !e.substitution_text.is_empty() {
        items.push(item(
            DetailKind::Substitution,
            &tr.substitution_text,
            &e.substitution_text,
            Tone::Changed,
        ));
    }
    let exam_name = c
        .and_then(|c| c.exam.as_ref())
        .and_then(|x| x.get("name").and_then(|n| n.as_str()).map(str::to_string))
        .or_else(|| (e.kind == "EXAM").then(|| e.lesson_info.clone().unwrap_or_default()));
    if let Some(name) = exam_name {
        items.push(item(
            DetailKind::Exam,
            &tr.exam,
            if name.is_empty() {
                subject_short(e)
            } else {
                name
            },
            Tone::Warn,
        ));
    }
    let info = c
        .and_then(|c| c.lesson_info.clone())
        .or_else(|| e.lesson_info.clone())
        .map(|s| strip_html(&s))
        .filter(|s| !s.trim().is_empty());
    if let Some(info) = info {
        items.push(item(DetailKind::Info, &tr.info, info, Tone::Neutral));
    }

    if let Some(c) = c {
        // Lesson topic; for double periods list each period's topic if they differ.
        let singles: Vec<&str> = c
            .single_entries
            .iter()
            .filter_map(|s| s.teaching_content.as_deref())
            .filter(|t| !t.trim().is_empty())
            .collect();
        let topic = if singles.len() > 1 && singles.windows(2).any(|w| w[0] != w[1]) {
            c.single_entries
                .iter()
                .filter_map(|s| {
                    let t = s.teaching_content.as_deref()?.trim();
                    (!t.is_empty()).then(|| {
                        format!(
                            "{}: {t}",
                            span(s.start_date_time.time(), s.end_date_time.time())
                        )
                    })
                })
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            c.teaching_content.clone().unwrap_or_default()
        };
        if !topic.trim().is_empty() {
            items.push(item(
                DetailKind::Content,
                &tr.lesson_topic,
                topic.trim(),
                Tone::Neutral,
            ));
        }
        // Like the official app: one "Homework" row with a count, opening a sub-page.
        let count = c.homeworks.len() + c.homeworks_given.len();
        let mut hw = item(DetailKind::Homework, &tr.homework, "", Tone::Neutral);
        hw.badge = ss(count.to_string());
        hw.nav = true;
        items.push(hw);
        if let Some(notes) = c
            .notes_all
            .as_deref()
            .map(strip_html)
            .filter(|v| !v.trim().is_empty())
        {
            items.push(item(DetailKind::Notes, &tr.notes, notes, Tone::Neutral));
        }
        if let Some(notes) = c
            .notes_staff
            .as_deref()
            .map(strip_html)
            .filter(|v| !v.trim().is_empty())
        {
            items.push(item(DetailKind::Notes, &tr.notes_staff, notes, Tone::Neutral));
        }
        if let Some(v) = c.video_call.as_ref().filter(|v| v.is_active && !v.video_call_url.is_empty()) {
            items.push(item(DetailKind::Info, &tr.video_call, &v.video_call_url, Tone::Info));
        }
        if let Some(st) = c
            .subst_text
            .as_deref()
            .map(strip_html)
            .filter(|v| !v.trim().is_empty() && *v != e.substitution_text)
        {
            items.push(item(
                DetailKind::Substitution,
                &tr.substitution_text,
                st,
                Tone::Changed,
            ));
        }
    } else if !e.notes_all.trim().is_empty() {
        items.push(item(
            DetailKind::Notes,
            &tr.notes,
            strip_html(&e.notes_all),
            Tone::Neutral,
        ));
    }

    let classes = c
        .map(|c| {
            c.klasses
                .iter()
                .map(|k| k.display_name.clone())
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| names(e, "CLASS").replace(", ", " | "));
    LessonDetail {
        title: ss(format!(
            "{} | {}",
            tr.weekday(date),
            date.format("%d.%m.%y")
        )),
        subtitle: ss(span(d.start.time(), d.end.time())),
        color: hex_color(e.color.as_deref()),
        heading: ss(join_nonempty(&[&classes, &e.lesson_text], " | ")),
        subject: ss(subject_long(e)),
        status: ss(status),
        status_tone,
        // The detail's rooms when it has them (a teacher may have just changed it).
        room: ss(c
            .map(|c| c.rooms.iter().map(|r| r.display_name.clone()).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", "))
            .filter(|r| !r.is_empty())
            .unwrap_or_else(|| long_or_short_rooms(e))),
        room_old: ss(removed_names(e, "ROOM")),
        teacher: ss(full_names(e.elements("TEACHER"))),
        teacher_old: ss(full_names(e.removed_elements("TEACHER"))),
        items: model(items),
    }
}

// ---------------------------------------------------------------------------
// Home
// ---------------------------------------------------------------------------

pub struct HomeVm {
    pub lessons: Vec<HomeLesson>,
    /// Index = `HomeLesson.action`.
    pub entries: Vec<TimetableEntry>,
    pub empty: String,
}

fn home_lesson(
    e: &TimetableEntry,
    section: String,
    badge: (String, Tone),
    action: usize,
) -> HomeLesson {
    let d = e.duration.as_ref().unwrap();
    let (l1, l2, l3, _, l1_removed) = cell_lines(e);
    HomeLesson {
        section: ss(section),
        line1: ss(l1),
        line1_removed: l1_removed,
        line2: ss(l2),
        line3: ss(l3),
        start: ss(hm(d.start.time())),
        end: ss(hm(d.end.time())),
        color: hex_color(e.color.as_deref()),
        state: lesson_state(e),
        badge: ss(badge.0),
        action: action as i32,
    }
}

/// "Today | My timetable": remaining lessons today, then the next school day's start.
pub fn home_vm(
    today: &[TimetableEntry],
    next: Option<(NaiveDate, &[TimetableEntry])>,
    now: NaiveDateTime,
    tr: &Tr,
) -> HomeVm {
    let sorted = |list: &[TimetableEntry]| {
        let mut v: Vec<TimetableEntry> = list
            .iter()
            .filter(|e| e.duration.is_some())
            .cloned()
            .collect();
        v.sort_by_key(|e| e.duration.as_ref().unwrap().start);
        v
    };
    let mut lessons = Vec::new();
    let mut entries = Vec::new();
    for e in sorted(today)
        .into_iter()
        .filter(|e| e.duration.as_ref().unwrap().end > now)
    {
        let d = e.duration.as_ref().unwrap();
        let mut badge = status_of(&e, tr);
        if badge.0.is_empty() && d.start <= now {
            badge = (tr.now.clone(), Tone::Info);
        }
        lessons.push(home_lesson(&e, String::new(), badge, entries.len()));
        entries.push(e);
    }
    let empty = if lessons.is_empty() {
        tr.no_more_lessons.clone()
    } else {
        String::new()
    };
    if let Some((date, list)) = next {
        let label = if date == now.date() + Days::new(1) {
            tr.tomorrow.clone()
        } else {
            tr.date(date)
        };
        for (i, e) in sorted(list).into_iter().take(3).enumerate() {
            let section = if i == 0 { label.clone() } else { String::new() };
            lessons.push(home_lesson(&e, section, status_of(&e, tr), entries.len()));
            entries.push(e);
        }
    }
    HomeVm {
        lessons,
        entries,
        empty,
    }
}

// ---------------------------------------------------------------------------
// Lists
// ---------------------------------------------------------------------------

/// Homework list with a checklist. `done` holds ids ticked off on this device; the row
/// action is the homework id (toggle) and opens its first attachment on tap.
/// Homework of one lesson: due in it, then given in it.
pub fn lesson_homework_rows(
    detail: Option<&CalendarDetail>,
    done: &std::collections::BTreeSet<i64>,
    tr: &Tr,
) -> Vec<Row> {
    let Some(c) = detail.and_then(|d| d.calendar_entries.first()) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (section, list) in [
        (&tr.due_this_lesson, &c.homeworks),
        (&tr.given_this_lesson, &c.homeworks_given),
    ] {
        for (i, h) in list.iter().enumerate() {
            let mut r = row();
            if i == 0 {
                r.section = ss(section);
            }
            r.title = ss(h.text.trim());
            r.body = ss(h.remark.as_deref().unwrap_or("").trim());
            r.meta = ss(join_nonempty(
                &[
                    &h.date_time
                        .map(|d| Tr::x(&tr.given_on, &tr.date_short(d.date())))
                        .unwrap_or_default(),
                    &h.due_date_time
                        .map(|d| Tr::x(&tr.due_on, &tr.date_short(d.date())))
                        .unwrap_or_default(),
                ],
                " · ",
            ));
            r.checkable = true;
            r.checked = h.completed || done.contains(&h.id);
            r.action = h.id as i32;
            rows.push(r);
        }
    }
    rows
}

/// Open homework of one subject, from the homework list.
pub fn pending_homework_rows(
    hw: &HomeworkData,
    subject: &str,
    done: &std::collections::BTreeSet<i64>,
    today: NaiveDate,
    tr: &Tr,
) -> Vec<Row> {
    let mut only = hw.clone();
    only.homeworks.retain(|h| {
        h.due_date >= today
            && !h.completed
            && !done.contains(&h.id)
            && hw
                .subject_of(h)
                .is_some_and(|s| s.eq_ignore_ascii_case(subject))
    });
    homework_rows(&only, done, today, tr)
}

pub fn homework_rows(
    hw: &HomeworkData,
    done: &std::collections::BTreeSet<i64>,
    today: NaiveDate,
    tr: &Tr,
) -> Vec<Row> {
    let mut items: Vec<_> = hw.homeworks.iter().collect();
    // Upcoming ascending, then past descending.
    items.sort_by_key(|h| {
        let upcoming = h.due_date >= today;
        (
            !upcoming,
            if upcoming {
                h.due_date.num_days_from_ce()
            } else {
                -h.due_date.num_days_from_ce()
            },
        )
    });
    let mut rows = Vec::new();
    let mut last_section = String::new();
    for h in items {
        let section = if h.due_date >= today {
            Tr::x(&tr.due_on, &tr.rel_date_inline(h.due_date, today))
        } else {
            tr.earlier.clone()
        };
        let mut r = row();
        if section != last_section {
            r.section = ss(&section);
            last_section = section;
        }
        r.title = ss(hw.subject_of(h).unwrap_or_default());
        r.meta = ss(join_nonempty(
            &[
                &Tr::x(&tr.given_on, &tr.date_short(h.date)),
                hw.teacher_of(h).unwrap_or_default(),
                &if h.due_date < today {
                    Tr::x(&tr.due_on, &tr.date_short(h.due_date))
                } else {
                    String::new()
                },
            ],
            " · ",
        ));
        r.body = ss(join_nonempty(&[h.text.trim(), h.remark.trim()], "\n"));
        let is_done = h.completed || done.contains(&h.id);
        r.checkable = true;
        r.checked = is_done;
        r.action = h.id as i32;
        if h.due_date >= today && !is_done && (h.due_date - today).num_days() <= 1 {
            r.badge = ss(tr.rel_date(h.due_date, today));
            r.tone = Tone::Warn;
        }
        if !h.attachments.is_empty() {
            r.subtitle = ss(format!(
                "{}: {}",
                tr.attachment,
                h.attachments
                    .iter()
                    .map(|a| a.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        r.muted = h.due_date < today || is_done;
        rows.push(r);
    }
    rows
}

pub fn classreg_rows(events: &[ClassRegEvent], tr: &Tr) -> Vec<Row> {
    let mut items: Vec<_> = events.iter().collect();
    items.sort_by_key(|e| std::cmp::Reverse((e.create_date, e.create_time)));
    let mut rows = Vec::new();
    let mut last_month = None;
    for e in items {
        let mut r = row();
        let month = (e.create_date.year(), e.create_date.month0());
        if last_month != Some(month) {
            r.section = ss(format!(
                "{} {}",
                tr.months[e.create_date.month0() as usize],
                e.create_date.year()
            ));
            last_month = Some(month);
        }
        let title = e
            .event_reason_name
            .clone()
            .or(e.category_name.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| tr.entry.clone());
        r.title = ss(title);
        let when = match e.create_time {
            Some(t) => format!("{} · {}", tr.date(e.create_date), hm(t)),
            None => tr.date(e.create_date),
        };
        r.meta = ss(when);
        r.subtitle = ss(join_nonempty(
            &[e.subject_name.as_deref().unwrap_or(""), &e.creator_name],
            " · ",
        ));
        r.body = ss(e.text.trim());
        if e.elem_type == "CLASS" {
            r.badge = ss(&tr.class_entry);
            r.tone = Tone::Info;
        }
        rows.push(r);
    }
    rows
}

pub fn exams_rows(exams: &[Exam], today: NaiveDate, tr: &Tr) -> Vec<Row> {
    let mut up: Vec<_> = exams.iter().filter(|e| e.exam_date >= today).collect();
    let mut past: Vec<_> = exams.iter().filter(|e| e.exam_date < today).collect();
    up.sort_by_key(|e| (e.exam_date, e.start_time));
    past.sort_by_key(|e| std::cmp::Reverse((e.exam_date, e.start_time)));
    let mut rows = Vec::new();
    for (section, list, muted) in [(&tr.upcoming, up, false), (&tr.past, past, true)] {
        for (i, e) in list.into_iter().enumerate() {
            let mut r = row();
            if i == 0 {
                r.section = ss(section);
            }
            r.meta = ss(format!(
                "{} · {}",
                tr.rel_date(e.exam_date, today),
                span(e.start_time, e.end_time)
            ));
            r.title = ss(crate::features::exam_title(e));
            r.subtitle = ss(join_nonempty(
                &[&e.exam_type, &e.teachers.join(", "), &e.rooms.join(", ")],
                " · ",
            ));
            r.body = ss(e.text.trim());
            if !e.grade.is_empty() {
                r.badge = ss(Tr::x(&tr.grade, &e.grade));
                r.tone = Tone::Info;
            } else if e.exam_date >= today {
                r.badge = ss(tr.countdown(e.exam_date, today));
                r.tone = if (e.exam_date - today).num_days() <= 3 {
                    Tone::Warn
                } else {
                    Tone::Neutral
                };
            }
            r.muted = muted;
            rows.push(r);
        }
    }
    rows
}

/// A grading scale: which mark is best and which is worst. Marks are numbers on the
/// scale (WebUntis `markDisplayValue`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GradeScale {
    /// 1 (best) to 6: Germany.
    OneToSix,
    /// 1 (best) to 5: Austria, Czechia, Slovakia.
    OneToFive,
    /// 5 (best) to 1: Hungary, Slovenia, Croatia, Russia.
    FiveToOne,
    /// 6 (best) to 1: Switzerland, Poland, Norway.
    SixToOne,
    /// 10 (best) to 1: Italy, Netherlands, Romania, Spain, Brazil, Finland.
    TenToOne,
    /// 12 (best) to 1: Ukraine.
    TwelveToOne,
    /// 15 (best) to 0 points: German upper school.
    Points15,
    /// 20 (best) to 0: France, Portugal.
    TwentyToZero,
    /// 100 (best) to 0: percentages.
    Percent,
}

impl GradeScale {
    pub const ALL: [GradeScale; 9] = [
        Self::OneToSix,
        Self::OneToFive,
        Self::FiveToOne,
        Self::SixToOne,
        Self::TenToOne,
        Self::TwelveToOne,
        Self::Points15,
        Self::TwentyToZero,
        Self::Percent,
    ];

    /// (best, worst)
    pub fn ends(self) -> (f64, f64) {
        match self {
            Self::OneToSix => (1.0, 6.0),
            Self::OneToFive => (1.0, 5.0),
            Self::FiveToOne => (5.0, 1.0),
            Self::SixToOne => (6.0, 1.0),
            Self::TenToOne => (10.0, 1.0),
            Self::TwelveToOne => (12.0, 1.0),
            Self::Points15 => (15.0, 0.0),
            Self::TwentyToZero => (20.0, 0.0),
            Self::Percent => (100.0, 0.0),
        }
    }

    /// Language-neutral label, best first ("1–6", "6–1", "15–0").
    pub fn label(self) -> String {
        let (b, w) = self.ends();
        format!("{b}–{w}")
    }

    pub fn contains(self, v: f64) -> bool {
        let (b, w) = self.ends();
        v >= b.min(w) && v <= b.max(w)
    }

    /// 0.0 for the best mark, 1.0 for the worst; `None` outside the scale.
    pub fn badness(self, v: f64) -> Option<f64> {
        let (b, w) = self.ends();
        self.contains(v).then(|| (v - b) / (w - b))
    }

    /// Whether `a` is better than `b`.
    pub fn better(self, a: f64, b: f64) -> bool {
        let (best, worst) = self.ends();
        if best < worst { a < b } else { a > b }
    }

    /// Whole marks for the "add a possible mark" buttons, best first. Long scales get
    /// a coarser step so the buttons stay few.
    pub fn buttons(self) -> Vec<f64> {
        let (b, w) = self.ends();
        let step = match self {
            Self::Percent => 10.0,
            Self::TwentyToZero | Self::Points15 => 1.0,
            _ => 1.0,
        };
        let n = ((b - w).abs() / step).round() as usize;
        let dir = if w > b { step } else { -step };
        (0..=n).map(|i| b + dir * i as f64).collect()
    }

    /// Colour for a mark: the best 30% good, then info, warn, and the worst 30% bad.
    /// (On 1–6: up to 2.5 good, 3.5 info, 4.5 warn, worse bad.)
    pub fn tone(self, v: f64) -> Tone {
        match self.badness(v) {
            None => Tone::Neutral,
            Some(q) if q <= 0.3 + 1e-9 => Tone::Good,
            Some(q) if q <= 0.5 + 1e-9 => Tone::Info,
            Some(q) if q <= 0.7 + 1e-9 => Tone::Warn,
            Some(_) => Tone::Bad,
        }
    }

    /// The likely scale for this school: from the marks themselves (a mark the
    /// locale's usual scale can't hold rules it out), else the usual scale of the
    /// app's locale ("de-CH" → 6–1, "pl" → 6–1, "fr" → 20–0, …).
    pub fn guess(marks: &[f64], locale: &str) -> Self {
        let lang = locale.split(['_', '-', '.']).next().unwrap_or("").to_lowercase();
        let region = locale
            .split(['_', '-', '.'])
            .nth(1)
            .unwrap_or("")
            .to_uppercase();
        let by_locale = match (lang.as_str(), region.as_str()) {
            (_, "CH") => Self::SixToOne,
            ("de", "AT") => Self::OneToFive,
            ("de", _) => Self::OneToSix,
            ("cs" | "sk", _) => Self::OneToFive,
            ("hu" | "sl" | "hr" | "sr" | "bs" | "ru", _) => Self::FiveToOne,
            ("pl" | "nb" | "no" | "nn", _) => Self::SixToOne,
            ("uk", _) => Self::TwelveToOne,
            ("fr", _) => Self::TwentyToZero,
            ("pt", "BR") => Self::TenToOne,
            ("pt", _) => Self::TwentyToZero,
            ("it" | "nl" | "ro" | "es" | "fi", _) => Self::TenToOne,
            ("tr" | "zh" | "ja" | "ko", _) => Self::Percent,
            _ => Self::OneToSix,
        };
        if marks.iter().all(|m| by_locale.contains(*m)) {
            return by_locale;
        }
        // Some mark doesn't fit: the smallest scale (of the same direction family
        // first) that holds them all.
        let high_best = {
            let (b, w) = by_locale.ends();
            b > w
        };
        let fits = |s: &GradeScale| marks.iter().all(|m| s.contains(*m));
        // German schools that go past 6 use the upper-school points (0–15).
        let preferred: &[GradeScale] = if lang == "de" { &[Self::Points15] } else { &[] };
        let same_direction = Self::ALL.iter().filter(|s| {
            let (b, w) = s.ends();
            (b > w) == high_best
        });
        preferred
            .iter()
            .chain(same_direction)
            .chain(Self::ALL.iter())
            .find(|s| fits(s))
            .copied()
            .unwrap_or(Self::Percent)
    }
}

pub fn grades_rows(grades: &[GradeEntry], scale: GradeScale, tr: &Tr) -> Vec<Row> {
    let mut by_subject: BTreeMap<&str, Vec<&GradeEntry>> = BTreeMap::new();
    for g in grades {
        by_subject.entry(g.subject.as_str()).or_default().push(g);
    }
    let mut rows = Vec::new();
    for (subject, mut list) in by_subject {
        list.sort_by_key(|g| std::cmp::Reverse(g.grade.date));
        let values: Vec<f64> = list
            .iter()
            .filter_map(|g| g.grade.mark.as_ref())
            .map(|m| m.mark_display_value)
            .filter(|v| *v > 0.0)
            .collect();
        let section = if values.is_empty() {
            subject.to_string()
        } else {
            let avg = values.iter().sum::<f64>() / values.len() as f64;
            format!("{subject} · {}", Tr::x(&tr.average, &tr.number(avg)))
        };
        for (i, g) in list.into_iter().enumerate() {
            let mut r = row();
            if i == 0 {
                r.section = ss(&section);
            }
            let exam = g.grade.exam.as_ref();
            r.title = ss(exam
                .map(|e| e.name.clone())
                .filter(|n| !n.is_empty())
                .or(g.grade.exam_type.as_ref().map(|t| t.longname.clone()))
                .unwrap_or_else(|| subject.to_string()));
            r.meta = ss(tr.date(exam.and_then(|e| e.date).unwrap_or(g.grade.date)));
            r.subtitle = ss(g
                .grade
                .exam_type
                .as_ref()
                .map(|t| t.longname.clone())
                .unwrap_or_default());
            r.body = ss(g.grade.text.trim());
            match g.grade.mark.as_ref() {
                Some(m) if m.mark_display_value > 0.0 => {
                    r.badge = ss(&m.name);
                    r.tone = scale.tone(m.mark_display_value);
                }
                _ => {
                    r.badge = ss(&tr.no_grade);
                    r.muted = true;
                }
            }
            rows.push(r);
        }
    }
    rows
}

/// Periods of the time grid an absence overlaps (whole days count every period).
fn missed_periods(a: &untis_core::Absence, grid: &[TimegridDay]) -> usize {
    let units_on = |d: NaiveDate| {
        // TimegridDay.day: 1 = Sunday .. 7 = Saturday
        let wd = d.weekday().num_days_from_sunday() as i64 + 1;
        grid.iter()
            .find(|g| g.day == wd)
            .map(|g| g.time_units.as_slice())
            .unwrap_or(&[])
    };
    let mut n = 0;
    for d in a.start_date.iter_days().take_while(|d| *d <= a.end_date) {
        let from = if d == a.start_date {
            a.start_time
        } else {
            NaiveTime::MIN
        };
        let to = if d == a.end_date {
            a.end_time
        } else {
            NaiveTime::from_hms_opt(23, 59, 0).unwrap()
        };
        n += units_on(d)
            .iter()
            .filter(|u| u.start_time < to && u.end_time > from)
            .count();
    }
    n
}

/// Absences per weekday (Mon–Fri) for the chart above the list.
pub fn absence_chart(data: &AbsenceData, tr: &Tr) -> Vec<crate::ChartBar> {
    let mut per_day = [0i32; 5];
    for a in &data.absences {
        let wd = a.start_date.weekday().num_days_from_monday() as usize;
        if wd < 5 {
            per_day[wd] += 1;
        }
    }
    let max = (*per_day.iter().max().unwrap_or(&0)).max(1) as f32;
    per_day
        .iter()
        .enumerate()
        .map(|(i, n)| crate::ChartBar {
            label: ss(&tr.weekdays[i]),
            value: *n,
            frac: *n as f32 / max,
        })
        .collect()
}

pub fn absences_rows(data: &AbsenceData, grid: &[TimegridDay], tr: &Tr) -> Vec<Row> {
    let mut items: Vec<_> = data.absences.iter().collect();
    items.sort_by_key(|a| std::cmp::Reverse((a.start_date, a.start_time)));
    let excused = items.iter().filter(|a| a.is_excused).count();
    let open = items
        .iter()
        .filter(|a| {
            !a.is_excused
                && a.excuse_status
                    .as_deref()
                    .is_none_or(|s| s.is_empty() || s.contains("offen") || s.contains("open"))
        })
        .count();
    let unexcused = items.len() - excused - open;
    let mut rows = Vec::new();
    if !items.is_empty() {
        let mut r = row();
        r.section = ss(&tr.summary);
        r.title = ss(Tr::x(&tr.absences_total, &items.len().to_string()));
        r.subtitle = ss(format!(
            "{excused} {} · {unexcused} {} · {open} {}",
            tr.excused, tr.unexcused, tr.open
        ));
        let periods: usize = items.iter().map(|a| missed_periods(a, grid)).sum();
        if periods > 0 {
            r.body = ss(Tr::x(&tr.missed_periods, &periods.to_string()));
        }
        rows.push(r);
    }
    for (i, a) in items.into_iter().enumerate() {
        let mut r = row();
        if i == 0 {
            r.section = ss(&tr.school_year);
        }
        r.meta = ss(if a.start_date == a.end_date {
            tr.date(a.start_date)
        } else {
            format!(
                "{} – {}",
                tr.date_short(a.start_date),
                tr.date_short(a.end_date)
            )
        });
        r.title = ss(span(a.start_time, a.end_time));
        r.subtitle = ss(join_nonempty(&[&a.reason, &a.created_user], " · "));
        r.body = ss(a.text.trim());
        let status = a.excuse_status.clone().filter(|s| !s.is_empty());
        if a.is_excused {
            r.badge = ss(status.unwrap_or_else(|| tr.excused.clone()));
            r.tone = Tone::Good;
        } else {
            let label = status.unwrap_or_else(|| tr.open.clone());
            r.tone = if label.contains("nicht") || label.contains("un") {
                Tone::Bad
            } else {
                Tone::Warn
            };
            r.badge = ss(label);
        }
        rows.push(r);
    }
    rows
}

pub fn services_rows(roles: &[ClassRole], me: i64, today: NaiveDate, tr: &Tr) -> Vec<Row> {
    let mut items: Vec<_> = roles.iter().collect();
    // Long-running roles (whole year) first, then weekly duties by date.
    items.sort_by_key(|r| (-(r.end_date - r.start_date).num_days(), r.start_date));
    let mut rows = Vec::new();
    let mut last = String::new();
    for role in items {
        let long = (role.end_date - role.start_date).num_days() > 30;
        let section = if long {
            tr.school_year.clone()
        } else if role.start_date <= today && today <= role.end_date {
            tr.this_week.clone()
        } else {
            format!(
                "{} – {}",
                tr.date_short(role.start_date),
                tr.date_short(role.end_date)
            )
        };
        let mut r = row();
        if section != last {
            r.section = ss(&section);
            last = section;
        }
        r.title = ss(role
            .duty
            .as_ref()
            .map(|d| d.label.clone())
            .unwrap_or_default());
        r.subtitle = ss(format!("{} {}", role.fore_name, role.long_name).trim());
        r.body = ss(role.text.trim());
        if role.person_id == me {
            r.badge = ss(&tr.you);
            r.tone = Tone::Info;
        }
        r.muted = role.end_date < today;
        rows.push(r);
    }
    rows
}

pub fn messages_rows(inbox: &Inbox, today: NaiveDate, tr: &Tr) -> Vec<Row> {
    inbox
        .incoming_messages
        .iter()
        .map(|m| {
            let mut r = row();
            r.title = ss(&m.subject);
            r.meta = ss(m
                .sent_date_time
                .map(|d| format!("{} · {}", tr.rel_date(d.date(), today), hm(d.time())))
                .unwrap_or_default());
            r.subtitle = ss(m
                .sender
                .as_ref()
                .map(|s| Tr::x(&tr.from, &s.display_name))
                .unwrap_or_default());
            r.body = ss(m.content_preview.trim());
            if !m.is_message_read {
                r.badge = ss(&tr.unread);
                r.tone = Tone::Info;
            } else if m.has_attachments {
                r.badge = ss(&tr.attachment);
            }
            r
        })
        .collect()
}

pub fn news_rows(news: &NewsData) -> Vec<Row> {
    news.messages_of_day
        .iter()
        .map(|m| {
            let mut r = row();
            r.title = ss(&m.subject);
            r.body = ss(strip_html(&m.text));
            r
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Batch 2 views
// ---------------------------------------------------------------------------

/// Lehrstoff history, newest first, grouped by subject. `filter` = subject short name.
pub fn topics_rows(topics: &[untis_core::LessonTopic], filter: Option<&str>, tr: &Tr) -> Vec<Row> {
    let mut items: Vec<_> = topics
        .iter()
        .filter(|t| filter.is_none_or(|f| t.subject == f))
        .collect();
    items.sort_by_key(|t| std::cmp::Reverse((t.date, t.start)));
    let mut rows = Vec::new();
    let mut last = String::new();
    for t in items {
        let section = if filter.is_some() {
            format!("{} {}", tr.months[t.date.month0() as usize], t.date.year())
        } else {
            tr.date(t.date)
        };
        let mut r = row();
        if section != last {
            r.section = ss(&section);
            last = section;
        }
        r.meta = ss(join_nonempty(
            &[
                &if filter.is_some() {
                    tr.date(t.date)
                } else {
                    String::new()
                },
                &span(t.start, t.end),
                &t.teacher,
            ],
            " · ",
        ));
        r.title = ss(if t.subject_long.is_empty() {
            &t.subject
        } else {
            &t.subject_long
        });
        r.body = ss(t.topic.trim());
        rows.push(r);
    }
    rows
}

/// Subject chips for the Lehrstoff filter: "All" + subjects by frequency.
pub fn topic_subjects(topics: &[untis_core::LessonTopic]) -> Vec<String> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for t in topics {
        *count.entry(t.subject.as_str()).or_default() += 1;
    }
    let mut v: Vec<_> = count.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    v.into_iter().map(|(s, _)| s.to_string()).collect()
}

pub fn officehours_rows(hours: &[untis_core::OfficeHour], tr: &Tr) -> Vec<Row> {
    let mut items: Vec<_> = hours.iter().collect();
    items.sort_by(|a, b| {
        a.teacher
            .cmp(&b.teacher)
            .then(a.weekday.cmp(&b.weekday))
            .then(a.start.cmp(&b.start))
    });
    items
        .into_iter()
        .enumerate()
        .map(|(i, h)| {
            let mut r = row();
            r.title = ss(
                if h.teacher_short.is_empty() || h.teacher_short == h.teacher {
                    h.teacher.clone()
                } else {
                    format!("{} ({})", h.teacher, h.teacher_short)
                },
            );
            let when = match h.date {
                Some(d) => tr.date(d),
                None if (1..=7).contains(&h.weekday) => {
                    format!("{} ({})", tr.weekdays[h.weekday as usize - 1], tr.weekly)
                }
                None => String::new(),
            };
            r.meta = ss(join_nonempty(&[&when, &span(h.start, h.end)], " · "));
            r.subtitle = ss(join_nonempty(&[&h.room, &h.email, &h.phone], " · "));
            r.body = ss(strip_html(&h.text));
            // Tapping writes an e-mail if there is an address.
            r.action = if h.email.is_empty() { -1 } else { i as i32 };
            r
        })
        .collect()
}

/// Holidays and the school year range, grouped by month.
pub fn schoolcal_rows(app: &untis_core::AppData, today: NaiveDate, tr: &Tr) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(y) = &app.current_school_year
        && let Some(r0) = &y.date_range
    {
        let mut r = row();
        r.section = ss(Tr::x(&tr.school_year_label, &y.name));
        r.title = ss(format!("{} – {}", tr.date(r0.start), tr.date(r0.end)));
        let left = (r0.end - today).num_days();
        if left > 0 {
            r.badge = ss(Tr::x(&tr.in_days, &left.to_string()));
        }
        rows.push(r);
    }
    // The server lists holidays of all past years; keep the current school year.
    let (ys, ye) = app
        .current_school_year
        .as_ref()
        .and_then(|y| y.date_range.as_ref())
        .map(|r| (r.start, r.end))
        .unwrap_or((today - Days::new(183), today + Days::new(366)));
    let mut hol: Vec<_> = app
        .holidays
        .iter()
        .filter(|h| h.end.date() >= ys && h.start.date() <= ye)
        .collect();
    // Current and upcoming first (soonest on top), finished ones at the bottom.
    let (mut past, mut upcoming): (Vec<_>, Vec<_>) =
        hol.drain(..).partition(|h| h.end.date() < today);
    upcoming.sort_by_key(|h| h.start);
    past.sort_by_key(|h| std::cmp::Reverse(h.start));
    for (section, list) in [(&tr.holidays, upcoming), (&tr.past, past)] {
        for (i, h) in list.into_iter().enumerate() {
            let (s0, e0) = (h.start.date(), h.end.date());
            let mut r = row();
            if i == 0 {
                r.section = ss(section);
            }
            r.title = ss(&h.name);
            r.meta = ss(if s0 == e0 {
                tr.date(s0)
            } else {
                format!("{} – {}", tr.date(s0), tr.date(e0))
            });
            if s0 <= today && today <= e0 {
                r.badge = ss(&tr.now);
                r.tone = Tone::Good;
            } else if s0 > today {
                r.badge = ss(tr.countdown(s0, today));
            }
            r.muted = e0 < today;
            r.accent = Color::from_rgb_u8(0x6b, 0x86, 0xc4);
            rows.push(r);
        }
    }
    rows
}

pub fn freeroom_rows(rooms: &[untis_core::TimetableElement], tr: &Tr) -> Vec<Row> {
    if rooms.is_empty() {
        let mut r = row();
        r.title = ss(&tr.no_free_rooms);
        r.muted = true;
        return vec![r];
    }
    rooms
        .iter()
        .map(|e| {
            let mut r = row();
            r.title = ss(&e.short_name);
            r.subtitle = ss(join_nonempty(
                &[
                    if e.long_name != e.short_name {
                        &e.long_name
                    } else {
                        ""
                    },
                    &e.extra,
                ],
                " · ",
            ));
            r.accent = Color::from_rgb_u8(0x45, 0xc2, 0x6a);
            r
        })
        .collect()
}

/// Picker rows grouped by kind; action = index into `elements`.
pub fn picker_rows(elements: &[untis_core::TimetableElement], query: &str, tr: &Tr) -> Vec<Row> {
    use untis_core::ElementType as K;
    let q = query.trim().to_lowercase();
    let mut rows = Vec::new();
    for (kind, label) in [
        (K::Class, &tr.classes),
        (K::Teacher, &tr.teachers),
        (K::Room, &tr.rooms),
        (K::Student, &tr.students),
        (K::Subject, &tr.class),
    ] {
        let mut first = true;
        for (i, e) in elements.iter().enumerate() {
            if e.kind != kind {
                continue;
            }
            if !q.is_empty()
                && !e.short_name.to_lowercase().contains(&q)
                && !e.long_name.to_lowercase().contains(&q)
            {
                continue;
            }
            let mut r = row();
            if first {
                r.section = ss(label);
                first = false;
            }
            r.title = ss(&e.short_name);
            r.subtitle = ss(join_nonempty(
                &[
                    if e.long_name != e.short_name {
                        &e.long_name
                    } else {
                        ""
                    },
                    &e.extra,
                ],
                " · ",
            ));
            r.action = i as i32;
            rows.push(r);
            if rows.len() > 400 {
                return rows;
            }
        }
    }
    rows
}

/// Grade calculator: average of real + hypothetical marks and the mark needed for a
/// target average on one more exam (German 1–6 scale, equal weights unless the exam
/// type has a weight factor).
pub struct CalcResult {
    pub average: Option<f64>,
    pub needed: Option<f64>,
}

pub fn calc(marks: &[(f64, f64)], hypo: &[f64], target: Option<f64>) -> CalcResult {
    let all: Vec<(f64, f64)> = marks
        .iter()
        .copied()
        .chain(hypo.iter().map(|m| (*m, 1.0)))
        .collect();
    let wsum: f64 = all.iter().map(|(_, w)| w).sum();
    let average = (wsum > 0.0).then(|| all.iter().map(|(m, w)| m * w).sum::<f64>() / wsum);
    let needed = target.map(|t| t * (wsum + 1.0) - all.iter().map(|(m, w)| m * w).sum::<f64>());
    CalcResult { average, needed }
}

/// Marks per subject as (value, weight) from the grade list.
pub fn marks_by_subject(
    grades: &[GradeEntry],
) -> BTreeMap<String, Vec<(f64, f64, String, NaiveDate)>> {
    let mut map: BTreeMap<String, Vec<(f64, f64, String, NaiveDate)>> = BTreeMap::new();
    for g in grades {
        let Some(m) = g.grade.mark.as_ref().filter(|m| m.mark_display_value > 0.0) else {
            continue;
        };
        // WebUntis exposes weights only per grading scheme; treat marks equally.
        let weight = 1.0;
        let name = g
            .grade
            .exam
            .as_ref()
            .map(|e| e.name.clone())
            .unwrap_or_default();
        map.entry(g.subject.clone()).or_default().push((
            m.mark_display_value,
            weight,
            format!("{}|{}", m.name, name),
            // Same date as the grades list: the exam's, else the grading date.
            g.grade
                .exam
                .as_ref()
                .and_then(|e| e.date)
                .unwrap_or(g.grade.date),
        ));
    }
    map
}

/// iCalendar export of lessons and exams.
pub fn ics(entries: &[TimetableEntry], exams: &[Exam], school: &str) -> String {
    fn esc(s: &str) -> String {
        s.replace('\\', "\\\\")
            .replace(';', "\\;")
            .replace(',', "\\,")
            .replace('\n', "\\n")
    }
    fn dt(d: NaiveDateTime) -> String {
        d.format("%Y%m%dT%H%M%S").to_string()
    }
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let mut out = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Stundo//Timetable//EN\r\nCALSCALE:GREGORIAN\r\n",
    );
    out.push_str(&format!(
        "X-WR-CALNAME:{}\r\n",
        esc(&format!("Stundo · {school}"))
    ));
    for e in entries {
        let Some(d) = &e.duration else { continue };
        if e.is_cancelled() {
            continue;
        }
        let uid = format!(
            "stundo-{}-{}@stundo",
            e.ids.first().copied().unwrap_or(0),
            dt(d.start)
        );
        let summary = subject_long(e);
        let mut desc = names(e, "TEACHER");
        if let Some(info) = e.lesson_info.as_deref().filter(|s| !s.is_empty()) {
            desc.push_str("\n");
            desc.push_str(info);
        }
        out.push_str("BEGIN:VEVENT\r\n");
        out.push_str(&format!(
            "UID:{uid}\r\nDTSTAMP:{stamp}\r\nDTSTART:{}\r\nDTEND:{}\r\n",
            dt(d.start),
            dt(d.end)
        ));
        out.push_str(&format!(
            "SUMMARY:{}\r\nLOCATION:{}\r\nDESCRIPTION:{}\r\n",
            esc(&summary),
            esc(&names(e, "ROOM")),
            esc(&desc)
        ));
        out.push_str("END:VEVENT\r\n");
    }
    for x in exams {
        let (s0, e0) = (
            x.exam_date.and_time(x.start_time),
            x.exam_date.and_time(x.end_time),
        );
        out.push_str("BEGIN:VEVENT\r\n");
        out.push_str(&format!(
            "UID:stundo-exam-{}-{}@stundo\r\nDTSTAMP:{stamp}\r\n",
            x.id,
            dt(s0)
        ));
        out.push_str(&format!("DTSTART:{}\r\nDTEND:{}\r\n", dt(s0), dt(e0)));
        out.push_str(&format!(
            "SUMMARY:{}\r\nLOCATION:{}\r\nDESCRIPTION:{}\r\nCATEGORIES:EXAM\r\n",
            esc(&format!("📝 {} {}", x.subject, x.name).trim().to_string()),
            esc(&x.rooms.join(", ")),
            esc(&x.text)
        ));
        out.push_str("END:VEVENT\r\n");
    }
    out.push_str("END:VCALENDAR\r\n");
    out
}

/// Widget snapshot: the given day's lessons and the current/next one.
pub fn widget_data(
    day: NaiveDate,
    entries: &[TimetableEntry],
    now: NaiveDateTime,
    tr: &Tr,
) -> crate::background::WidgetData {
    let mut list: Vec<&TimetableEntry> = entries.iter().filter(|e| e.duration.is_some()).collect();
    list.sort_by_key(|e| e.duration.as_ref().unwrap().start);
    let lessons: Vec<crate::background::WidgetLesson> = list
        .iter()
        .map(|e| {
            let d = e.duration.as_ref().unwrap();
            let state = match lesson_state(e) {
                LessonState::Cancelled => "cancelled",
                LessonState::Changed => "changed",
                LessonState::Exam => "exam",
                LessonState::Event => "event",
                LessonState::Regular => "regular",
            };
            crate::background::WidgetLesson {
                start: hm(d.start.time()),
                end: hm(d.end.time()),
                subject: subject_long(e),
                teacher: names(e, "TEACHER"),
                room: names(e, "ROOM"),
                state: state.into(),
                color: format!("#{}", e.color.clone().unwrap_or_else(|| "8a939c".into())),
            }
        })
        .collect();
    let next = list
        .iter()
        .position(|e| e.duration.as_ref().unwrap().end > now && !e.is_cancelled());
    crate::background::WidgetData {
        updated: chrono::Local::now().to_rfc3339(),
        date: day.to_string(),
        date_label: tr.rel_date(day, now.date()),
        lessons,
        next,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An all-day exchange (Friday to Sunday, 00:00–23:59) is a header note, not a cell:
    /// no weekend columns, no grid stretched over the whole day.
    #[test]
    fn all_day_entries_go_in_the_header() {
        let el = |kind: &str, short: &str| {
            serde_json::json!([{ "current": { "shortName": short, "longName": short, "displayName": short, "status": "REGULAR", "type": kind }, "removed": null }])
        };
        let entry = |id: i64, day: &str, from: &str, to: &str, text: &str| {
            serde_json::json!({
                "id": id, "status": "REGULAR", "type": "EVENT", "lessonText": text,
                "duration": { "start": format!("{day}T{from}"), "end": format!("{day}T{to}") },
                "position1": el("CLASS", "9a"),
            })
        };
        let lesson = serde_json::json!({
            "id": 9, "status": "REGULAR", "type": "NORMAL_TEACHING_PERIOD",
            "duration": { "start": "2026-12-07T08:00", "end": "2026-12-07T08:45" },
            "position1": el("TEACHER", "Mau"), "position2": el("SUBJECT", "M"), "position3": el("ROOM", "R1"),
        });
        let tt: Timetable = serde_json::from_value(serde_json::json!({ "days": [
            { "date": "2026-12-07", "gridEntries": [lesson] },
            { "date": "2026-12-11", "gridEntries": [entry(1, "2026-12-11", "00:00", "23:59", "Austausch")] },
            { "date": "2026-12-12", "gridEntries": [entry(2, "2026-12-12", "00:00", "23:59", "Austausch")] },
            { "date": "2026-12-13", "gridEntries": [entry(3, "2026-12-13", "00:00", "23:59", "Austausch")] },
        ]}))
        .unwrap();
        let tr = Tr {
            weekdays: vec![String::new(); 7],
            weekdays_long: vec![String::new(); 7],
            months: vec![String::new(); 12],
            months_long: vec![String::new(); 12],
            ..Default::default()
        };
        let monday = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let vm = week_vm(&tt, &[], monday, monday, &tr);
        assert_eq!(vm.days.len(), 5, "no weekend columns for an all-day event");
        assert_eq!(vm.lessons.len(), 1, "only the real lesson is a cell");
        assert_eq!(vm.days[4].event.as_str(), "Austausch");
    }

    /// A substitution without a replacement teacher: the cell shows the original one
    /// crossed out instead of falling back to subject-first lines.
    #[test]
    fn removed_teacher_without_replacement() {
        let el = |kind: &str, short: &str, status: &str| {
            serde_json::json!({ "shortName": short, "longName": short, "displayName": short, "status": status, "type": kind })
        };
        let e: TimetableEntry = serde_json::from_value(serde_json::json!({
            "id": 1,
            "status": "CHANGED",
            "type": "NORMAL_TEACHING_PERIOD",
            "position1": [{ "current": null, "removed": el("TEACHER", "Sch", "REMOVED") }],
            "position2": [{ "current": el("SUBJECT", "M", "REGULAR"), "removed": null }],
            "position3": [{ "current": el("ROOM", "R12", "REGULAR"), "removed": null }],
        }))
        .unwrap();
        let (l1, l2, l3, teacher_first, removed) = cell_lines(&e);
        assert_eq!((l1.as_str(), l2.as_str(), l3.as_str()), ("Sch", "M", "R12"));
        assert!(teacher_first && removed);
    }

    #[test]
    fn lanes_split_overlaps() {
        let l = lanes(&[(480, 525), (480, 525), (530, 575)]);
        assert!((l[0].1 - 0.78).abs() < 1e-6 && l[0].0 == 0.0);
        assert!((l[1].0 - 0.78).abs() < 1e-6 && (l[1].1 - 0.22).abs() < 1e-6);
        assert_eq!(l[2], (0.0, 1.0));
    }

    #[test]
    fn strips_html() {
        assert_eq!(
            strip_html("<div>Hallo <b>Welt</b></div><p>Zweite&nbsp;Zeile</p>"),
            "Hallo Welt\nZweite Zeile"
        );
    }
}

#[cfg(test)]
mod calc_tests {
    use super::{GradeScale, calc};
    use crate::Tone;

    #[test]
    fn scales() {
        use GradeScale::*;
        assert_eq!(OneToSix.tone(2.5), Tone::Good);
        assert_eq!(OneToSix.tone(3.5), Tone::Info);
        assert_eq!(OneToSix.tone(4.5), Tone::Warn);
        assert_eq!(OneToSix.tone(5.0), Tone::Bad);
        assert_eq!(SixToOne.tone(6.0), Tone::Good);
        assert_eq!(SixToOne.tone(1.0), Tone::Bad);
        assert_eq!(TenToOne.tone(9.0), Tone::Good);
        assert_eq!(OneToSix.tone(9.0), Tone::Neutral);
        assert_eq!(OneToSix.buttons(), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(SixToOne.buttons(), [6.0, 5.0, 4.0, 3.0, 2.0, 1.0]);
        assert_eq!(Percent.buttons().len(), 11);
        assert!(SixToOne.better(5.0, 4.0) && OneToSix.better(1.0, 2.0));
        assert_eq!(OneToSix.label(), "1–6");
        assert_eq!(Points15.label(), "15–0");
        // Locale, then marks that don't fit the locale's scale.
        assert_eq!(GradeScale::guess(&[2.0, 3.0], "de-DE"), OneToSix);
        assert_eq!(GradeScale::guess(&[], "de-CH"), SixToOne);
        assert_eq!(GradeScale::guess(&[5.5], "pl-PL"), SixToOne);
        assert_eq!(GradeScale::guess(&[12.0, 9.0], "de-DE"), Points15);
        assert_eq!(GradeScale::guess(&[8.0, 7.0], "it-IT"), TenToOne);
        assert_eq!(GradeScale::guess(&[17.0], "fr"), TwentyToZero);
    }

    #[test]
    fn needed_mark() {
        // 2 and 3 -> need 1.0 for average 2.0 over three equal exams
        let r = calc(&[(2.0, 1.0), (3.0, 1.0)], &[], Some(2.0));
        assert!((r.average.unwrap() - 2.5).abs() < 1e-9);
        assert!((r.needed.unwrap() - 1.0).abs() < 1e-9);
    }
}
