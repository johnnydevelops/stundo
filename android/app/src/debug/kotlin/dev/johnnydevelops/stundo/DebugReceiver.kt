package dev.johnnydevelops.stundo

import android.appwidget.AppWidgetManager
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager

/**
 * Debug-only test hooks (not in release builds):
 *
 *   adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action <action>
 *
 * Actions: `check` runs [SyncWorker] once now through WorkManager; `pin-widget` asks the
 * launcher to add the widget; `seal`, `seal-thread`, `permission`, `notify`, `info`,
 * `scan`, `share`, `open`, `url`, `sync`, `widget` go through Rust (`Bridge.nativeSelfTest`), so they exercise
 * the Rust -> JNI -> Kotlin path the app uses. Results are logged with tag
 * "stundo".
 */
class DebugReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) {
        Bridge.init(ctx)
        val action = intent.getStringExtra("action") ?: "info"
        if (action == "pin-widget") {
            val mgr = AppWidgetManager.getInstance(ctx)
            // Needs the app in the foreground (start it first).
            val ok = runCatching {
                mgr.requestPinAppWidget(ComponentName(ctx, StundoWidget::class.java), null, null)
            }.onFailure { Log.w(Bridge.TAG, "debug: pin failed", it) }.getOrDefault(false)
            Log.i(Bridge.TAG, "debug: requestPinAppWidget -> $ok")
            return
        }
        if (action == "check") {
            WorkManager.getInstance(ctx).enqueue(OneTimeWorkRequestBuilder<SyncWorker>().build())
            Log.i(Bridge.TAG, "debug: enqueued one-time SyncWorker")
            return
        }
        val result = Bridge.nativeSelfTest(action)
        Log.i(Bridge.TAG, "debug: $result")
        resultData = result
    }
}
