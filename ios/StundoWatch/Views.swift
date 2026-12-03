// The three pages: today's (or the next school day's) lessons, homework, exams.

import SwiftUI

// MARK: - Today

struct TodayView: View {
    @EnvironmentObject private var store: WatchStore

    var body: some View {
        TimelineView(.periodic(from: .now, by: 15)) { _ in
            let now = Clock.now()
            let day = Schedule.schedule(store.data, at: now)
            ScrollViewReader { proxy in
                List {
                    if let day {
                        ForEach(day.lessons, id: \.self) { l in
                            LessonRow(lesson: l, isCurrent: day.current == l, isNext: day.current == nil && day.next == l)
                                .id(l)
                        }
                    } else {
                        Text("No lessons")
                            .foregroundStyle(.secondary)
                    }
                    if let data = store.data {
                        StaleNote(data: data, now: now)
                            .listRowBackground(Color.clear)
                    }
                    BetaNote()
                }
                .navigationTitle(day.map { Format.dayName($0.date, now: now) } ?? String(localized: "Today"))
                .onAppear {
                    if let target = day?.current ?? day?.next { proxy.scrollTo(target, anchor: .center) }
                }
            }
        }
    }
}

/// The watch app is new and not yet tried on every watch: said below the lessons.
struct BetaNote: View {
    var body: some View {
        Text("Beta version")
            .font(.footnote)
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity)
            .listRowBackground(Color.clear)
    }
}

struct LessonRow: View {
    let lesson: TimedLesson
    let isCurrent: Bool
    let isNext: Bool

    private var l: WatchLesson { lesson.lesson }

    var body: some View {
        HStack(spacing: 8) {
            Capsule()
                .fill(l.tint.opacity(l.isCancelled ? 0.4 : 1))
                .frame(width: 4)
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline) {
                    Text(Format.range(lesson))
                        .font(.caption2.monospacedDigit())
                        .foregroundStyle(.secondary)
                    Spacer(minLength: 2)
                    if isCurrent {
                        Text("Now").font(.caption2.bold()).foregroundStyle(l.tint)
                    } else if isNext {
                        Text("Next").font(.caption2).foregroundStyle(.secondary)
                    }
                }
                Text(l.subject)
                    .font(.headline)
                    .strikethrough(l.isCancelled)
                    .foregroundStyle(l.isCancelled ? .secondary : .primary)
                    .lineLimit(1)
                HStack(spacing: 4) {
                    if !l.place.isEmpty {
                        Text(l.place)
                    }
                    if !l.teacher.isEmpty {
                        Text(l.teacher).foregroundStyle(.secondary)
                    }
                    if let state = l.stateLabel {
                        Text(state)
                            .foregroundStyle(stateColor)
                    }
                }
                .font(.caption2)
                .lineLimit(1)
                if isCurrent {
                    ProgressView(timerInterval: Clock.systemInterval(lesson.start, lesson.end), countsDown: false) {
                        EmptyView()
                    } currentValueLabel: {
                        EmptyView()
                    }
                    .tint(l.tint)
                }
            }
        }
        .padding(.vertical, 2)
        .listRowBackground(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(isCurrent ? l.tint.opacity(0.28) : Color.gray.opacity(0.18))
        )
        .accessibilityElement(children: .combine)
    }

    private var stateColor: Color {
        switch l.kind {
        case .cancelled: return .red
        case .changed: return .orange
        case .exam: return .purple
        case .event: return .teal
        case .regular: return .secondary
        }
    }
}

// MARK: - Homework

struct HomeworkView: View {
    @EnvironmentObject private var store: WatchStore

    var body: some View {
        let now = Clock.now()
        let open = (store.data?.homework ?? []).filter { (Schedule.daysUntil($0.due, from: now) ?? 0) >= 0 }
        let groups = Dictionary(grouping: open, by: \.due).sorted { $0.key < $1.key }
        List {
            if groups.isEmpty {
                Text("No homework").foregroundStyle(.secondary)
            }
            ForEach(groups, id: \.key) { due, items in
                Section {
                    ForEach(items) { hw in
                        NavigationLink {
                            HomeworkDetail(homework: hw)
                        } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(hw.subject).font(.headline)
                                Text(hw.text).font(.footnote).foregroundStyle(.secondary).lineLimit(3)
                            }
                        }
                    }
                } header: {
                    Text(Schedule.day(due).map { Format.dayName($0, now: now) } ?? due)
                }
            }
        }
        .navigationTitle("Homework")
    }
}

struct HomeworkDetail: View {
    let homework: WatchHomework

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 6) {
                if let d = Schedule.day(homework.due) {
                    Text("Due: \(Format.dayName(d, now: Clock.now()))")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
                Text(homework.text)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .navigationTitle(homework.subject)
    }
}

// MARK: - Exams

struct ExamsView: View {
    @EnvironmentObject private var store: WatchStore

    var body: some View {
        let now = Clock.now()
        let exams = (store.data?.exams ?? []).filter { (Schedule.daysUntil($0.date, from: now) ?? 0) >= 0 }
        List {
            if exams.isEmpty {
                Text("No upcoming exams").foregroundStyle(.secondary)
            }
            ForEach(Array(exams.enumerated()), id: \.offset) { _, exam in
                ExamRow(exam: exam, now: now)
            }
        }
        .navigationTitle("Exams")
    }
}

struct ExamRow: View {
    let exam: WatchExam
    let now: Date

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .firstTextBaseline) {
                Text(exam.title.isEmpty ? exam.subject : exam.title)
                    .font(.headline)
                    .lineLimit(2)
                Spacer(minLength: 2)
            }
            if let days = Schedule.daysUntil(exam.date, from: now) {
                Text(Format.countdown(days: days))
                    .font(.caption2.bold())
                    .foregroundStyle(days <= 1 ? Color.orange : Color.accentColor)
            }
            Text(when)
                .font(.caption2)
                .foregroundStyle(.secondary)
            if !exam.room.isEmpty {
                Text(exam.room).font(.caption2)
            }
        }
        .accessibilityElement(children: .combine)
    }

    private var when: String {
        guard let d = Schedule.day(exam.date) else { return exam.date }
        let day = d.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated))
        guard let s = Schedule.time(exam.start, on: d) else { return day }
        var t = Format.time(s)
        if let e = Schedule.time(exam.end, on: d), e > s { t += "–" + Format.time(e) }
        return "\(day) · \(t)"
    }
}
