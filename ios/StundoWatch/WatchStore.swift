// Receives the snapshot from the iPhone (WatchConnectivity application context, key
// "watch": the bytes of watch.json), saves it to the App Group for the complications and
// publishes it to the UI.

import Foundation
import WatchConnectivity
import WidgetKit

final class WatchStore: NSObject, ObservableObject, WCSessionDelegate {
    static let shared = WatchStore()

    @Published private(set) var data: WatchData?
    #if DEBUG
    /// STUNDO_WATCH_SAMPLE: ignore the phone and show the bundled sample.
    private var sampleMode = false
    #endif

    private override init() {
        super.init()
        data = SnapshotStore.load()
        #if DEBUG
        loadSampleIfRequested()
        #endif
        if WCSession.isSupported() {
            let session = WCSession.default
            session.delegate = self
            session.activate()
        }
    }

    private func receive(_ context: [String: Any]) {
        #if DEBUG
        if sampleMode { return }
        #endif
        guard let bytes = context["watch"] as? Data, let parsed = WatchData.decode(bytes) else { return }
        if SnapshotStore.save(bytes) {
            WidgetCenter.shared.reloadAllTimelines()
        }
        DispatchQueue.main.async {
            if self.data != parsed { self.data = parsed }
        }
    }

    // MARK: WCSessionDelegate

    func session(_ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?) {
        if let error { NSLog("Stundo: WatchConnectivity activation failed: \(error)") }
        // The latest context the phone sent while the app was not running.
        receive(session.receivedApplicationContext)
    }

    func session(_ session: WCSession, didReceiveApplicationContext context: [String: Any]) {
        receive(context)
    }

    // MARK: Debug sample

    #if DEBUG
    /// `STUNDO_WATCH_SAMPLE=1` loads the bundled sample with its dates moved to today
    /// (`=stale`: as if the phone sent it three days ago) and saves it for the complications.
    private func loadSampleIfRequested() {
        guard let mode = ProcessInfo.processInfo.environment["STUNDO_WATCH_SAMPLE"], !mode.isEmpty, mode != "0",
              let url = Bundle.main.url(forResource: "sample-watch", withExtension: "json"),
              let bytes = try? Data(contentsOf: url),
              let sample = WatchData.decode(bytes)
        else { return }
        sampleMode = true
        let now = Clock.now()
        var shifted = SampleData.shiftedToToday(sample, now: now)
        if mode == "stale" {
            shifted.updated = ISO8601DateFormatter().string(from: now.addingTimeInterval(-3 * 24 * 3600))
        }
        if let json = try? JSONEncoder().encode(shifted), SnapshotStore.save(json) {
            WidgetCenter.shared.reloadAllTimelines()
        }
        data = shifted
    }
    #endif
}
