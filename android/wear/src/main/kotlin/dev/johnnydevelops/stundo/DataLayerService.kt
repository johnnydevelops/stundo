package dev.johnnydevelops.stundo

import android.content.Context
import android.net.Uri
import android.util.Log
import com.google.android.gms.wearable.DataClient
import com.google.android.gms.wearable.DataEvent
import com.google.android.gms.wearable.DataEventBuffer
import com.google.android.gms.wearable.Wearable
import com.google.android.gms.wearable.WearableListenerService
import java.util.concurrent.Executors

/**
 * Receives the phone's snapshot: the Data Layer item [PATH] holds the raw bytes of the
 * phone's `watch.json` (put by the phone's `WatchSync`). Started by Play Services for
 * matching changes only (see the intent filter), also while the app isn't running.
 */
class DataLayerService : WearableListenerService() {

    override fun onDataChanged(events: DataEventBuffer) {
        // The buffer is released after this returns: copy the bytes now (we are on a
        // background thread already).
        for (event in events) {
            if (event.type != DataEvent.TYPE_CHANGED || event.dataItem.uri.path != PATH) continue
            event.dataItem.data?.let { Store.save(this, it) }
        }
    }

    companion object {
        /** Must match the phone's `WatchSync.PATH`. */
        const val PATH = "/stundo/watch"

        private val io = Executors.newSingleThreadExecutor()

        /**
         * Reads the current item from the Data Layer. The listener only hears about changes,
         * so this catches one it missed (e.g. while the app was being updated).
         */
        fun fetch(ctx: Context) {
            val app = ctx.applicationContext
            // No host: items from any node (normally the one phone).
            val uri = Uri.Builder().scheme("wear").path(PATH).build()
            try {
                Wearable.getDataClient(app).getDataItems(uri, DataClient.FILTER_LITERAL)
                    .addOnSuccessListener(io) { items ->
                        try {
                            items.lastOrNull()?.data?.let { Store.save(app, it) }
                        } finally {
                            items.release()
                        }
                    }
                    .addOnFailureListener { Log.i(Store.TAG, "Data Layer unavailable: ${it.message}") }
            } catch (e: Exception) {
                Log.i(Store.TAG, "Data Layer unavailable", e)
            }
        }
    }
}
