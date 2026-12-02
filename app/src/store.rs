//! On-device persistence: the saved account and a JSON cache of the last data per view.
//!
//! Everything lives in the app's private data directory (on Android the app sandbox,
//! which other apps can't read). Credentials are kept so the session can be renewed
//! without asking the user again.

use std::path::PathBuf;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Debug, Clone, Serialize, Deserialize)]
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
}

impl Account {
    pub fn school_name(&self) -> &str {
        match self {
            Account::Password { school_name, .. } | Account::Secret { school_name, .. } => {
                school_name
            }
            Account::Demo => untis_core::demo::DEMO_SCHOOL,
        }
    }

    pub fn user(&self) -> &str {
        match self {
            Account::Password { user, .. } | Account::Secret { user, .. } => user,
            Account::Demo => "demo",
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Cached<T> {
    saved: DateTime<Local>,
    data: T,
}

#[derive(Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(dir.join("cache"));
        Self { dir }
    }

    fn account_path(&self) -> PathBuf {
        self.dir.join("account.json")
    }

    pub fn load_account(&self) -> Option<Account> {
        let bytes = std::fs::read(self.account_path()).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn save_account(&self, account: &Account) {
        if let Ok(json) = serde_json::to_vec_pretty(account) {
            write_private(&self.account_path(), &json);
        }
    }

    /// Removes the account and all cached data.
    pub fn clear(&self) {
        let _ = std::fs::remove_file(self.account_path());
        let _ = std::fs::remove_dir_all(self.dir.join("cache"));
        let _ = std::fs::create_dir_all(self.dir.join("cache"));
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
        self.dir.join("cache").join(format!("{safe}.json"))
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
}

/// Writes atomically, readable only by the owner on Unix.
fn write_private(path: &std::path::Path, bytes: &[u8]) {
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
