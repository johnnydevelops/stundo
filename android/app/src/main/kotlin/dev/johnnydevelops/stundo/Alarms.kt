package dev.johnnydevelops.stundo

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationManagerCompat
import org.json.JSONObject

/**
 * Scheduled local notifications. AlarmManager forgets alarms on reboot, so each one is
 * also kept in SharedPreferences until it fires and re-armed by [BootReceiver].
 */
object Alarms {
    private const val PREFS = "scheduled_notifications"
    private const val ACTION = "dev.johnnydevelops.stundo.NOTIFY"
    /** Reminders missed while the device was off are still shown within this window. */
    private const val LATE_MS = 6 * 60 * 60 * 1000L

    private fun prefs(ctx: Context) = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun schedule(ctx: Context, id: Long, atMillis: Long, title: String, body: String) {
        val json = JSONObject().put("at", atMillis).put("title", title).put("body", body)
        prefs(ctx).edit().putString(id.toString(), json.toString()).apply()
        arm(ctx, id, atMillis, title, body)
    }

    fun cancel(ctx: Context, id: Long) {
        prefs(ctx).edit().remove(id.toString()).apply()
        ctx.getSystemService(AlarmManager::class.java).cancel(pending(ctx, id, null, null))
        NotificationManagerCompat.from(ctx).cancel(Notifications.TAG_REMINDER, Notifications.intId(id))
    }

    fun rearmAll(ctx: Context) {
        val now = System.currentTimeMillis()
        for ((key, value) in prefs(ctx).all) {
            val id = key.toLongOrNull() ?: continue
            val o = runCatching { JSONObject(value as String) }.getOrNull() ?: continue
            val at = o.getLong("at")
            if (at < now - LATE_MS) {
                prefs(ctx).edit().remove(key).apply()
                continue
            }
            arm(ctx, id, at, o.getString("title"), o.getString("body"))
        }
    }

    private fun pending(ctx: Context, id: Long, title: String?, body: String?): PendingIntent {
        // The data URI makes each id a distinct PendingIntent (extras don't count).
        val intent = Intent(ctx, AlarmReceiver::class.java)
            .setAction(ACTION)
            .setData(Uri.parse("stundo://notification/$id"))
            .putExtra("id", id)
            .putExtra("title", title)
            .putExtra("body", body)
        return PendingIntent.getBroadcast(
            ctx, Notifications.intId(id), intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    private fun arm(ctx: Context, id: Long, atMillis: Long, title: String, body: String) {
        val am = ctx.getSystemService(AlarmManager::class.java)
        val pi = pending(ctx, id, title, body)
        // Exact if allowed (always below Android 12), else inexact (may be minutes late).
        val exact = Build.VERSION.SDK_INT < 31 || am.canScheduleExactAlarms()
        if (exact) am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, atMillis, pi)
        else am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, atMillis, pi)
        val inSec = (atMillis - System.currentTimeMillis()) / 1000
        Log.i(Bridge.TAG, "notification $id scheduled in ${inSec}s (exact=$exact)")
    }

    fun fired(ctx: Context, intent: Intent) {
        val id = intent.getLongExtra("id", 0)
        prefs(ctx).edit().remove(id.toString()).apply()
        Notifications.post(
            ctx,
            Notifications.TAG_REMINDER,
            Notifications.intId(id),
            Notifications.CHANNEL_REMINDERS,
            intent.getStringExtra("title") ?: return,
            intent.getStringExtra("body") ?: "",
        )
    }
}

class AlarmReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) = Alarms.fired(ctx, intent)
}

class BootReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) {
        when (intent.action) {
            Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED -> {
                Alarms.rearmAll(ctx)
                StundoWidget.requestUpdate(ctx)
            }
        }
    }
}
