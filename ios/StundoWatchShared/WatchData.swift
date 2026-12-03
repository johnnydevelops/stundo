// The snapshot the iPhone app sends (`watch.json`, written by app/src/watch.rs).
// Decoding is lenient: unknown fields are ignored, missing or malformed ones fall back to
// defaults, and a broken list element is dropped instead of failing the whole snapshot.

import Foundation

struct WatchData: Codable, Equatable {
    var v: Int = 1
    /// RFC 3339.
    var updated: String = ""
    /// Sorted by date.
    var days: [WatchDay] = []
    var homework: [WatchHomework] = []
    var exams: [WatchExam] = []

    init(v: Int = 1, updated: String = "", days: [WatchDay] = [], homework: [WatchHomework] = [], exams: [WatchExam] = []) {
        self.v = v
        self.updated = updated
        self.days = days
        self.homework = homework
        self.exams = exams
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        v = c.lenient(Int.self, .v) ?? 1
        updated = c.lenient(String.self, .updated) ?? ""
        days = c.lossyList(WatchDay.self, .days)
        homework = c.lossyList(WatchHomework.self, .homework)
        exams = c.lossyList(WatchExam.self, .exams)
    }

    static func decode(_ data: Data) -> WatchData? {
        try? JSONDecoder().decode(WatchData.self, from: data)
    }

    /// When the phone took the snapshot.
    var updatedDate: Date? {
        let f = ISO8601DateFormatter()
        if let d = f.date(from: updated) { return d }
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f.date(from: updated)
    }
}

struct WatchDay: Codable, Equatable {
    /// ISO date.
    var date: String = ""
    /// Sorted by start.
    var lessons: [WatchLesson] = []

    init(date: String = "", lessons: [WatchLesson] = []) {
        self.date = date
        self.lessons = lessons
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        date = c.lenient(String.self, .date) ?? ""
        lessons = c.lossyList(WatchLesson.self, .lessons)
    }
}

enum LessonState: String, Codable {
    case regular, cancelled, changed, exam, event
}

struct WatchLesson: Codable, Equatable, Hashable {
    /// "HH:MM"
    var start: String = ""
    var end: String = ""
    var subject: String = ""
    var teacher: String = ""
    var room: String = ""
    /// "regular", "cancelled", "changed", "exam" or "event" (unknown: regular).
    var state: String = "regular"
    /// "#rrggbb"
    var color: String = ""

    init(start: String = "", end: String = "", subject: String = "", teacher: String = "", room: String = "", state: String = "regular", color: String = "") {
        self.start = start
        self.end = end
        self.subject = subject
        self.teacher = teacher
        self.room = room
        self.state = state
        self.color = color
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        start = c.lenient(String.self, .start) ?? ""
        end = c.lenient(String.self, .end) ?? ""
        subject = c.lenient(String.self, .subject) ?? ""
        teacher = c.lenient(String.self, .teacher) ?? ""
        room = c.lenient(String.self, .room) ?? ""
        state = c.lenient(String.self, .state) ?? "regular"
        color = c.lenient(String.self, .color) ?? ""
    }

    var kind: LessonState { LessonState(rawValue: state) ?? .regular }
    var isCancelled: Bool { kind == .cancelled }
}

struct WatchHomework: Codable, Equatable, Identifiable {
    var id: Int64 = 0
    /// ISO date it is due.
    var due: String = ""
    var subject: String = ""
    var text: String = ""

    init(id: Int64 = 0, due: String = "", subject: String = "", text: String = "") {
        self.id = id
        self.due = due
        self.subject = subject
        self.text = text
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = c.lenient(Int64.self, .id) ?? 0
        due = c.lenient(String.self, .due) ?? ""
        subject = c.lenient(String.self, .subject) ?? ""
        text = c.lenient(String.self, .text) ?? ""
    }
}

struct WatchExam: Codable, Equatable {
    /// ISO date.
    var date: String = ""
    /// "HH:MM"
    var start: String = ""
    var end: String = ""
    var subject: String = ""
    var title: String = ""
    var room: String = ""

    init(date: String = "", start: String = "", end: String = "", subject: String = "", title: String = "", room: String = "") {
        self.date = date
        self.start = start
        self.end = end
        self.subject = subject
        self.title = title
        self.room = room
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        date = c.lenient(String.self, .date) ?? ""
        start = c.lenient(String.self, .start) ?? ""
        end = c.lenient(String.self, .end) ?? ""
        subject = c.lenient(String.self, .subject) ?? ""
        title = c.lenient(String.self, .title) ?? ""
        room = c.lenient(String.self, .room) ?? ""
    }
}

// MARK: - Lenient decoding

private struct Lossy<T: Decodable>: Decodable {
    let value: T?
    init(from decoder: Decoder) throws {
        value = try? T(from: decoder)
    }
}

private extension KeyedDecodingContainer {
    func lenient<T: Decodable>(_ type: T.Type, _ key: Key) -> T? {
        (try? decodeIfPresent(T.self, forKey: key)) ?? nil
    }

    func lossyList<T: Decodable>(_ type: T.Type, _ key: Key) -> [T] {
        guard let list = (try? decodeIfPresent([Lossy<T>].self, forKey: key)) ?? nil else { return [] }
        return list.compactMap(\.value)
    }
}
