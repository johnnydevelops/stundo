// Labels shared by the app and the complications.

import SwiftUI

extension WatchLesson {
    /// The subject's color from the phone ("#rrggbb"), gray if missing.
    var tint: Color { Color(hex: color) ?? .gray }

    var stateLabel: String? {
        switch kind {
        case .regular: return nil
        case .cancelled: return String(localized: "Cancelled")
        case .changed: return String(localized: "Changed")
        case .exam: return String(localized: "Exam")
        case .event: return String(localized: "Event")
        }
    }

    /// "R104" or "" — with the subject as fallback where something has to be shown.
    var place: String { room.trimmingCharacters(in: .whitespaces) }
}

extension Color {
    init?(hex: String) {
        var s = hex.trimmingCharacters(in: .whitespaces)
        if s.hasPrefix("#") { s.removeFirst() }
        guard s.count == 6, let v = UInt32(s, radix: 16) else { return nil }
        self.init(
            red: Double((v >> 16) & 0xff) / 255,
            green: Double((v >> 8) & 0xff) / 255,
            blue: Double(v & 0xff) / 255)
    }
}

enum Format {
    /// "10:45" (12-hour locales without AM/PM: school hours are unambiguous and
    /// space on the watch is tight).
    static func time(_ date: Date) -> String {
        date.formatted(.dateTime.hour(.defaultDigits(amPM: .omitted)).minute())
    }

    static func range(_ l: TimedLesson) -> String {
        "\(time(l.start))–\(time(l.end))"
    }

    /// "Today", "Tomorrow", or e.g. "Fri, 4 Dec".
    static func dayName(_ date: Date, now: Date) -> String {
        let cal = Calendar.current
        if cal.isDate(date, inSameDayAs: now) { return String(localized: "Today") }
        if let t = cal.date(byAdding: .day, value: 1, to: cal.startOfDay(for: now)), cal.isDate(date, inSameDayAs: t) {
            return String(localized: "Tomorrow")
        }
        return date.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated))
    }

    /// Short day for tight spots: "Today", "Tomorrow" or "Fri".
    static func shortDayName(_ date: Date, now: Date) -> String {
        let cal = Calendar.current
        if cal.isDate(date, inSameDayAs: now) { return String(localized: "Today") }
        if let t = cal.date(byAdding: .day, value: 1, to: cal.startOfDay(for: now)), cal.isDate(date, inSameDayAs: t) {
            return String(localized: "Tomorrow")
        }
        return date.formatted(.dateTime.weekday(.abbreviated))
    }

    /// "today", "tomorrow", "in 7 days".
    static func countdown(days: Int) -> String {
        switch days {
        case ..<1: return String(localized: "today")
        case 1: return String(localized: "tomorrow")
        default: return String(localized: "in \(days) days")
        }
    }

    /// "Updated 3 days ago" for snapshots older than a day, else nil.
    static func staleNote(_ data: WatchData, now: Date) -> String? {
        guard let updated = data.updatedDate, now.timeIntervalSince(updated) > 24 * 3600 else { return nil }
        let rel = RelativeDateTimeFormatter()
        rel.unitsStyle = .full
        return String(localized: "Updated \(rel.localizedString(for: updated, relativeTo: now))")
    }
}
