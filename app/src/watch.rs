//! Snapshot for the watch apps (Wear OS, watchOS): `<data dir>/watch.json`.
//!
//! The phone app writes it whenever today's data is loaded (and the Android background
//! check refreshes the timetable part), then [`crate::platform::Platform::refresh_widget`]
//! hands it to the watch (Wear Data Layer on Android, WatchConnectivity on iOS). The
//! watch never logs in itself; it renders the latest snapshot and works out the current
//! and next lesson from its own clock, so it stays right between syncs.
//!
//! The format is versioned (`v`); watch apps ignore unknown fields. Times are local
//! wall-clock times of the school ("HH:MM"), dates are ISO ("YYYY-MM-DD").
//!
//! Runs without Slint (also in the Android background worker).

use std::collections::BTreeSet;
use std::path::Path;

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use untis_core::{Exam, HomeworkData};

pub use crate::background::WidgetLesson as WatchLesson;

pub const WATCH_FILE: &str = "watch.json";
pub const WATCH_VERSION: u32 = 1;
/// Homework due up to this many days ahead is sent.
const HOMEWORK_DAYS: i64 = 14;
/// Exams up to this many days ahead are sent.
const EXAM_DAYS: i64 = 60;
const MAX_HOMEWORK: usize = 30;
const MAX_EXAMS: usize = 15;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchData {
    /// Format version, [`WATCH_VERSION`].
    pub v: u32,
    /// When this snapshot was taken, RFC 3339.
    pub updated: String,
    /// Today (if known) and the following school days, sorted by date.
    pub days: Vec<WatchDay>,
    /// Open homework (not done), sorted by due date.
    pub homework: Vec<WatchHomework>,
    /// Upcoming exams, sorted by start.
    pub exams: Vec<WatchExam>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchDay {
    /// ISO date.
    pub date: String,
    /// Sorted by start; same fields as the Android widget's lessons.
    pub lessons: Vec<WatchLesson>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchHomework {
    pub id: i64,
    /// ISO date it is due.
    pub due: String,
    pub subject: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchExam {
    /// ISO date.
    pub date: String,
    /// "HH:MM"
    pub start: String,
    /// "HH:MM"
    pub end: String,
    pub subject: String,
    /// E.g. "Mathematik Schulaufgabe".
    pub title: String,
    pub room: String,
}

/// Open homework due from `today` up to two weeks ahead (locally ticked-off ones left out).
pub fn homework(hw: &HomeworkData, done: &BTreeSet<i64>, today: NaiveDate) -> Vec<WatchHomework> {
    let mut list: Vec<_> = hw
        .homeworks
        .iter()
        .filter(|h| !h.completed && !done.contains(&h.id))
        .filter(|h| h.due_date >= today && (h.due_date - today).num_days() <= HOMEWORK_DAYS)
        .collect();
    list.sort_by_key(|h| (h.due_date, h.id));
    list.into_iter()
        .take(MAX_HOMEWORK)
        .map(|h| WatchHomework {
            id: h.id,
            due: h.due_date.to_string(),
            subject: hw
                .lessons
                .iter()
                .find(|l| l.id == h.lesson_id)
                .map(|l| l.subject.clone())
                .unwrap_or_default(),
            text: h.text.trim().to_string(),
        })
        .collect()
}

/// Exams that haven't ended yet, up to two months ahead.
pub fn exams(exams: &[Exam], now: NaiveDateTime) -> Vec<WatchExam> {
    let mut list: Vec<_> = exams
        .iter()
        .filter(|e| e.exam_date.and_time(e.end_time) > now)
        .filter(|e| (e.exam_date - now.date()).num_days() <= EXAM_DAYS)
        .collect();
    list.sort_by_key(|e| (e.exam_date, e.start_time));
    list.into_iter()
        .take(MAX_EXAMS)
        .map(|e| WatchExam {
            date: e.exam_date.to_string(),
            start: e.start_time.format("%H:%M").to_string(),
            end: e.end_time.format("%H:%M").to_string(),
            subject: e.subject.clone(),
            title: exam_title(e),
            room: e.rooms.join(", "),
        })
        .collect()
}

/// Like `features::exam_title` (which needs the UI): "Mathematik Schulaufgabe".
fn exam_title(e: &Exam) -> String {
    let name = e.name.trim();
    if name.is_empty() {
        e.subject.clone()
    } else if name.starts_with(e.subject.as_str()) {
        name.to_string()
    } else {
        format!("{} {}", e.subject, name)
    }
}

impl WatchData {
    pub fn new(
        now: DateTime<Local>,
        mut days: Vec<WatchDay>,
        homework: Vec<WatchHomework>,
        exams: Vec<WatchExam>,
    ) -> Self {
        days.retain(|d| !d.lessons.is_empty());
        days.sort_by(|a, b| a.date.cmp(&b.date));
        days.dedup_by(|a, b| a.date == b.date);
        WatchData {
            v: WATCH_VERSION,
            updated: now.to_rfc3339(),
            days,
            homework,
            exams,
        }
    }

    pub fn read(dir: &Path) -> Option<Self> {
        let bytes = std::fs::read(dir.join(WATCH_FILE)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn write(&self, dir: &Path) {
        if let Ok(json) = serde_json::to_vec(self) {
            let path = dir.join(WATCH_FILE);
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }
}

/// Drops homework the user ticked off on the phone from the saved snapshot (un-ticking
/// brings it back with the next full refresh). Returns whether the file changed.
pub fn set_homework_done(dir: &Path, id: i64, done: bool) -> bool {
    let Some(mut w) = WatchData::read(dir) else {
        return false;
    };
    if !done {
        return false;
    }
    let before = w.homework.len();
    w.homework.retain(|h| h.id != id);
    if w.homework.len() == before {
        return false;
    }
    w.write(dir);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Days, TimeZone};
    use untis_core::Backend;

    #[test]
    fn snapshot_from_demo() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut c = untis_core::Client::Demo(untis_core::Demo::new(today));
        let (hw, ex) = rt.block_on(async {
            (
                c.homework(today, today + Days::new(14)).await.unwrap(),
                c.exams(today, today + Days::new(60)).await.unwrap(),
            )
        });
        let now = Local.from_local_datetime(&today.and_hms_opt(7, 0, 0).unwrap()).unwrap();
        let h = homework(&hw, &BTreeSet::new(), today);
        assert!(h.windows(2).all(|w| w[0].due <= w[1].due));
        let e = exams(&ex, now.naive_local());
        assert!(e.iter().all(|e| e.date >= today.to_string()));

        let dir = std::env::temp_dir().join(format!("stundo-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let w = WatchData::new(now, vec![], h.clone(), e);
        w.write(&dir);
        assert_eq!(WatchData::read(&dir), Some(w));
        if let Some(first) = h.first() {
            assert!(set_homework_done(&dir, first.id, true));
            assert!(WatchData::read(&dir).unwrap().homework.iter().all(|x| x.id != first.id));
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
