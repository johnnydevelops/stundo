use serde::{Deserialize, Serialize};

/// A school from the public school directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchoolInfo {
    /// Host name, e.g. `nessa.webuntis.com`.
    pub server: String,
    /// The `school=` login name.
    pub login_name: String,
    pub display_name: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub school_id: i64,
}

/// Result of JSON-RPC `authenticate`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub session_id: String,
    /// 5 = student, 2 = teacher, 12 = parent (legal guardian).
    #[serde(default)]
    pub person_type: i64,
    #[serde(default)]
    pub person_id: i64,
    #[serde(default)]
    pub klasse_id: i64,
}

/// WebUntis element types, as used in timetable requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i64)]
pub enum ElementType {
    Class = 1,
    Teacher = 2,
    Subject = 3,
    Room = 4,
    Student = 5,
}
