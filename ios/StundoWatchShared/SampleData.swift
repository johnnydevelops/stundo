// Placeholder data for complication placeholders and previews, plus date shifting for
// the Debug sample snapshot.

import Foundation

enum SampleData {
    /// A plausible day around `now` (for placeholders, never saved).
    static func preview(now: Date) -> WatchData {
        let today = Schedule.iso(now)
        return WatchData(updated: ISO8601DateFormatter().string(from: now), days: [
            WatchDay(date: today, lessons: [
                WatchLesson(start: "08:00", end: "08:45", subject: "Mathematik", room: "R104", color: "#4f8ef7"),
                WatchLesson(start: "10:45", end: "11:30", subject: "Physik", room: "PH1", color: "#c45ad6"),
                WatchLesson(start: "11:35", end: "12:20", subject: "Sport", room: "TH", color: "#8a939c"),
            ]),
        ])
    }

    /// Moves every date in the snapshot by the same number of days, so its first day is
    /// today; `updated` becomes `now`.
    static func shiftedToToday(_ data: WatchData, now: Date) -> WatchData {
        let cal = Calendar.current
        let first = data.days.compactMap { Schedule.day($0.date) }.min() ?? cal.startOfDay(for: now)
        let delta = cal.dateComponents([.day], from: first, to: cal.startOfDay(for: now)).day ?? 0
        func shift(_ iso: String) -> String {
            guard let d = Schedule.day(iso), let s = cal.date(byAdding: .day, value: delta, to: d) else { return iso }
            return Schedule.iso(s)
        }
        var out = data
        out.updated = ISO8601DateFormatter().string(from: now)
        out.days = data.days.map { WatchDay(date: shift($0.date), lessons: $0.lessons) }
        out.homework = data.homework.map { var h = $0; h.due = shift(h.due); return h }
        out.exams = data.exams.map { var e = $0; e.date = shift(e.date); return e }
        return out
    }
}
