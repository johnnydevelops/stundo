// Complications: the current or next lesson from the snapshot the watch app saved in
// the App Group. The timeline has an entry at every lesson boundary (and every
// midnight) of the snapshot, so the complications move on without the phone.

import SwiftUI
import WidgetKit

struct LessonEntry: TimelineEntry {
    let date: Date
    let data: WatchData?
}

struct LessonProvider: TimelineProvider {
    func placeholder(in context: Context) -> LessonEntry {
        LessonEntry(date: Date(), data: SampleData.preview(now: Date()))
    }

    func getSnapshot(in context: Context, completion: @escaping (LessonEntry) -> Void) {
        let data = SnapshotStore.load()
        completion(LessonEntry(date: Date(), data: context.isPreview && data == nil ? SampleData.preview(now: Date()) : data))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<LessonEntry>) -> Void) {
        let now = Date()
        let data = SnapshotStore.load()
        let dates = [now] + Schedule.boundaries(data, after: now)
        let entries = dates.map { LessonEntry(date: $0, data: data) }
        // Past the last boundary nothing changes until the phone sends new data (which
        // reloads the timelines), but check again in a few hours anyway.
        let refresh = max(dates.last ?? now, now).addingTimeInterval(6 * 3600)
        completion(Timeline(entries: entries, policy: .after(refresh)))
    }
}

struct LessonWidgetView: View {
    @Environment(\.widgetFamily) private var widgetFamily
    let entry: LessonEntry

    var body: some View {
        ComplicationView(family: family, data: entry.data, date: entry.date)
            .containerBackground(for: .widget) { Color.clear }
    }

    private var family: ComplicationFamily {
        switch widgetFamily {
        case .accessoryCircular: return .circular
        case .accessoryInline: return .inline
        case .accessoryCorner: return .corner
        default: return .rectangular
        }
    }
}

struct LessonWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "dev.johnnydevelops.stundo.lesson", provider: LessonProvider()) { entry in
            LessonWidgetView(entry: entry)
        }
        .configurationDisplayName("Timetable")
        .description("Your current and next lesson.")
        .supportedFamilies([.accessoryRectangular, .accessoryCircular, .accessoryInline, .accessoryCorner])
    }
}

@main
struct StundoWatchWidgets: WidgetBundle {
    var body: some Widget {
        LessonWidget()
    }
}

#Preview(as: .accessoryRectangular) {
    LessonWidget()
} timeline: {
    let now = Date()
    LessonEntry(date: now, data: SampleData.preview(now: now))
}
