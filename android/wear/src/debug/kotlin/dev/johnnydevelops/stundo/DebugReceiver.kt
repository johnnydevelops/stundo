package dev.johnnydevelops.stundo

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.LocalTime
import java.time.OffsetDateTime
import java.time.temporal.ChronoUnit

/**
 * Debug-only test hooks (not in release builds), so the watch app can be tried without a
 * phone:
 *
 *   adb shell am broadcast -n dev.johnnydevelops.stundo/.DebugReceiver --es action <action>
 *
 * Actions: `sample` saves the bundled snapshot (assets/sample-watch.json) with its first
 * day moved to today; `live` also moves the times so that today's second lesson started
 * ten minutes ago (`--ei ago <minutes>` for another offset; for screenshots of "now" and to
 * watch the tile flip); `stale` is `sample` taken two days ago ("Updated 2 days ago");
 * `clear` deletes the snapshot (empty state); `fetch` reads the current Data Layer item;
 * `refresh` asks for a tile and complication update. Results are logged with tag "stundo".
 */
class DebugReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) {
        val action = intent.getStringExtra("action") ?: "sample"
        when (action) {
            "sample", "live", "stale" -> {
                val json = JSONObject(ctx.assets.open("sample-watch.json").use { String(it.readBytes()) })
                val ago = intent.getIntExtra("ago", 10).toLong()
                shift(json, live = action == "live", stale = action == "stale", ago = ago)
                val changed = Store.save(ctx, json.toString().toByteArray())
                Log.i(Store.TAG, "debug: $action snapshot saved (changed: $changed)")
            }
            "clear" -> Store.clear(ctx).also { Log.i(Store.TAG, "debug: snapshot cleared") }
            "fetch" -> DataLayerService.fetch(ctx)
            "refresh" -> Store.refreshSurfaces(ctx)
            else -> Log.w(Store.TAG, "debug: unknown action $action")
        }
        resultData = action
    }

    /** Moves every date by the same number of days so that the first day is today. */
    private fun shift(json: JSONObject, live: Boolean, stale: Boolean, ago: Long) {
        val days = json.getJSONArray("days")
        val first = LocalDate.parse(days.getJSONObject(0).getString("date"))
        val dayOffset = ChronoUnit.DAYS.between(first, LocalDate.now())
        val minutes = if (live) {
            val second = LocalTime.parse(days.getJSONObject(0).getJSONArray("lessons").getJSONObject(1).getString("start"))
            ChronoUnit.MINUTES.between(second, LocalTime.now().minusMinutes(ago))
        } else 0L
        fun moveDate(o: JSONObject, key: String) {
            o.optString(key).takeIf { it.isNotEmpty() }?.let { o.put(key, LocalDate.parse(it).plusDays(dayOffset).toString()) }
        }
        // Times wrap at midnight, which reorders a day late in the evening: fine for a test hook.
        fun moveTime(o: JSONObject, key: String) {
            if (minutes == 0L) return
            o.optString(key).takeIf { it.isNotEmpty() }?.let { o.put(key, LocalTime.parse(it).plusMinutes(minutes).toString()) }
        }
        for (d in days.objects()) {
            moveDate(d, "date")
            for (l in d.getJSONArray("lessons").objects()) {
                moveTime(l, "start")
                moveTime(l, "end")
            }
        }
        json.optJSONArray("homework")?.objects()?.forEach { moveDate(it, "due") }
        json.optJSONArray("exams")?.objects()?.forEach { moveDate(it, "date") }
        val now = OffsetDateTime.now()
        json.put("updated", (if (stale) now.minusDays(2) else now).truncatedTo(ChronoUnit.SECONDS).toString())
    }

    private fun JSONArray.objects() = (0 until length()).map { getJSONObject(it) }
}
