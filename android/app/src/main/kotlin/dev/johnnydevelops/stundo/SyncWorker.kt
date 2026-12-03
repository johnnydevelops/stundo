package dev.johnnydevelops.stundo

import android.content.Context
import android.util.Log
import androidx.work.Worker
import androidx.work.WorkerParameters
import com.google.android.gms.tasks.Tasks
import org.json.JSONArray
import java.util.concurrent.TimeUnit

/**
 * Periodic background check: Rust logs in with the saved account, refreshes widget.json and
 * watch.json (passed on to the watch by [WatchSync]) and returns the new changes, which are
 * posted as one notification each.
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
        // Wait for the put, so the process isn't stopped before the watch snapshot is out.
        WatchSync.push(ctx)?.let { task ->
            runCatching { Tasks.await(task, 20, TimeUnit.SECONDS) }
                .onFailure { Log.i(Bridge.TAG, "SyncWorker: watch sync did not finish: ${it.message}") }
        }
        Log.i(Bridge.TAG, "SyncWorker: done, ${notices.length()} notice(s)")
        return Result.success()
    }
}
