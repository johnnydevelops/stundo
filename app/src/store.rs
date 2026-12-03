//! On-device persistence: saved accounts, settings, local homework state and a JSON
//! cache of the last data per view.
//!
//! Everything lives in the app's private data directory (on Android the app sandbox).
//! Accounts include credentials so sessions can be renewed without asking again; they
//! are encrypted with an OS-held key via [`crate::platform::Platform::seal`] (Android
//! Keystore / iOS Keychain) and only fall back to plain private storage where no such
//! key store exists (desktop development).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Account {
    Password {
        server: String,
        school: String,
        school_name: String,
        user: String,
        password: String,
    },
    Secret {
        server: String,
        school: String,
        school_name: String,
        user: String,
        secret: String,
    },
    Demo,
    /// Demo of a parent account with two children.
    DemoParent,
    /// Demo of a teacher account (class register).
    DemoTeacher,
}

impl Account {
    pub fn school_name(&self) -> &str {
        match self {
            Account::Password { school_name, .. } | Account::Secret { school_name, .. } => {
                school_name
            }
            Account::Demo | Account::DemoParent | Account::DemoTeacher => untis_core::demo::DEMO_SCHOOL,
        }
    }

    pub fn user(&self) -> &str {
        match self {
            Account::Password { user, .. } | Account::Secret { user, .. } => user,
            // Shown as the user name, like a real login name.
            Account::Demo => "Alex",
            Account::DemoParent => "Kim",
            Account::DemoTeacher => "Schneider",
        }
    }

    pub fn server(&self) -> &str {
        match self {
            Account::Password { server, .. } | Account::Secret { server, .. } => server,
            Account::Demo | Account::DemoParent | Account::DemoTeacher => "",
        }
    }

    pub fn is_demo(&self) -> bool {
        matches!(self, Account::Demo | Account::DemoParent | Account::DemoTeacher)
    }

    /// Stable id for per-account cache directories (no credentials involved).
    pub fn key(&self) -> String {
        let ident = format!("{}|{}|{}", self.user(), self.server(), self.school_name());
        // FNV-1a, enough to separate a handful of accounts.
        let mut h: u64 = 0xcbf29ce484222325;
        for b in ident.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        format!("{h:016x}")
    }
}

/// User preferences.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Notify about substitutions, cancellations and new exams (background sync).
    pub change_notifications: bool,
    pub sync_minutes: u32,
    /// Remind about open homework the day before it is due.
    pub homework_reminders: bool,
    /// Remind about upcoming exams.
    pub exam_reminders: bool,
    /// Days before an exam to remind (any of 14, 7, 3, 2, 1).
    pub exam_reminder_days: Vec<u32>,
    /// Days before homework is due to remind (1 and/or 2).
    pub homework_reminder_days: Vec<u32>,
    /// "HH:MM" on the day before the due date.
    pub reminder_time: String,
    /// Grading scale chosen in the grade calculator; `None` = guessed from the marks
    /// and the language.
    pub grade_scale: Option<crate::views::GradeScale>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            change_notifications: false,
            sync_minutes: 60,
            homework_reminders: false,
            exam_reminders: false,
            exam_reminder_days: vec![7, 3, 1],
            homework_reminder_days: vec![1],
            reminder_time: "18:00".into(),
            grade_scale: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Accounts {
    accounts: Vec<Account>,
    active: usize,
}

#[derive(Serialize, Deserialize)]
struct Cached<T> {
    saved: DateTime<Local>,
    data: T,
}

#[derive(Clone)]
pub struct Store {
    dir: PathBuf,
    /// Cache sub-directory of the active account (and child, for parents).
    scope: Arc<RwLock<String>>,
}

const SEALED: u8 = b'S';
const PLAIN: u8 = b'P';

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(dir.join("cache"));
        let store = Self {
            dir,
            scope: Arc::new(RwLock::new(String::new())),
        };
        store.migrate_single_account();
        store.reseal_plain_accounts();
        if let Some(a) = store.load_account() {
            store.set_scope(&a.key());
        }
        store
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    // --- accounts -------------------------------------------------------------

    /// Accounts saved in plain form (before the platform could seal, e.g. by an older
    /// app version) are sealed on the first start that can.
    fn reseal_plain_accounts(&self) {
        let Ok(bytes) = std::fs::read(self.accounts_path()) else {
            return;
        };
        let Some((&PLAIN, json)) = bytes.split_first() else {
            return;
        };
        if let Some(sealed) = crate::platform::get().seal(json) {
            let mut out = Vec::with_capacity(sealed.len() + 1);
            out.push(SEALED);
            out.extend(sealed);
            write_private(&self.accounts_path(), &out);
            log::info!("sealed the saved accounts");
        }
    }

    fn accounts_path(&self) -> PathBuf {
        self.dir.join("accounts.bin")
    }

    fn read_accounts(&self) -> Accounts {
        let Ok(bytes) = std::fs::read(self.accounts_path()) else {
            return Accounts::default();
        };
        let json = match bytes.split_first() {
            Some((&SEALED, rest)) => match crate::platform::get().unseal(rest) {
                Some(j) => j,
                None => {
                    log::warn!("accounts are sealed but could not be unsealed");
                    return Accounts::default();
                }
            },
            Some((&PLAIN, rest)) => rest.to_vec(),
            _ => return Accounts::default(),
        };
        serde_json::from_slice(&json).unwrap_or_default()
    }

    fn write_accounts(&self, accounts: &Accounts) {
        let Ok(json) = serde_json::to_vec(accounts) else {
            return;
        };
        let mut out = Vec::with_capacity(json.len() + 32);
        match crate::platform::get().seal(&json) {
            Some(sealed) => {
                out.push(SEALED);
                out.extend(sealed);
            }
            None => {
                out.push(PLAIN);
                out.extend(json);
            }
        }
        write_private(&self.accounts_path(), &out);
    }

    /// Earlier versions stored one plain `account.json`; move it into `accounts.bin`.
    fn migrate_single_account(&self) {
        let old = self.dir.join("account.json");
        let Ok(bytes) = std::fs::read(&old) else {
            return;
        };
        if let Ok(account) = serde_json::from_slice::<Account>(&bytes) {
            let mut all = self.read_accounts();
            if !all.accounts.contains(&account) {
                all.accounts.push(account);
                all.active = all.accounts.len() - 1;
            }
            self.write_accounts(&all);
        }
        let _ = std::fs::remove_file(old);
    }

    /// The active account.
    pub fn load_account(&self) -> Option<Account> {
        let all = self.read_accounts();
        all.accounts.get(all.active).cloned()
    }

    pub fn accounts(&self) -> (Vec<Account>, usize) {
        let all = self.read_accounts();
        (all.accounts, all.active)
    }

    /// Adds (or updates) an account and makes it active.
    pub fn save_account(&self, account: &Account) {
        let mut all = self.read_accounts();
        let key = account.key();
        match all.accounts.iter().position(|a| a.key() == key) {
            Some(i) => {
                all.accounts[i] = account.clone();
                all.active = i;
            }
            None => {
                all.accounts.push(account.clone());
                all.active = all.accounts.len() - 1;
            }
        }
        self.write_accounts(&all);
        self.set_scope(&key);
    }

    pub fn set_active(&self, index: usize) -> Option<Account> {
        let mut all = self.read_accounts();
        let account = all.accounts.get(index)?.clone();
        all.active = index;
        self.write_accounts(&all);
        self.set_scope(&account.key());
        Some(account)
    }

    /// Removes the active account and its cache; returns the next account, if any.
    pub fn remove_active(&self) -> Option<Account> {
        let mut all = self.read_accounts();
        if all.active < all.accounts.len() {
            let removed = all.accounts.remove(all.active);
            let _ = std::fs::remove_dir_all(self.dir.join("cache").join(removed.key()));
        }
        all.active = 0;
        self.write_accounts(&all);
        let next = all.accounts.first().cloned();
        if let Some(a) = &next {
            self.set_scope(&a.key());
        }
        next
    }

    /// Selects the cache scope: account key, plus child id for parent accounts.
    pub fn set_scope(&self, scope: &str) {
        if let Ok(mut s) = self.scope.write() {
            *s = scope.to_string();
        }
        let _ = std::fs::create_dir_all(self.cache_dir());
    }

    // --- settings & local state ----------------------------------------------

    pub fn settings(&self) -> Settings {
        std::fs::read(self.dir.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, s: &Settings) {
        if let Ok(json) = serde_json::to_vec_pretty(s) {
            write_private(&self.dir.join("settings.json"), &json);
        }
    }

    fn done_path(&self) -> PathBuf {
        self.cache_dir().join("homework_done.json")
    }

    /// Homework ids the user ticked off locally.
    pub fn homework_done(&self) -> BTreeSet<i64> {
        std::fs::read(self.done_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn set_homework_done(&self, id: i64, done: bool) {
        let mut set = self.homework_done();
        if done {
            set.insert(id);
        } else {
            set.remove(&id);
        }
        if let Ok(json) = serde_json::to_vec(&set) {
            write_private(&self.done_path(), &json);
        }
    }

    // --- cache -----------------------------------------------------------------

    fn cache_dir(&self) -> PathBuf {
        let scope = self.scope.read().map(|s| s.clone()).unwrap_or_default();
        self.dir.join("cache").join(scope)
    }

    fn cache_path(&self, key: &str) -> PathBuf {
        let safe: String = key
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.cache_dir().join(format!("{safe}.json"))
    }

    pub fn cache_get<T: DeserializeOwned>(&self, key: &str) -> Option<(T, DateTime<Local>)> {
        let bytes = std::fs::read(self.cache_path(key)).ok()?;
        let c: Cached<T> = serde_json::from_slice(&bytes).ok()?;
        Some((c.data, c.saved))
    }

    pub fn cache_put<T: Serialize>(&self, key: &str, data: &T) {
        let c = Cached {
            saved: Local::now(),
            data,
        };
        if let Ok(json) = serde_json::to_vec(&c) {
            write_private(&self.cache_path(key), &json);
        }
    }

    /// Writes a file into the data directory root (e.g. `widget.json`).
    pub fn write_file(&self, name: &str, bytes: &[u8]) {
        write_private(&self.dir.join(name), bytes);
    }
}

/// Writes atomically, readable only by the owner on Unix.
fn write_private(path: &std::path::Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, bytes).is_err() {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    let _ = std::fs::rename(&tmp, path);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("stundo-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn accounts_roundtrip_and_migration() {
        let dir = tmp();
        std::fs::create_dir_all(&dir).unwrap();
        // old single-account format
        std::fs::write(dir.join("account.json"), br#"{"kind":"demo"}"#).unwrap();
        let s = Store::new(dir.clone());
        assert_eq!(s.load_account(), Some(Account::Demo));
        assert!(!dir.join("account.json").exists());

        s.save_account(&Account::DemoParent);
        assert_eq!(s.accounts().0.len(), 2);
        assert_eq!(s.load_account(), Some(Account::DemoParent));
        s.set_active(0);
        assert_eq!(s.load_account(), Some(Account::Demo));
        assert_eq!(s.remove_active(), Some(Account::DemoParent));

        s.set_homework_done(7, true);
        assert!(s.homework_done().contains(&7));
        let _ = std::fs::remove_dir_all(dir);
    }
}
