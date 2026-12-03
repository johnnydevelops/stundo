// Stundo for Apple Watch: today's lessons, homework and exams from the snapshot the
// iPhone app sends. The watch never logs in itself.

import SwiftUI

@main
struct StundoWatchApp: App {
    @StateObject private var store = WatchStore.shared

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(store)
        }
    }
}

enum Page: String, Hashable {
    case today, homework, exams, complications
}

struct RootView: View {
    @EnvironmentObject private var store: WatchStore
    @State private var page: Page = RootView.initialPage

    /// Debug builds: STUNDO_WATCH_SCREEN=today|homework|exams|complications.
    private static var initialPage: Page {
        #if DEBUG
        if let s = ProcessInfo.processInfo.environment["STUNDO_WATCH_SCREEN"], let p = Page(rawValue: s) { return p }
        #endif
        return .today
    }

    var body: some View {
        if store.data == nil {
            NavigationStack { EmptyStateView().navigationTitle("Stundo") }
        } else {
            TabView(selection: $page) {
                NavigationStack { TodayView() }.tag(Page.today)
                NavigationStack { HomeworkView() }.tag(Page.homework)
                NavigationStack { ExamsView() }.tag(Page.exams)
                #if DEBUG
                NavigationStack { ComplicationGallery() }.tag(Page.complications)
                #endif
            }
            .tabViewStyle(.verticalPage)
        }
    }
}

struct EmptyStateView: View {
    var body: some View {
        ScrollView {
            VStack(spacing: 8) {
                Image(systemName: "iphone")
                    .font(.largeTitle)
                    .foregroundStyle(.tint)
                Text("Open Stundo on your iPhone")
                    .font(.headline)
                    .multilineTextAlignment(.center)
                Text("Your timetable shows up here once it has loaded on your iPhone.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                Text("Beta version")
                    .font(.footnote)
                    .foregroundStyle(.tertiary)
            }
            .padding(.top, 4)
        }
    }
}

/// A gray footnote when the snapshot is older than a day.
struct StaleNote: View {
    let data: WatchData
    let now: Date

    var body: some View {
        if let note = Format.staleNote(data, now: now) {
            Label(note, systemImage: "clock.arrow.circlepath")
                .font(.footnote)
                .foregroundStyle(.secondary)
        }
    }
}
