//! Background work shared by the app and the Android background worker / widget.
//!
//! The app writes `widget.json` (see [`WidgetData`], built with [`widget_data`])
//! whenever today's timetable is loaded; the Android widget renders it. The background
//! worker calls [`check_changes`] periodically to refresh that file (and `watch.json`,
//! see [`crate::watch`]) and to report new
//! substitutions/cancellations as notifications.
//!
//! Runs without Slint (on Android in the WorkManager thread), so nothing here may touch
//! the UI or the app's globals.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use untis_core::{Backend, Client, Exam, Timetable, TimetableEntry};

/// Contents of `<data dir>/widget.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WidgetData {
    /// When this snapshot was taken, RFC 3339.
    pub updated: String,
    /// ISO date the lessons belong to (today, or the next school day after school).
    pub date: String,
    /// Localised label for `date`, e.g. "Today" / "Tomorrow" / "Mon, Dec 7".
    pub date_label: String,
    pub lessons: Vec<WidgetLesson>,
    /// Index into `lessons` of the current or next lesson, if any.
    pub next: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WidgetLesson {
    /// "HH:MM"
    pub start: String,
    /// "HH:MM"
    pub end: String,
    pub subject: String,
    pub teacher: String,
    pub room: String,
    /// "regular", "cancelled", "changed", "exam" or "event".
    pub state: String,
    /// "#rrggbb"
    pub color: String,
}

/// A change worth notifying about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangeNotice {
    /// Stable for the same change: posting it again replaces the notification.
    pub id: i64,
    pub title: String,
    pub body: String,
}

pub const WIDGET_FILE: &str = "widget.json";
/// Keys of the changes already reported, so each one is notified only once.
const SEEN_FILE: &str = "changes-seen.json";
/// Today plus this many days are checked.
const LOOKAHEAD_DAYS: u64 = 7;

/// Logs in with the saved account, loads today and the next days, updates
/// `widget.json` and returns the changes that were not reported before.
///
/// The first check for an account only records the current state (no notices), so
/// enabling sync doesn't flood the user with changes they have already seen in the app.
/// Errors (offline, no account) return an empty list and leave all files untouched.
pub fn check_changes(data_dir: &Path) -> Vec<ChangeNotice> {
    let lang = system_language();
    match fetch(data_dir) {
        Ok(Some((account, tt, exams))) => {
            process(data_dir, &account, &tt, &exams, Local::now(), &lang)
        }
        Ok(None) => {
            log::info!("background check: no saved account");
            Vec::new()
        }
        Err(e) => {
            log::warn!("background check failed: {e}");
            Vec::new()
        }
    }
}

type Fetched = (String, Timetable, Vec<Exam>);

fn fetch(data_dir: &Path) -> Result<Option<Fetched>, String> {
    let store = crate::store::Store::new(data_dir.to_path_buf());
    let Some(account) = store.load_account() else {
        return Ok(None);
    };
    let id = format!("{}@{}", account.user(), account.school_name());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let today = Local::now().date_naive();
    rt.block_on(async {
        let mut c = crate::connect(&account).await.map_err(|e| e.to_string())?;
        let (tt, exams) = load(&mut c, today).await.map_err(|e| e.to_string())?;
        Ok(Some((id, tt, exams)))
    })
}

/// The user's own timetable for today + [`LOOKAHEAD_DAYS`], and exams (optional).
pub async fn load(c: &mut Client, today: NaiveDate) -> untis_core::Result<(Timetable, Vec<Exam>)> {
    let (kind, id) = crate::own_element(c);
    let end = today + Days::new(LOOKAHEAD_DAYS);
    let tt = c.timetable(kind, id, today, end).await?;
    let exams = c.exams(today, end).await.unwrap_or_default();
    Ok((tt, exams))
}

/// Writes `widget.json`, diffs against the stored state and returns the new notices.
fn process(
    dir: &Path,
    account: &str,
    tt: &Timetable,
    exams: &[Exam],
    now: DateTime<Local>,
    lang: &str,
) -> Vec<ChangeNotice> {
    let w = Words::for_lang(lang);
    let widget = widget_data_with(tt, now, w);
    if let Ok(json) = serde_json::to_vec(&widget) {
        write_atomic(&dir.join(WIDGET_FILE), &json);
    }
    update_watch(dir, tt, exams, now);
    let previous: Option<Seen> = std::fs::read(dir.join(SEEN_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let current = changes(tt, exams, now.naive_local(), &w);
    let (notices, seen) = diff(previous, account, current, now.date_naive());
    if let Ok(json) = serde_json::to_vec(&seen) {
        write_atomic(&dir.join(SEEN_FILE), &json);
    }
    notices
}

fn write_atomic(path: &Path, bytes: &[u8]) {
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

fn system_language() -> String {
    #[cfg(target_os = "android")]
    if let Some(l) = crate::android::language() {
        return l;
    }
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Strings (no Slint here, so a small table of its own)
// ---------------------------------------------------------------------------

/// Strings for notifications and the widget, per language (see `crate::locale`).
pub(crate) struct Words {
    /// Date pattern for days after tomorrow: `%wd` weekday, `%d` day, `%mon` month,
    /// e.g. "%wd, %mon %d" (Mon, Dec 7) or "%wd, %d. %mon" (Mo, 7. Dez).
    pub date: &'static str,
    pub today: &'static str,
    pub tomorrow: &'static str,
    pub cancelled: &'static str,
    pub substitution: &'static str,
    pub room_change: &'static str,
    pub extra: &'static str,
    pub exam: &'static str,
    pub weekdays: [&'static str; 7],
    pub months: [&'static str; 12],
}

impl Words {
    fn for_lang(lang: &str) -> &'static Self {
        crate::locale::words(lang)
    }

    fn weekday(&self, d: NaiveDate) -> &'static str {
        self.weekdays[d.weekday().num_days_from_monday() as usize]
    }

    /// "Today", "Tomorrow", "Mon, Dec 7" / "Mo, 7. Dez".
    fn date_label(&self, d: NaiveDate, today: NaiveDate) -> String {
        match (d - today).num_days() {
            0 => self.today.into(),
            1 => self.tomorrow.into(),
            _ => self
                .date
                .replace("%wd", self.weekday(d))
                .replace("%mon", self.months[d.month0() as usize])
                .replace("%d", &d.day().to_string()),
        }
    }

    /// "Thu 10:05–10:50"
    fn when(&self, start: NaiveDateTime, end: NaiveDateTime) -> String {
        format!("{} {}–{}", self.weekday(start.date()), hm(start), hm(end))
    }
}

fn hm(t: NaiveDateTime) -> String {
    t.format("%H:%M").to_string()
}

// ---------------------------------------------------------------------------
// Entry helpers
// ---------------------------------------------------------------------------

fn names(e: &TimetableEntry, kind: &str) -> String {
    e.elements(kind)
        .iter()
        .map(|x| x.short_name.as_str())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

fn removed_names(e: &TimetableEntry, kind: &str) -> String {
    e.removed_elements(kind)
        .iter()
        .map(|x| x.short_name.as_str())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Short subject name, falling back to the entry's name / lesson text.
fn subject(e: &TimetableEntry) -> String {
    let s = names(e, "SUBJECT");
    if !s.is_empty() {
        return s;
    }
    e.name
        .clone()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| e.lesson_text.clone())
}

/// Long subject name for notification titles ("Mathematik" rather than "M").
fn subject_long(e: &TimetableEntry) -> String {
    let s = e
        .elements("SUBJECT")
        .iter()
        .map(|x| {
            if x.long_name.is_empty() {
                x.short_name.as_str()
            } else {
                x.long_name.as_str()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    if s.is_empty() { subject(e) } else { s }
}

fn room(e: &TimetableEntry) -> String {
    let r = names(e, "ROOM");
    if r.is_empty() { names(e, "CLASS") } else { r }
}

fn is_exam(e: &TimetableEntry) -> bool {
    e.kind == "EXAM"
}

/// Teacher or room replaced: element status ADDED/REMOVED, a removed slot, or the
/// entry marked CHANGED/SUBSTITUTION.
fn is_substitution(e: &TimetableEntry) -> bool {
    matches!(e.status.as_str(), "CHANGED" | "SUBSTITUTION")
        || ["TEACHER", "ROOM", "SUBJECT"].iter().any(|k| {
            !e.removed_elements(k).is_empty()
                || e.elements(k)
                    .iter()
                    .any(|x| matches!(x.status.as_str(), "ADDED" | "REMOVED"))
        })
}

fn state(e: &TimetableEntry) -> &'static str {
    if e.is_cancelled() {
        "cancelled"
    } else if is_exam(e) {
        "exam"
    } else if e.kind == "EVENT" {
        "event"
    } else if e.is_changed() {
        "changed"
    } else {
        "regular"
    }
}

/// Grid entries of a day with a time, sorted by start.
fn lessons_of(tt: &Timetable, date: NaiveDate) -> Vec<&TimetableEntry> {
    let mut v: Vec<&TimetableEntry> = tt
        .days
        .iter()
        .filter(|d| d.date == date)
        .flat_map(|d| d.grid_entries.iter())
        .filter(|e| e.duration.is_some())
        .collect();
    v.sort_by_key(|e| {
        let d = e.duration.as_ref().unwrap();
        (d.start, d.end)
    });
    v
}

// ---------------------------------------------------------------------------
// Widget
// ---------------------------------------------------------------------------

/// Builds the widget snapshot: today while lessons are left, else the next school day
/// in `tt`. `lang` is a locale like "de-DE" / "en_US.UTF-8".
pub fn widget_data(tt: &Timetable, now: DateTime<Local>, lang: &str) -> WidgetData {
    widget_data_with(tt, now, Words::for_lang(lang))
}

fn widget_data_with(tt: &Timetable, now: DateTime<Local>, w: &Words) -> WidgetData {
    let now_n = now.naive_local();
    let today = now_n.date();
    let active = |e: &&TimetableEntry| !e.is_cancelled();
    let ends = |e: &TimetableEntry| e.duration.as_ref().unwrap().end;

    let today_left = lessons_of(tt, today)
        .into_iter()
        .any(|e| active(&e) && ends(e) > now_n);
    let mut future_days: Vec<NaiveDate> = tt
        .days
        .iter()
        .map(|d| d.date)
        .filter(|d| *d > today)
        .collect();
    future_days.sort();
    let date = if today_left {
        today
    } else {
        future_days
            .into_iter()
            .find(|d| lessons_of(tt, *d).iter().any(active))
            .unwrap_or(today)
    };

    let entries = lessons_of(tt, date);
    let next = entries
        .iter()
        .position(|e| active(e) && (date > today || ends(e) > now_n));
    WidgetData {
        updated: now.to_rfc3339(),
        date: date.to_string(),
        date_label: w.date_label(date, today),
        lessons: day_lessons(tt, date),
        next,
    }
}

/// The lessons of `date` in `tt` as widget/watch rows.
fn day_lessons(tt: &Timetable, date: NaiveDate) -> Vec<WidgetLesson> {
    lessons_of(tt, date)
        .iter()
        .map(|e| {
            let d = e.duration.as_ref().unwrap();
            WidgetLesson {
                start: hm(d.start),
                end: hm(d.end),
                subject: subject(e),
                teacher: names(e, "TEACHER"),
                room: room(e),
                state: state(e).into(),
                color: e
                    .color
                    .as_deref()
                    .filter(|c| c.len() == 6 && c.chars().all(|c| c.is_ascii_hexdigit()))
                    .map(|c| format!("#{}", c.to_ascii_lowercase()))
                    .unwrap_or_else(|| "#8a939c".into()),
            }
        })
        .collect()
}

/// Refreshes the timetable and exams in `watch.json` from a background check; homework
/// (not loaded in the background) is kept from the previous snapshot.
fn update_watch(dir: &Path, tt: &Timetable, exams: &[Exam], now: DateTime<Local>) {
    let today = now.date_naive();
    let mut dates: Vec<NaiveDate> = tt.days.iter().map(|d| d.date).filter(|d| *d >= today).collect();
    dates.sort();
    dates.dedup();
    let days = dates
        .into_iter()
        .map(|d| crate::watch::WatchDay { date: d.to_string(), lessons: day_lessons(tt, d) })
        .collect();
    let homework = crate::watch::WatchData::read(dir)
        .map(|w| w.homework)
        .unwrap_or_default()
        .into_iter()
        .filter(|h| h.due.as_str() >= today.to_string().as_str())
        .collect();
    let exams = crate::watch::exams(exams, now.naive_local());
    crate::watch::WatchData::new(now, days, homework, exams).write(dir);
}

// ---------------------------------------------------------------------------
// Change detection
// ---------------------------------------------------------------------------

/// One reportable change in the current timetable.
#[derive(Debug, Clone, PartialEq)]
struct Change {
    /// Identifies the change across runs; a different substitute or room is a new key.
    key: String,
    date: NaiveDate,
    title: String,
    body: String,
}

fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// "Hr → Mü", or just the current names if nothing was replaced.
fn replaced(e: &TimetableEntry, kind: &str) -> String {
    let (old, new) = (removed_names(e, kind), names(e, kind));
    match (old.is_empty(), new.is_empty()) {
        (false, false) => format!("{old} → {new}"),
        (false, true) => format!("{old} ✕"),
        _ => new,
    }
}

/// All changes in lessons that haven't ended yet.
fn changes(tt: &Timetable, exams: &[Exam], now: NaiveDateTime, w: &Words) -> Vec<Change> {
    let mut out = Vec::new();
    let mut exam_slots = Vec::new();
    let mut dates: Vec<NaiveDate> = tt.days.iter().map(|d| d.date).collect();
    dates.sort();
    dates.dedup();
    for date in dates {
        for e in lessons_of(tt, date) {
            let d = e.duration.as_ref().unwrap();
            if d.end <= now {
                continue;
            }
            let start = d.start.format("%Y-%m-%dT%H:%M");
            let subj = subject(e);
            let title_subj = subject_long(e);
            let when = w.when(d.start, d.end);
            let (kind, title, body, detail) = if e.is_cancelled() {
                (
                    "cancelled",
                    format!("{}: {title_subj}", w.cancelled),
                    join(&[&when, &room(e)]),
                    String::new(),
                )
            } else if is_exam(e) {
                exam_slots.push(d.start);
                (
                    "exam",
                    format!("{}: {title_subj}", w.exam),
                    join(&[&when, &room(e)]),
                    String::new(),
                )
            } else if e.status == "ADDITIONAL" {
                (
                    "added",
                    format!("{}: {title_subj}", w.extra),
                    join(&[&when, &names(e, "TEACHER"), &room(e)]),
                    format!("{}|{}", names(e, "TEACHER"), room(e)),
                )
            } else if is_substitution(e) {
                let teacher_changed = !e.removed_elements("TEACHER").is_empty()
                    || e.elements("TEACHER").iter().any(|x| x.status == "ADDED");
                let only_room = !teacher_changed
                    && (!e.removed_elements("ROOM").is_empty()
                        || e.elements("ROOM").iter().any(|x| x.status == "ADDED"));
                let label = if only_room {
                    w.room_change
                } else {
                    w.substitution
                };
                (
                    "changed",
                    format!("{label}: {title_subj}"),
                    join(&[&when, &replaced(e, "TEACHER"), &replaced(e, "ROOM")]),
                    format!(
                        "{}|{}|{}",
                        names(e, "TEACHER"),
                        names(e, "ROOM"),
                        e.substitution_text
                    ),
                )
            } else {
                continue;
            };
            out.push(Change {
                key: format!("{kind}|{start}|{subj}|{detail}"),
                date,
                title,
                body,
            });
        }
    }
    for x in exams {
        let start = x.exam_date.and_time(x.start_time);
        let end = x.exam_date.and_time(x.end_time);
        if end <= now || exam_slots.contains(&start) {
            continue;
        }
        let subj = if x.subject.is_empty() {
            &x.name
        } else {
            &x.subject
        };
        out.push(Change {
            key: format!("exam|{}|{subj}|", start.format("%Y-%m-%dT%H:%M")),
            date: x.exam_date,
            title: format!("{}: {subj}", w.exam),
            body: join(&[&w.when(start, end), &x.rooms.join(", ")]),
        });
    }
    out
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Seen {
    /// "user@school" the keys belong to; another account starts afresh.
    account: String,
    /// Change key → lesson date; dropped once the date has passed.
    keys: BTreeMap<String, NaiveDate>,
}

/// FNV-1a, folded into a positive 31-bit id (Android notification ids are `int`).
fn notice_id(key: &str) -> i64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    ((h ^ (h >> 32)) & 0x7fff_ffff) as i64
}

/// New changes relative to `previous`, and the state to store for the next run.
fn diff(
    previous: Option<Seen>,
    account: &str,
    current: Vec<Change>,
    today: NaiveDate,
) -> (Vec<ChangeNotice>, Seen) {
    let baseline = previous.as_ref().is_none_or(|p| p.account != account);
    let mut keys = match previous {
        Some(p) if !baseline => p.keys,
        _ => BTreeMap::new(),
    };
    keys.retain(|_, d| *d >= today);
    let mut notices = Vec::new();
    for c in current {
        if keys.insert(c.key.clone(), c.date).is_none() && !baseline {
            notices.push(ChangeNotice {
                id: notice_id(&c.key),
                title: c.title,
                body: c.body,
            });
        }
    }
    (
        notices,
        Seen {
            account: account.into(),
            keys,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    fn el(kind: &str, short: &str, long: &str, status: &str) -> serde_json::Value {
        json!({ "shortName": short, "longName": long, "displayName": short, "status": status, "type": kind })
    }

    /// One lesson; `change` is "", "cancelled", "teacher", "room", "exam" or "added".
    fn lesson(
        date: &str,
        start: &str,
        end: &str,
        subj: (&str, &str),
        change: &str,
    ) -> serde_json::Value {
        let teacher = if change == "teacher" {
            json!([{ "current": el("TEACHER", "Mü", "Müller", "ADDED"), "removed": el("TEACHER", "Hr", "Huber", "REMOVED") }])
        } else {
            json!([{ "current": el("TEACHER", "Hr", "Huber", "REGULAR"), "removed": null }])
        };
        let room = if change == "room" {
            json!([{ "current": el("ROOM", "103", "103", "ADDED"), "removed": el("ROOM", "206", "206", "REMOVED") }])
        } else {
            json!([{ "current": el("ROOM", "206", "206", "REGULAR"), "removed": null }])
        };
        let status = match change {
            "cancelled" => "CANCELLED",
            "teacher" | "room" => "CHANGED",
            "added" => "ADDITIONAL",
            _ => "REGULAR",
        };
        json!({
            "ids": [1],
            "duration": { "start": format!("{date}T{start}"), "end": format!("{date}T{end}") },
            "type": if change == "exam" { "EXAM" } else { "NORMAL_TEACHING_PERIOD" },
            "status": status,
            "color": "f4a261",
            "position1": [{ "current": el("SUBJECT", subj.0, subj.1, "REGULAR"), "removed": null }],
            "position2": teacher,
            "position3": room,
        })
    }

    fn timetable(days: Vec<(&str, Vec<serde_json::Value>)>) -> Timetable {
        let days: Vec<_> = days
            .into_iter()
            .map(|(date, entries)| json!({ "date": date, "status": "REGULAR", "gridEntries": entries }))
            .collect();
        serde_json::from_value(json!({ "days": days })).unwrap()
    }

    fn at(s: &str) -> DateTime<Local> {
        let n = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").unwrap();
        Local.from_local_datetime(&n).single().unwrap()
    }

    fn week(changes_thu: [&str; 3]) -> Timetable {
        // 2026-12-03 is a Thursday.
        timetable(vec![
            (
                "2026-12-03",
                vec![
                    lesson(
                        "2026-12-03",
                        "08:00",
                        "08:45",
                        ("M", "Mathe"),
                        changes_thu[0],
                    ),
                    lesson(
                        "2026-12-03",
                        "10:05",
                        "10:50",
                        ("D", "Deutsch"),
                        changes_thu[1],
                    ),
                    lesson(
                        "2026-12-03",
                        "11:00",
                        "11:45",
                        ("E", "Englisch"),
                        changes_thu[2],
                    ),
                ],
            ),
            (
                "2026-12-04",
                vec![lesson("2026-12-04", "08:00", "08:45", ("PH", "Physik"), "")],
            ),
        ])
    }

    #[test]
    fn diff_reports_each_new_change_once() {
        let w = Words::for_lang("en");
        let now = at("2026-12-03T07:00").naive_local();
        let today = now.date();

        // First run: baseline, nothing reported.
        let c1 = changes(&week(["", "cancelled", ""]), &[], now, &w);
        assert_eq!(c1.len(), 1);
        let (n, seen) = diff(None, "a@s", c1, today);
        assert!(n.is_empty());

        // A substitution and an exam appear.
        let c2 = changes(&week(["teacher", "cancelled", "exam"]), &[], now, &w);
        let (n, seen) = diff(Some(seen), "a@s", c2.clone(), today);
        assert_eq!(n.len(), 2, "{n:?}");
        assert_eq!(n[0].title, "Substitution: Mathe");
        assert_eq!(n[0].body, "Thu 08:00–08:45 · Hr → Mü · 206");
        assert_eq!(n[1].title, "Exam: Englisch");

        // Same state again: no duplicates.
        let (n, seen) = diff(Some(seen), "a@s", c2, today);
        assert!(n.is_empty());

        // Room change on the cancelled lesson's slot is a new change; ids are stable.
        let c3 = changes(&week(["teacher", "room", "exam"]), &[], now, &w);
        let (n, seen) = diff(Some(seen), "a@s", c3.clone(), today);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].title, "Room change: Deutsch");
        assert_eq!(n[0].body, "Thu 10:05–10:50 · Hr · 206 → 103");
        assert_eq!(n[0].id, notice_id(&c3[1].key));
        assert!(n[0].id > 0 && n[0].id <= i32::MAX as i64);

        // The cancellation flapping back is not reported twice.
        let c4 = changes(&week(["teacher", "cancelled", "exam"]), &[], now, &w);
        let (n, seen) = diff(Some(seen), "a@s", c4.clone(), today);
        assert!(n.is_empty());

        // Another account starts with a fresh baseline.
        let (n, _) = diff(Some(seen), "b@s", c4, today);
        assert!(n.is_empty());
    }

    #[test]
    fn cancelled_notice_text() {
        let w = Words::for_lang("en");
        let now = at("2026-12-03T07:00").naive_local();
        let c = changes(&week(["", "cancelled", ""]), &[], now, &w);
        let (n, _) = diff(
            Some(Seen {
                account: "a".into(),
                ..Default::default()
            }),
            "a",
            c,
            now.date(),
        );
        assert_eq!(n[0].title, "Cancelled: Deutsch");
        assert_eq!(n[0].body, "Thu 10:05–10:50 · 206");
        let de = Words::for_lang("de-DE");
        let c = changes(&week(["", "cancelled", ""]), &[], now, &de);
        assert_eq!(c[0].title, "Entfall: Deutsch");
        assert_eq!(c[0].body, "Do 10:05–10:50 · 206");
    }

    #[test]
    fn past_lessons_and_old_keys_are_ignored() {
        let w = Words::for_lang("en");
        let now = at("2026-12-03T10:30").naive_local();
        let c = changes(&week(["cancelled", "cancelled", ""]), &[], now, &w);
        assert_eq!(c.len(), 1, "the 08:00 lesson is over");
        let mut keys = BTreeMap::new();
        keys.insert(
            "cancelled|2026-12-01T08:00|M|".to_string(),
            NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
        );
        let (_, seen) = diff(
            Some(Seen {
                account: "a".into(),
                keys,
            }),
            "a",
            c,
            now.date(),
        );
        assert_eq!(seen.keys.len(), 1);
    }

    #[test]
    fn exam_list_entries_are_deduplicated() {
        let w = Words::for_lang("en");
        let now = at("2026-12-03T07:00").naive_local();
        let exams: Vec<Exam> = serde_json::from_value(json!([
            { "id": 1, "examDate": 20261203, "startTime": 1100, "endTime": 1145, "subject": "E" },
            { "id": 2, "examDate": 20261204, "startTime": 900, "endTime": 1000, "subject": "BIO", "rooms": ["101"] },
        ]))
        .unwrap();
        let c = changes(&week(["", "", "exam"]), &exams, now, &w);
        assert_eq!(c.len(), 2, "{c:?}");
        assert_eq!(c[1].title, "Exam: BIO");
        assert_eq!(c[1].body, "Fri 09:00–10:00 · 101");
    }

    #[test]
    fn widget_shows_today_then_next_school_day() {
        let tt = week(["", "cancelled", ""]);
        let w = widget_data(&tt, at("2026-12-03T08:30"), "en");
        assert_eq!(w.date, "2026-12-03");
        assert_eq!(w.date_label, "Today");
        assert_eq!(w.lessons.len(), 3);
        assert_eq!(w.next, Some(0), "current lesson");
        assert_eq!(w.lessons[1].state, "cancelled");
        assert_eq!(w.lessons[0].color, "#f4a261");
        assert_eq!(w.lessons[0].teacher, "Hr");

        let w = widget_data(&tt, at("2026-12-03T09:00"), "en");
        assert_eq!(w.next, Some(2), "skips the cancelled lesson");

        let w = widget_data(&tt, at("2026-12-03T12:00"), "de");
        assert_eq!(w.date, "2026-12-04");
        assert_eq!(w.date_label, "Morgen");
        assert_eq!(w.next, Some(0));

        let w = widget_data(&tt, at("2026-12-01T12:00"), "en");
        assert_eq!(w.date_label, "Thu, Dec 3");
    }

    #[test]
    fn demo_account_end_to_end() {
        let dir = std::env::temp_dir().join(format!("stundo-bg-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut c = Client::Demo(untis_core::Demo::new(today));
        let (tt, exams) = rt.block_on(load(&mut c, today)).unwrap();
        assert!(!tt.days.is_empty());
        let now = Local
            .from_local_datetime(&today.and_hms_opt(6, 0, 0).unwrap())
            .single()
            .unwrap();

        let first = process(&dir, "demo@x", &tt, &exams, now, "en");
        assert!(first.is_empty(), "first run is the baseline");
        let widget: WidgetData =
            serde_json::from_slice(&std::fs::read(dir.join(WIDGET_FILE)).unwrap()).unwrap();
        assert!(!widget.lessons.is_empty());
        assert!(widget.next.is_some());

        // Forget what was seen (same account): all current demo changes are new once.
        std::fs::write(dir.join(SEEN_FILE), r#"{"account":"demo@x","keys":{}}"#).unwrap();
        let all = process(&dir, "demo@x", &tt, &exams, now, "en");
        assert!(!all.is_empty(), "demo data has changes in the coming week");
        let again = process(&dir, "demo@x", &tt, &exams, now, "en");
        assert!(again.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
