// Now / next / which day to show, worked out from the watch's own clock (not from the
// snapshot's time), so the app and the complications stay right between syncs. Lesson
// times are the school's wall-clock times, read in the watch's time zone.

import Foundation

/// A lesson placed on the calendar.
struct TimedLesson: Equatable, Hashable {
    let lesson: WatchLesson
    let start: Date
    let end: Date

    func isRunning(at now: Date) -> Bool {
        !lesson.isCancelled && start <= now && now < end
    }
}

/// The day the watch shows and where `now` falls in it.
struct DaySchedule: Equatable {
    /// Midnight of the shown day.
    let date: Date
    /// All lessons of the day (cancelled ones too), sorted by start.
    let lessons: [TimedLesson]
    /// The lesson running at `now` (never a cancelled one).
    let current: TimedLesson?
    /// The first lesson (not cancelled) starting after `now`.
    let next: TimedLesson?

    /// What a complication shows first: the running lesson, else the next one.
    var primary: TimedLesson? { current ?? next }

    /// The lesson after `primary` (not cancelled).
    var following: TimedLesson? {
        guard let p = primary else { return nil }
        return lessons.first { !$0.lesson.isCancelled && $0.start >= p.end && $0 != p }
    }
}

enum Schedule {
    static var calendar: Calendar { Calendar.current }

    /// "2026-12-03" -> midnight of that day (local time zone).
    static func day(_ iso: String) -> Date? {
        let parts = iso.split(separator: "-").compactMap { Int($0) }
        guard parts.count == 3 else { return nil }
        return calendar.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2]))
    }

    static func iso(_ date: Date) -> String {
        let c = calendar.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }

    /// `day` at "HH:MM".
    static func time(_ hhmm: String, on day: Date) -> Date? {
        let parts = hhmm.split(separator: ":").compactMap { Int($0) }
        guard parts.count >= 2 else { return nil }
        return calendar.date(bySettingHour: parts[0], minute: parts[1], second: 0, of: day)
    }

    static func timed(_ day: WatchDay) -> (Date, [TimedLesson])? {
        guard let date = Schedule.day(day.date) else { return nil }
        let lessons = day.lessons.compactMap { l -> TimedLesson? in
            guard let s = time(l.start, on: date), let e = time(l.end, on: date) else { return nil }
            return TimedLesson(lesson: l, start: s, end: max(s, e))
        }.sorted { $0.start < $1.start }
        return (date, lessons)
    }

    /// Today's lessons while any are left, otherwise the next school day's.
    static func schedule(_ data: WatchData?, at now: Date) -> DaySchedule? {
        guard let data else { return nil }
        let today = calendar.startOfDay(for: now)
        let days = data.days.compactMap(timed).filter { !$0.1.isEmpty }.sorted { $0.0 < $1.0 }
        for (date, lessons) in days {
            if date < today { continue }
            if date == today, let last = lessons.map(\.end).max(), last <= now { continue }
            let current = lessons.first { $0.isRunning(at: now) }
            let next = lessons.first { !$0.lesson.isCancelled && $0.start > now }
            return DaySchedule(date: date, lessons: lessons, current: current, next: next)
        }
        return nil
    }

    /// Moments at which what the watch shows changes: every lesson start and end, and
    /// every midnight between now and the last day of the snapshot. Used for the widget
    /// timeline, so complications flip without the phone.
    static func boundaries(_ data: WatchData?, after now: Date, limit: Int = 200) -> [Date] {
        guard let data else { return [] }
        var dates = Set<Date>()
        for day in data.days {
            guard let (date, lessons) = timed(day) else { continue }
            dates.insert(date)
            for l in lessons {
                dates.insert(l.start)
                dates.insert(l.end)
            }
        }
        return Array(dates.filter { $0 > now }.sorted().prefix(limit))
    }

    /// Whole days from today to `iso` (0 = today, negative = past).
    static func daysUntil(_ iso: String, from now: Date) -> Int? {
        guard let d = day(iso) else { return nil }
        return calendar.dateComponents([.day], from: calendar.startOfDay(for: now), to: d).day
    }
}
