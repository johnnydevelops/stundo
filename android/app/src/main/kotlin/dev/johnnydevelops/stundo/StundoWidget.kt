package dev.johnnydevelops.stundo

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.text.SpannableString
import android.text.Spanned
import android.text.style.StrikethroughSpan
import android.util.Log
import android.view.View
import android.widget.RemoteViews
import org.json.JSONObject
import java.io.File
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/**
 * Home-screen widget rendered from `<filesDir>/widget.json` (Rust `background::WidgetData`,
 * written by the app and by the background check).
 *
 * The "now/next" lesson is recomputed from the clock on every update, and an alarm
 * re-renders the widget at the next lesson boundary, so it stays right between syncs.
 */
class StundoWidget : AppWidgetProvider() {

    override fun onUpdate(ctx: Context, mgr: AppWidgetManager, ids: IntArray) {
        updateAll(ctx, mgr, ids)
    }

    override fun onDisabled(ctx: Context) {
        ctx.getSystemService(AlarmManager::class.java).cancel(refreshIntent(ctx))
    }

    private class Lesson(
        val start: String,
        val end: String,
        val subject: String,
        val teacher: String,
        val room: String,
        val state: String,
        val color: Int,
    )

    companion object {
        private const val FILE = "widget.json"
        private const val MAX_ROWS = 8

        /** Re-renders all widget instances (explicit broadcast to this provider). */
        fun requestUpdate(ctx: Context) {
            val mgr = AppWidgetManager.getInstance(ctx)
            val ids = mgr.getAppWidgetIds(ComponentName(ctx, StundoWidget::class.java))
            if (ids.isEmpty()) return
            ctx.sendBroadcast(updateIntent(ctx, ids))
        }

        private fun updateIntent(ctx: Context, ids: IntArray? = null) =
            Intent(ctx, StundoWidget::class.java)
                .setAction(AppWidgetManager.ACTION_APPWIDGET_UPDATE)
                .putExtra(
                    AppWidgetManager.EXTRA_APPWIDGET_IDS,
                    ids ?: AppWidgetManager.getInstance(ctx)
                        .getAppWidgetIds(ComponentName(ctx, StundoWidget::class.java)),
                )

        private fun refreshIntent(ctx: Context): PendingIntent = PendingIntent.getBroadcast(
            ctx, 1, Intent(ctx, StundoWidget::class.java).setAction(AppWidgetManager.ACTION_APPWIDGET_UPDATE),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        fun updateAll(ctx: Context, mgr: AppWidgetManager, ids: IntArray) {
            if (ids.isEmpty()) return
            val (views, nextChange) = render(ctx)
            mgr.updateAppWidget(ids, views)
            scheduleRefresh(ctx, nextChange, ids)
            Log.i(Bridge.TAG, "widget updated (${ids.size} instance(s)), next refresh $nextChange")
        }

        private fun scheduleRefresh(ctx: Context, at: LocalDateTime, ids: IntArray) {
            val millis = at.atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
            val pi = PendingIntent.getBroadcast(
                ctx, 1, updateIntent(ctx, ids),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            // Inexact is fine: a widget a minute late is not worth an exact alarm.
            ctx.getSystemService(AlarmManager::class.java).set(AlarmManager.RTC, millis, pi)
        }

        private fun parseColor(s: String, fallback: Int) =
            runCatching { Color.parseColor(s) }.getOrDefault(fallback)

        private fun load(ctx: Context): JSONObject? = runCatching {
            JSONObject(File(ctx.filesDir, FILE).readText())
        }.getOrNull()

        /** The widget views, and when they next need to change. */
        private fun render(ctx: Context): Pair<RemoteViews, LocalDateTime> {
            val views = RemoteViews(ctx.packageName, R.layout.widget)
            views.setOnClickPendingIntent(android.R.id.background, Notifications.openApp(ctx, 1))
            views.removeAllViews(R.id.list)

            val now = LocalDateTime.now()
            val today = now.toLocalDate()
            val midnight = today.plusDays(1).atStartOfDay().plusMinutes(1)
            val dim = ctx.getColor(R.color.widget_text_dim)

            val data = load(ctx)
            val date = data?.optString("date")?.let { runCatching { LocalDate.parse(it) }.getOrNull() }
            if (data == null || date == null || date < today) {
                return empty(ctx, views, ctx.getString(R.string.today), ctx.getString(R.string.no_data)) to midnight
            }
            val arr = data.optJSONArray("lessons")
            val lessons = (0 until (arr?.length() ?: 0)).map { i ->
                val o = arr!!.getJSONObject(i)
                Lesson(
                    o.optString("start"), o.optString("end"), o.optString("subject"),
                    o.optString("teacher"), o.optString("room"), o.optString("state"),
                    parseColor(o.optString("color"), dim),
                )
            }
            val label = when (date) {
                today -> ctx.getString(R.string.today)
                today.plusDays(1) -> ctx.getString(R.string.tomorrow)
                else -> date.format(DateTimeFormatter.ofPattern("EEE, ").withLocale(locale(ctx))) +
                    date.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale(ctx)))
            }

            // Current or next lesson: recomputed for today, from the file for later days.
            val hm = now.toLocalTime().format(DateTimeFormatter.ofPattern("HH:mm"))
            val next = if (date == today) {
                lessons.indexOfFirst { it.state != "cancelled" && it.end > hm }.takeIf { it >= 0 }
            } else {
                if (data.isNull("next")) null else data.optInt("next").takeIf { it in lessons.indices }
            }
            if (next == null) {
                return empty(ctx, views, label, ctx.getString(
                    if (lessons.isEmpty()) R.string.no_data else R.string.no_more_lessons
                )) to midnight
            }

            val n = lessons[next]
            val running = date == today && n.start <= hm
            views.setTextViewText(R.id.date_label, label)
            views.setViewVisibility(R.id.next_card, View.VISIBLE)
            views.setViewVisibility(R.id.empty_text, View.GONE)
            views.setTextViewText(R.id.next_tag, ctx.getString(if (running) R.string.now else R.string.next))
            views.setTextViewText(R.id.next_time, "${n.start}–${n.end}")
            views.setTextViewText(R.id.next_subject, n.subject)
            views.setTextViewText(R.id.next_detail, listOf(n.room, n.teacher).filter { it.isNotEmpty() }.joinToString(" · "))
            val accent = when (n.state) {
                "changed" -> R.color.state_changed
                "exam" -> R.color.state_exam
                else -> R.color.accent_now
            }
            views.setInt(R.id.next_accent, "setBackgroundColor", ctx.getColor(accent))
            views.setTextColor(R.id.next_subject, ctx.getColor(
                if (n.state == "changed") R.color.state_changed else R.color.widget_text
            ))

            val rest = lessons.drop(next + 1)
            for ((i, l) in rest.withIndex()) {
                if (i == MAX_ROWS - 1 && rest.size > MAX_ROWS) {
                    views.addView(R.id.list, row(ctx, "", ctx.getString(R.string.more_lessons, rest.size - i), "", "", dim))
                    break
                }
                views.addView(R.id.list, row(ctx, l.start, l.subject, l.room, l.state, l.color))
            }

            // Re-render when the current lesson starts or ends.
            val boundary = LocalTime.parse(if (running) n.end else n.start)
            val change = if (date == today) today.atTime(boundary).plusSeconds(5) else midnight
            return views to change
        }

        private fun locale(ctx: Context) = ctx.resources.configuration.locales[0]

        private fun empty(ctx: Context, views: RemoteViews, label: String, text: String): RemoteViews {
            views.setTextViewText(R.id.date_label, label)
            views.setViewVisibility(R.id.next_card, View.GONE)
            views.setViewVisibility(R.id.empty_text, View.VISIBLE)
            views.setTextViewText(R.id.empty_text, text)
            return views
        }

        private fun row(ctx: Context, time: String, subject: String, room: String, state: String, color: Int): RemoteViews {
            val r = RemoteViews(ctx.packageName, R.layout.widget_row)
            r.setTextViewText(R.id.row_time, time)
            r.setTextViewText(R.id.row_room, room)
            r.setInt(R.id.row_bar, "setBackgroundColor", color)
            if (time.isEmpty()) r.setViewVisibility(R.id.row_bar, View.INVISIBLE)
            val textColor = when (state) {
                "cancelled" -> R.color.state_cancelled
                "changed" -> R.color.state_changed
                "exam" -> R.color.state_exam
                "" -> R.color.widget_text_dim
                else -> R.color.widget_text
            }
            r.setTextColor(R.id.row_subject, ctx.getColor(textColor))
            if (state == "cancelled") {
                val s = SpannableString(subject)
                s.setSpan(StrikethroughSpan(), 0, s.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                r.setTextViewText(R.id.row_subject, s)
                r.setTextColor(R.id.row_room, ctx.getColor(R.color.state_cancelled))
            } else {
                r.setTextViewText(R.id.row_subject, subject)
            }
            return r
        }
    }
}
