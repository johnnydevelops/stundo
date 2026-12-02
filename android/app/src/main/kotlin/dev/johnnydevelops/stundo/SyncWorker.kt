package dev.johnnydevelops.stundo

import android.content.Context
import android.util.Log
import androidx.work.Worker
import androidx.work.WorkerParameters
import org.json.JSONArray

/**
 * Periodic background check: Rust logs in with the saved account, refreshes widget.json
 * and returns the new changes, which are posted as one notification each.
 */
class SyncWorker(ctx: Context, params: WorkerParameters) : Worker(ctx, params) {
    override fun doWork(): Result {
        val ctx = applicationContext
        Bridge.init(ctx)
        Log.i(Bridge.TAG, "SyncWorker: checking for changes")
        val json = Bridge.nativeCheckChanges(ctx.filesDir.absolutePath)
        val notices = runCatching { JSONArray(json) }.getOrElse { JSONArray() }
        for (i in 0 until notices.length()) {
            val n = notices.getJSONObject(i)
            Notifications.post(
                ctx,
                Notifications.TAG_CHANGE,
                Notifications.intId(n.getLong("id")),
                Notifications.CHANNEL_CHANGES,
                n.getString("title"),
                n.getString("body"),
            )
        }
        StundoWidget.requestUpdate(ctx)
        Log.i(Bridge.TAG, "SyncWorker: done, ${notices.length()} notice(s)")
        return Result.success()
    }
}
