package dev.johnnydevelops.stundo

import android.content.Context
import android.util.Log
import com.google.android.gms.tasks.Task
import com.google.android.gms.wearable.DataItem
import com.google.android.gms.wearable.PutDataRequest
import com.google.android.gms.wearable.Wearable
import java.io.File
import java.security.MessageDigest

/**
 * Hands `<filesDir>/watch.json` (Rust `watch::WatchData`) to the Wear OS app as the Data
 * Layer item [PATH], raw JSON bytes.
 *
 * The Data Layer keeps the item and delivers it whenever a watch connects, so this works
 * the same with no watch paired at the moment. Without Play Services or the Wear OS app
 * the put fails, which is only logged.
 */
object WatchSync {
    /** Must match the watch's `DataLayerService.PATH`. */
    const val PATH = "/stundo/watch"
    private const val FILE = "watch.json"
    private const val PREFS = "watch-sync"
    private const val KEY_HASH = "sent-sha256"

    /**
     * Puts the current snapshot, unless it is byte for byte the one last put successfully
     * (Rust also rewrites the file when only the widget data changed). Returns the pending
     * put, or null when there was nothing to send. Callable from any thread.
     */
    fun push(ctx: Context): Task<DataItem>? {
        val app = ctx.applicationContext
        val bytes = runCatching { File(app.filesDir, FILE).readBytes() }.getOrNull() ?: return null
        val hash = MessageDigest.getInstance("SHA-256").digest(bytes)
            .joinToString("") { "%02x".format(it) }
        val prefs = app.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        if (prefs.getString(KEY_HASH, null) == hash) return null
        return try {
            // Urgent: the watch should see a cancellation now, not at the next batch.
            val request = PutDataRequest.create(PATH).setData(bytes).setUrgent()
            Wearable.getDataClient(app).putDataItem(request)
                .addOnSuccessListener {
                    prefs.edit().putString(KEY_HASH, hash).apply()
                    Log.i(Bridge.TAG, "watch: snapshot put (${bytes.size} bytes)")
                }
                .addOnFailureListener { Log.i(Bridge.TAG, "watch: not sent (${it.message})") }
        } catch (e: Exception) {
            // Defensive: the client itself can throw on devices without Play Services.
            Log.i(Bridge.TAG, "watch: Data Layer unavailable", e)
            null
        }
    }
}
