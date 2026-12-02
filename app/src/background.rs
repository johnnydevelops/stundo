//! Background work shared by the app and the Android background worker / widget.
//!
//! The app writes `widget.json` (see [`WidgetData`]) whenever today's timetable is
//! loaded; the Android widget renders it. The background worker calls
//! [`check_changes`] periodically to refresh that file and to report new
//! substitutions/cancellations as notifications.

use serde::{Deserialize, Serialize};

/// Contents of `<data dir>/widget.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WidgetLesson {
    pub start: String,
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
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeNotice {
    pub id: i64,
    pub title: String,
    pub body: String,
}

/// STUB: implemented by the Android platform work. Logs in with the saved account,
/// loads the next days, updates `widget.json` and returns new changes since the
/// previous check.
pub fn check_changes(_data_dir: &std::path::Path) -> Vec<ChangeNotice> {
    Vec::new()
}
