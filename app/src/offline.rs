//! Taking the class register without a connection (like Untis Mobile's offline mode):
//! register changes that fail for network reasons are kept in a queue on disk, shown in
//! the register at once, and sent in order once the server is reachable again.
//!
//! Registers are cached per lesson (and today's are fetched ahead for teachers), so a
//! lesson's register opens offline.

use super::*;
use serde::{Deserialize, Serialize};
use untis_core::teacher::{EventDraft, LessonHomework, LessonRegister, RegisterEvent, StudentAbsence, TeacherData};

const QUEUE: &str = "register-queue";

/// One register change, replayable later.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Op {
    /// 0 present, 1 absent (whole lesson), 2 late.
    Attendance { tt_ids: Vec<i64>, student: i64, choice: i32, start: chrono::NaiveDateTime, end: chrono::NaiveDateTime },
    Checked { tt_ids: Vec<i64> },
    Topic { tt_ids: Vec<i64>, text: String },
    Homework { tt_ids: Vec<i64>, homework: LessonHomework },
    Entry { tt_ids: Vec<i64>, draft: EventDraft },
}

impl Op {
    fn tt_ids(&self) -> &[i64] {
        match self {
            Op::Attendance { tt_ids, .. }
            | Op::Checked { tt_ids }
            | Op::Topic { tt_ids, .. }
            | Op::Homework { tt_ids, .. }
            | Op::Entry { tt_ids, .. } => tt_ids,
        }
    }

    pub fn applies_to(&self, tt_ids: &[i64]) -> bool {
        self.tt_ids().first() == tt_ids.first()
    }

    /// Sends the change. Attendance reads the register first, so it replaces whatever the
    /// server has for the student (also when queued for a while).
    pub async fn run(&self, c: &mut Client) -> untis_core::Result<()> {
        match self {
            Op::Attendance { tt_ids, student, choice, start, end } => {
                let reg = c.lesson_register(tt_ids).await?;
                for a in reg.absences_of(*student) {
                    c.delete_absence(a.id).await?;
                }
                match choice {
                    1 => {
                        c.mark_absent(tt_ids[0], *student, start.time(), end.time()).await?;
                    }
                    2 => {
                        c.mark_late(tt_ids[0], *student).await?;
                    }
                    _ => {}
                }
                Ok(())
            }
            Op::Checked { tt_ids } => c.set_absences_checked(tt_ids).await,
            Op::Topic { tt_ids, text } => c.save_topic(tt_ids[0], text).await,
            Op::Homework { tt_ids, homework } => c.save_homework(tt_ids[0], homework).await.map(|_| ()),
            Op::Entry { tt_ids, draft } => c.save_event(tt_ids[0], draft).await.map(|_| ()),
        }
    }

    /// Shows the change in a (cached) register before the server has it. Made-up ids
    /// are negative.
    pub fn apply(&self, reg: &mut LessonRegister, td: Option<&TeacherData>, n: i64) {
        let fmt = |d: chrono::NaiveDateTime| d.format("%Y-%m-%dT%H:%M").to_string();
        match self {
            Op::Attendance { student, choice, start, end, .. } => {
                reg.absences.retain(|a| a.student_id != *student);
                let (reason, until) = match choice {
                    1 => (td.map_or(0, |t| t.default_absence_reason_id), *end),
                    2 => (td.map_or(0, |t| t.default_lateness_reason_id), (*start + chrono::Duration::minutes(5)).min(*end)),
                    _ => return,
                };
                let name = td
                    .and_then(|t| t.absence_reasons.iter().find(|r| r.id == reason))
                    .map(|r| r.name.clone())
                    .unwrap_or_default();
                reg.absences.push(StudentAbsence {
                    id: -n,
                    student_id: *student,
                    start_date_time: fmt(*start),
                    end_date_time: fmt(until),
                    absence_reason_id: reason,
                    absence_reason: name,
                    ..Default::default()
                });
            }
            Op::Checked { .. } => reg.absence_checked = true,
            Op::Topic { text, .. } => reg.topic = text.trim().to_string(),
            Op::Homework { homework, .. } => {
                let mut h = homework.clone();
                h.id = -n;
                reg.homework.push(h);
            }
            Op::Entry { draft, .. } => reg.events.push(RegisterEvent {
                id: -n,
                event_reason_id: draft.reason_id,
                element_id: draft.element_id,
                element_type: if draft.for_class { "CLASS" } else { "STUDENT" }.into(),
                text: draft.text.trim().to_string(),
                date_time: fmt(draft.at),
                write: false,
                delete: false,
            }),
        }
    }
}

/// `STUNDO_OFFLINE=1` (Android: `debug.stundo.offline`) makes the Teacher demo's
/// register act as if offline. Only read while a demo account is active.
pub fn simulate_from_settings() {
    let on = st(|s| s.account.as_ref().is_some_and(|a| a.is_demo()))
        && crate::features::dev_setting("STUNDO_OFFLINE", "debug.stundo.offline").is_some_and(|v| v == "1");
    untis_core::demo::SIMULATE_OFFLINE.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn queue() -> Vec<Op> {
    store().cache_get::<Vec<Op>>(QUEUE).map(|(q, _)| q).unwrap_or_default()
}

fn save_queue(q: &[Op]) {
    store().cache_put(QUEUE, &q.to_vec());
}

fn register_key(tt_ids: &[i64]) -> String {
    format!("register-{}", tt_ids.first().copied().unwrap_or(0))
}

pub fn cache_register(reg: &LessonRegister) {
    store().cache_put(&register_key(&reg.tt_ids), reg);
}

/// The saved register of a lesson, with the queued changes on top.
pub fn cached_register(tt_ids: &[i64], td: Option<&TeacherData>) -> Option<LessonRegister> {
    let (mut reg, _) = store().cache_get::<LessonRegister>(&register_key(tt_ids))?;
    for (i, op) in queue().iter().enumerate() {
        if op.tt_ids().first() == tt_ids.first() {
            op.apply(&mut reg, td, i as i64 + 1);
        }
    }
    Some(reg)
}

/// Queues a change that could not be sent.
pub fn enqueue(op: Op) {
    let mut q = queue();
    q.push(op);
    save_queue(&q);
}

/// Sends the queued changes in order (call with the client locked). Stops at the first
/// network error; a change the server refuses is dropped and its error returned.
pub async fn flush(c: &mut Client) -> (usize, Option<untis_core::Error>) {
    let mut q = queue();
    let mut refused = None;
    while let Some(op) = q.first().cloned() {
        match op.run(c).await {
            Ok(()) => {
                q.remove(0);
            }
            Err(e) if e.is_network() => {
                refused.get_or_insert(e);
                break;
            }
            Err(e) => {
                q.remove(0);
                refused = Some(e);
            }
        }
        save_queue(&q);
    }
    (q.len(), refused)
}

/// Fetches today's lessons' registers ahead (teachers), so they open offline.
pub fn prefetch(ids: Vec<Vec<i64>>) {
    if ids.is_empty() {
        return;
    }
    runtime().spawn(async move {
        let handle = client();
        let mut guard = handle.lock().await;
        let Ok(c) = ensure(&mut guard).await else { return };
        for tt in ids {
            if let Ok(reg) = c.lesson_register(&tt).await {
                cache_register(&reg);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_changes_show_in_the_register() {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 12, 3).unwrap().and_hms_opt(8, 0, 0).unwrap();
        let mut reg = LessonRegister { tt_ids: vec![1], ..Default::default() };
        let ops = [
            Op::Attendance { tt_ids: vec![1], student: 7, choice: 2, start: at, end: at + chrono::Duration::minutes(45) },
            Op::Topic { tt_ids: vec![1], text: " Brüche ".into() },
            Op::Checked { tt_ids: vec![1] },
        ];
        for (i, op) in ops.iter().enumerate() {
            op.apply(&mut reg, None, i as i64 + 1);
        }
        let a = reg.absences_of(7).next().unwrap();
        assert!(a.id < 0);
        assert_eq!((a.end().unwrap() - a.start().unwrap()).num_minutes(), 5);
        assert_eq!(reg.topic, "Brüche");
        assert!(reg.absence_checked);
        // Round trip through the queue's JSON.
        let json = serde_json::to_string(&ops.to_vec()).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Op>>(&json).unwrap(), ops.to_vec());
    }
}
