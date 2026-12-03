package dev.johnnydevelops.stundo

import android.graphics.Color
import org.json.JSONArray
import org.json.JSONObject
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.OffsetDateTime

/**
 * The phone's `watch.json` (Rust `app/src/watch.rs`, format version 1), parsed leniently:
 * unknown fields are ignored, missing ones get defaults and malformed entries are dropped,
 * so a newer phone app never leaves the watch blank.
 *
 * Times are the school's wall-clock times; they are read as the watch's local time.
 */
class Snapshot(
    val updated: Instant?,
    val days: List<Day>,
    val homework: List<Homework>,
    val exams: List<Exam>,
) {
    class Day(val date: LocalDate, val lessons: List<Lesson>)

    class Lesson(
        val start: LocalTime,
        val end: LocalTime,
        val subject: String,
        val teacher: String,
        val room: String,
        /** regular, cancelled, changed, exam or event. */
        val state: String,
        /** ARGB, from the subject's WebUntis color. */
        val color: Int,
    ) {
        val cancelled get() = state == "cancelled"
    }

    class Homework(val id: Long, val due: LocalDate, val subject: String, val text: String)

    class Exam(
        val date: LocalDate,
        val start: LocalTime?,
        val end: LocalTime?,
        val subject: String,
        val title: String,
        val room: String,
    )

    /** The snapshot is older than a day: the phone hasn't synced (worth saying so). */
    fun isStale(now: Instant): Boolean =
        updated != null && Duration.between(updated, now) > Duration.ofHours(24)

    /**
     * What to show at [now]: today while a lesson that takes place is still ahead or running,
     * otherwise the next day with lessons. Null when the snapshot has nothing left.
     */
    fun agendaAt(now: LocalDateTime): Agenda? {
        val today = now.toLocalDate()
        val time = now.toLocalTime()
        val day = days.firstOrNull { d ->
            d.date == today && d.lessons.any { !it.cancelled && it.end > time }
        } ?: days.firstOrNull { it.date > today } ?: return null
        val isToday = day.date == today
        val held = day.lessons.filter { !it.cancelled }
        val current = if (isToday) held.firstOrNull { it.start <= time && time < it.end } else null
        val next = held.firstOrNull { !isToday || it.start > time }
        return Agenda(day, isToday, current, next)
    }

    /**
     * Every moment after [from] at which [agendaAt] can change: lesson starts and ends and
     * midnights ("tomorrow" becomes "today"). Tiles and complications get one timeline entry
     * per interval, so they flip on time without the phone.
     */
    fun boundaries(from: LocalDateTime, limit: Int = 60): List<LocalDateTime> {
        val all = sortedSetOf<LocalDateTime>()
        for (d in days) {
            all += d.date.atStartOfDay()
            all += d.date.plusDays(1).atStartOfDay()
            for (l in d.lessons) {
                all += d.date.atTime(l.start)
                all += d.date.atTime(l.end)
            }
        }
        return all.filter { it > from }.take(limit)
    }

    companion object {
        /** Null if [bytes] aren't a JSON object at all. */
        fun parse(bytes: ByteArray): Snapshot? {
            val o = runCatching { JSONObject(String(bytes, Charsets.UTF_8)) }.getOrNull() ?: return null
            val updated = runCatching { OffsetDateTime.parse(o.optString("updated")).toInstant() }.getOrNull()
            val days = o.optJSONArray("days").objects().mapNotNull { d ->
                val date = date(d.optString("date")) ?: return@mapNotNull null
                val lessons = d.optJSONArray("lessons").objects().mapNotNull(::lesson).sortedBy { it.start }
                Day(date, lessons)
            }.filter { it.lessons.isNotEmpty() }.sortedBy { it.date }
            val homework = o.optJSONArray("homework").objects().mapNotNull { h ->
                Homework(
                    h.optLong("id"),
                    date(h.optString("due")) ?: return@mapNotNull null,
                    h.optString("subject"),
                    h.optString("text"),
                )
            }.sortedBy { it.due }
            val exams = o.optJSONArray("exams").objects().mapNotNull { e ->
                Exam(
                    date(e.optString("date")) ?: return@mapNotNull null,
                    time(e.optString("start")),
                    time(e.optString("end")),
                    e.optString("subject"),
                    e.optString("title").ifEmpty { e.optString("subject") },
                    e.optString("room"),
                )
            }.sortedWith(compareBy({ it.date }, { it.start }))
            return Snapshot(updated, days, homework, exams)
        }

        private fun lesson(o: JSONObject): Lesson? {
            val start = time(o.optString("start")) ?: return null
            val end = time(o.optString("end"))?.takeIf { it > start } ?: return null
            return Lesson(
                start, end,
                o.optString("subject"), o.optString("teacher"), o.optString("room"),
                o.optString("state", "regular"),
                runCatching { Color.parseColor(o.optString("color")) }.getOrDefault(Color.GRAY),
            )
        }

        private fun JSONArray?.objects(): List<JSONObject> =
            if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }

        private fun date(s: String) = runCatching { LocalDate.parse(s) }.getOrNull()

        private fun time(s: String) = runCatching { LocalTime.parse(s) }.getOrNull()
    }
}

/**
 * The day to show and, from the watch's clock, the running and the next lesson that takes
 * place (cancelled lessons are listed but never "now" or "next").
 */
class Agenda(
    val day: Snapshot.Day,
    val isToday: Boolean,
    val current: Snapshot.Lesson?,
    val next: Snapshot.Lesson?,
) {
    /** The lesson to feature: the running one, else the next. */
    val focus get() = current ?: next

    /** Lessons after [focus], for "then" rows. */
    fun after(): List<Snapshot.Lesson> {
        val f = focus ?: return emptyList()
        return day.lessons.dropWhile { it !== f }.drop(1)
    }
}
