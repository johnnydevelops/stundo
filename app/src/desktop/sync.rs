//! Background sync while the app runs: checks for timetable changes every N minutes
//! (the same check the Android background worker runs) and notifies about new ones.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use super::notify::Notifier;

struct Running {
    minutes: u32,
    /// Set to true (and notified) to stop the thread.
    stop: Arc<(Mutex<bool>, Condvar)>,
}

pub struct BackgroundSync {
    data_dir: PathBuf,
    notifier: Notifier,
    running: Mutex<Option<Running>>,
}

impl BackgroundSync {
    pub fn new(data_dir: PathBuf, notifier: Notifier) -> Self {
        Self {
            data_dir,
            notifier,
            running: Mutex::new(None),
        }
    }

    pub fn set(&self, enabled: bool, minutes: u32) {
        let minutes = minutes.max(15);
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        if enabled && running.as_ref().is_some_and(|r| r.minutes == minutes) {
            return;
        }
        if let Some(r) = running.take() {
            // Don't join: a check in progress finishes on its own and then exits.
            let (lock, cvar) = &*r.stop;
            *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
            cvar.notify_all();
            log::info!("background sync stopped");
        }
        if !enabled {
            return;
        }
        let stop = Arc::new((Mutex::new(false), Condvar::new()));
        let thread_stop = stop.clone();
        let dir = self.data_dir.clone();
        let notifier = self.notifier.clone();
        let spawned = std::thread::Builder::new()
            .name("background-sync".into())
            .spawn(move || run(dir, notifier, minutes, thread_stop));
        match spawned {
            Ok(_) => {
                log::info!("background sync every {minutes} min");
                *running = Some(Running { minutes, stop });
            }
            Err(e) => log::warn!("background sync: could not start: {e}"),
        }
    }
}

fn run(dir: PathBuf, notifier: Notifier, minutes: u32, stop: Arc<(Mutex<bool>, Condvar)>) {
    let (lock, cvar) = &*stop;
    // Give the app a moment to finish its own start-up requests first.
    let mut wait = Duration::from_secs(30);
    loop {
        let stopped = lock.lock().unwrap_or_else(|e| e.into_inner());
        let (stopped, _) = cvar
            .wait_timeout_while(stopped, wait, |s| !*s)
            .unwrap_or_else(|e| e.into_inner());
        if *stopped {
            return;
        }
        drop(stopped);
        let notices = stundo::background::check_changes(&dir);
        log::info!("background check: {} new change(s)", notices.len());
        for n in notices {
            notifier.show(n.id, &n.title, &n.body);
        }
        wait = Duration::from_secs(minutes as u64 * 60);
    }
}
