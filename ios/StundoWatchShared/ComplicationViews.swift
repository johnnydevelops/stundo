// The complication views. They live in the shared code so the Debug app can render them
// in a gallery (the widget extension shows them on watch faces).

import SwiftUI
import WidgetKit

enum ComplicationFamily: CaseIterable {
    case rectangular, circular, inline, corner
}

struct ComplicationView: View {
    let family: ComplicationFamily
    let data: WatchData?
    let date: Date

    private var day: DaySchedule? { Schedule.schedule(data, at: date) }

    var body: some View {
        switch family {
        case .rectangular: rectangular
        case .circular: circular
        case .inline: inline
        case .corner: corner
        }
    }

    // MARK: Rectangular: current/next lesson and the one after it

    @ViewBuilder private var rectangular: some View {
        if let day, let p = day.primary {
            HStack(spacing: 6) {
                RoundedRectangle(cornerRadius: 2)
                    .fill(p.lesson.tint)
                    .frame(width: 4)
                    .widgetAccentable()
                VStack(alignment: .leading, spacing: 0) {
                    HStack(alignment: .firstTextBaseline, spacing: 4) {
                        Text(p.lesson.subject)
                            .font(.headline)
                            .widgetAccentable()
                            .layoutPriority(1)
                        Spacer(minLength: 0)
                        Text(header(day, p))
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                    }
                    Text([p.lesson.place, Format.range(p)].filter { !$0.isEmpty }.joined(separator: " · "))
                        .font(.caption2)
                    if let f = day.following {
                        Text("Then \(f.lesson.subject) \(Format.time(f.start))")
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                    }
                }
                .lineLimit(1)
                Spacer(minLength: 0)
            }
        } else {
            VStack(alignment: .leading) {
                Text("Stundo").font(.headline).widgetAccentable()
                Text(data == nil ? LocalizedStringKey("Open Stundo on your iPhone") : LocalizedStringKey("No lessons"))
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private func header(_ day: DaySchedule, _ p: TimedLesson) -> String {
        if day.current == p { return String(localized: "Now") }
        let cal = Calendar.current
        if cal.isDate(day.date, inSameDayAs: date) { return String(localized: "Next") }
        return Format.shortDayName(day.date, now: date)
    }

    // MARK: Circular: progress ring of the running lesson, else the next start time

    @ViewBuilder private var circular: some View {
        if let day, let c = day.current {
            ProgressView(timerInterval: Clock.systemInterval(c.start, c.end), countsDown: false) {
                Text(short(c.lesson.subject))
            } currentValueLabel: {
                Text(c.lesson.place.isEmpty ? short(c.lesson.subject) : c.lesson.place)
                    .minimumScaleFactor(0.5)
            }
            .progressViewStyle(.circular)
            .tint(c.lesson.tint)
            .widgetAccentable()
        } else if let day, let n = day.next {
            ZStack {
                AccessoryWidgetBackground()
                VStack(spacing: 0) {
                    Text(short(n.lesson.subject))
                        .font(.system(size: 11, weight: .semibold))
                        .widgetAccentable()
                    Text(Format.time(n.start))
                        .font(.system(size: 14, weight: .medium).monospacedDigit())
                        .minimumScaleFactor(0.6)
                }
                .padding(4)
            }
        } else {
            ZStack {
                AccessoryWidgetBackground()
                Image(systemName: "calendar")
                    .font(.title3)
                    .widgetAccentable()
            }
        }
    }

    /// Short subject label for tiny spots: "Physik" -> "PHY", "M" stays "M".
    private func short(_ subject: String) -> String {
        subject.count <= 3 ? subject : String(subject.prefix(3)).uppercased()
    }

    // MARK: Inline: "Physik · PH1 · 10:45"

    @ViewBuilder private var inline: some View {
        if let day, let p = day.primary {
            let time = day.current == p
                ? String(localized: "until \(Format.time(p.end))")
                : (Calendar.current.isDate(day.date, inSameDayAs: date)
                    ? Format.time(p.start)
                    : "\(Format.shortDayName(day.date, now: date)) \(Format.time(p.start))")
            Text([p.lesson.subject, p.lesson.place, time].filter { !$0.isEmpty }.joined(separator: " · "))
        } else {
            Text(data == nil ? LocalizedStringKey("Stundo") : LocalizedStringKey("No lessons"))
        }
    }

    // MARK: Corner: room (or start time) with the subject and time along the edge

    @ViewBuilder private var corner: some View {
        if let day, let p = day.primary {
            Text(p.lesson.place.isEmpty ? short(p.lesson.subject) : p.lesson.place)
                .font(.system(size: 16, weight: .semibold))
                .minimumScaleFactor(0.5)
                .widgetAccentable()
                .widgetLabel {
                    if day.current == p {
                        ProgressView(timerInterval: Clock.systemInterval(p.start, p.end), countsDown: false) {
                            Text(p.lesson.subject)
                        }
                        .tint(p.lesson.tint)
                    } else {
                        Text("\(p.lesson.subject) \(Format.time(p.start))")
                    }
                }
        } else {
            Image(systemName: "calendar")
                .font(.title3)
                .widgetAccentable()
                .widgetLabel { Text("Stundo") }
        }
    }
}
