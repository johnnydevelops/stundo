// `watch.json` in the App Group container shared by the watch app (which writes it when
// the phone sends a snapshot) and the complications (which read it).

import Foundation

enum SnapshotStore {
    /// `group.<iPhone bundle id>`, from the Info.plist (set from STUNDO_BUNDLE_ID).
    static let appGroup = Bundle.main.object(forInfoDictionaryKey: "StundoAppGroup") as? String
        ?? "group.dev.johnnydevelops.stundo"
    static let fileName = "watch.json"

    static var url: URL {
        let fm = FileManager.default
        // Without the App Group entitlement (unsigned builds), the app keeps its own copy.
        let dir = fm.containerURL(forSecurityApplicationGroupIdentifier: appGroup)
            ?? fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        try? fm.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir.appendingPathComponent(fileName)
    }

    static func loadData() -> Data? {
        try? Data(contentsOf: url)
    }

    static func load() -> WatchData? {
        loadData().flatMap(WatchData.decode)
    }

    /// Saves the snapshot; returns false if it was unchanged or could not be written.
    @discardableResult
    static func save(_ data: Data) -> Bool {
        guard WatchData.decode(data) != nil, data != loadData() else { return false }
        do {
            try data.write(to: url, options: .atomic)
            return true
        } catch {
            NSLog("Stundo: could not save watch.json: \(error)")
            return false
        }
    }
}

/// The watch's clock. Debug builds of the app can move it (`STUNDO_WATCH_NOW=HH:MM`,
/// today at that time, then ticking on) to show a running lesson in screenshots.
enum Clock {
    #if DEBUG
    static let offset: TimeInterval = {
        guard let hhmm = ProcessInfo.processInfo.environment["STUNDO_WATCH_NOW"],
              let fake = Schedule.time(hhmm, on: Calendar.current.startOfDay(for: Date()))
        else { return 0 }
        return fake.timeIntervalSinceNow
    }()
    #else
    static let offset: TimeInterval = 0
    #endif

    static func now() -> Date { Date().addingTimeInterval(offset) }

    /// `start...end` on the system clock, for views that animate by themselves
    /// (`ProgressView(timerInterval:)`).
    static func systemInterval(_ start: Date, _ end: Date) -> ClosedRange<Date> {
        start.addingTimeInterval(-offset)...end.addingTimeInterval(-offset)
    }
}
