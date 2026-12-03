// Debug only: the complication views rendered inside the app, for checking them without
// putting them on a watch face (STUNDO_WATCH_SCREEN=complications).

#if DEBUG
import SwiftUI

struct ComplicationGallery: View {
    @EnvironmentObject private var store: WatchStore

    var body: some View {
        TimelineView(.periodic(from: .now, by: 15)) { _ in
            let now = Clock.now()
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    ComplicationView(family: .rectangular, data: store.data, date: now)
                        .frame(width: 170, height: 70)
                        .padding(6)
                        .background(RoundedRectangle(cornerRadius: 10).stroke(.gray.opacity(0.5)))
                    HStack(spacing: 12) {
                        ComplicationView(family: .circular, data: store.data, date: now)
                            .frame(width: 50, height: 50)
                        VStack(alignment: .leading) {
                            ComplicationView(family: .corner, data: store.data, date: now)
                                .frame(width: 40, height: 40)
                            Text(verbatim: "corner").font(.system(size: 9)).foregroundStyle(.secondary)
                        }
                    }
                    ComplicationView(family: .inline, data: store.data, date: now)
                        .font(.footnote)
                        .lineLimit(1)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .navigationTitle(Text(verbatim: "Complications"))
        }
    }
}
#endif
