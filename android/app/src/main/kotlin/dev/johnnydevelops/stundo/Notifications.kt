package dev.johnnydevelops.stundo

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat

object Notifications {
    const val CHANNEL_CHANGES = "changes"
    const val CHANNEL_REMINDERS = "reminders"
    const val TAG_CHANGE = "change"
    const val TAG_REMINDER = "reminder"

    fun createChannels(ctx: Context) {
        val nm = ctx.getSystemService(NotificationManager::class.java)
        nm.createNotificationChannels(
            listOf(
                NotificationChannel(
                    CHANNEL_CHANGES,
                    ctx.getString(R.string.channel_changes),
                    NotificationManager.IMPORTANCE_DEFAULT,
                ).apply { description = ctx.getString(R.string.channel_changes_desc) },
                NotificationChannel(
                    CHANNEL_REMINDERS,
                    ctx.getString(R.string.channel_reminders),
                    NotificationManager.IMPORTANCE_HIGH,
                ).apply { description = ctx.getString(R.string.channel_reminders_desc) },
            )
        )
    }

    /** Opens (or brings back) the app. */
    fun openApp(ctx: Context, requestCode: Int = 0): PendingIntent {
        val launch = ctx.packageManager.getLaunchIntentForPackage(ctx.packageName)!!
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED)
        return PendingIntent.getActivity(
            ctx, requestCode, launch,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    /** Android notification ids are ints. */
    fun intId(id: Long): Int = (id xor (id ushr 32)).toInt()

    fun post(ctx: Context, tag: String, id: Int, channel: String, title: String, body: String) {
        if (Build.VERSION.SDK_INT >= 33 &&
            ctx.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            Log.w(Bridge.TAG, "notification '$title' dropped: no POST_NOTIFICATIONS permission")
            return
        }
        val n = NotificationCompat.Builder(ctx, channel)
            .setSmallIcon(R.drawable.ic_stat_stundo)
            .setColor(ctx.getColor(R.color.accent_now))
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setContentIntent(openApp(ctx))
            .setAutoCancel(true)
            .setCategory(
                if (channel == CHANNEL_REMINDERS) NotificationCompat.CATEGORY_REMINDER
                else NotificationCompat.CATEGORY_EVENT
            )
            .build()
        NotificationManagerCompat.from(ctx).notify(tag, id, n)
        Log.i(Bridge.TAG, "posted notification $tag/$id: $title — $body")
    }
}
