package dev.johnnydevelops.stundo

import android.app.PendingIntent
import android.content.Intent
import android.graphics.drawable.Icon
import android.os.Build
import androidx.wear.protolayout.expression.DynamicBuilders.DynamicInstant
import androidx.wear.watchface.complications.data.ComplicationData
import androidx.wear.watchface.complications.data.ComplicationText
import androidx.wear.watchface.complications.data.ComplicationType
import androidx.wear.watchface.complications.data.LongTextComplicationData
import androidx.wear.watchface.complications.data.MonochromaticImage
import androidx.wear.watchface.complications.data.NoDataComplicationData
import androidx.wear.watchface.complications.data.PlainComplicationText
import androidx.wear.watchface.complications.data.RangedValueComplicationData
import androidx.wear.watchface.complications.data.ShortTextComplicationData
import androidx.wear.watchface.complications.datasource.ComplicationDataTimeline
import androidx.wear.watchface.complications.datasource.ComplicationRequest
import androidx.wear.watchface.complications.datasource.SuspendingTimelineComplicationDataSourceService
import androidx.wear.watchface.complications.datasource.TimeInterval
import androidx.wear.watchface.complications.datasource.TimelineEntry
import java.time.Duration
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.ZoneId

/**
 * Watch-face complication for the current/next lesson:
 * - SHORT_TEXT: the next lesson's start and room ("10:45" / "PH1"); during the last lesson
 *   of the day its room and end.
 * - LONG_TEXT: "Physik · PH1 · 10:45" titled "Next" (or "Now", "Tomorrow").
 * - RANGED_VALUE: progress through the running lesson.
 *
 * Like the tile it answers with a timeline (one entry per stretch between lesson
 * boundaries), so faces switch lessons on time without asking again.
 */
class LessonComplicationService : SuspendingTimelineComplicationDataSourceService() {

    override suspend fun onComplicationRequest(request: ComplicationRequest): ComplicationDataTimeline? {
        val type = request.complicationType
        val snapshot = Store.current(this)
        val now = LocalDateTime.now()
        if (snapshot == null) return ComplicationDataTimeline(empty(type, getString(R.string.no_data)), emptyList())

        val zone = ZoneId.systemDefault()
        val starts = listOf(now) + snapshot.boundaries(now)
        val entries = mutableListOf<TimelineEntry>()
        for ((i, start) in starts.withIndex()) {
            // The last stretch has no end: a week stands in for "until new data arrives".
            val end = starts.getOrNull(i + 1) ?: start.plusDays(7)
            entries += TimelineEntry(
                TimeInterval(start.atZone(zone).toInstant(), end.atZone(zone).toInstant()),
                data(type, snapshot.agendaAt(start), start),
            )
        }
        return ComplicationDataTimeline(data(type, snapshot.agendaAt(now), now), entries)
    }

    override fun getPreviewData(type: ComplicationType): ComplicationData? {
        val today = LocalDate.now()
        val physics = Snapshot.Lesson(
            LocalTime.of(10, 45), LocalTime.of(11, 30), getString(R.string.preview_subject),
            "", "PH1", "regular", 0,
        )
        val day = Snapshot.Day(today, listOf(physics))
        val at = today.atTime(if (type == ComplicationType.RANGED_VALUE) LocalTime.of(11, 0) else LocalTime.of(10, 0))
        val agenda = if (type == ComplicationType.RANGED_VALUE) Agenda(day, true, physics, null)
        else Agenda(day, true, null, physics)
        return data(type, agenda, at, preview = true)
    }

    /** The complication for [agenda] as of [at]. Always of [type] (timeline entries must be). */
    private fun data(type: ComplicationType, agenda: Agenda?, at: LocalDateTime, preview: Boolean = false): ComplicationData {
        val focus = agenda?.focus ?: return empty(type, getString(R.string.no_lessons))
        val current = agenda.current
        val dayLabel = if (agenda.isToday) null else Format.day(this, agenda.day.date, at.toLocalDate())
        val description = text(Format.details(focus.subject, focus.room, Format.range(focus)))
        val tap = if (preview) null else openApp()
        return when (type) {
            ComplicationType.SHORT_TEXT -> {
                val (main, title) = when {
                    agenda.next != null -> Format.time(agenda.next.start) to agenda.next.room.ifBlank { agenda.next.subject }
                    else -> focus.room.ifBlank { focus.subject } to "–${Format.time(focus.end)}"
                }
                ShortTextComplicationData.Builder(text(main), description)
                    .setTitle(text(title))
                    .setMonochromaticImage(icon())
                    .setTapAction(tap)
                    .build()
            }
            ComplicationType.LONG_TEXT -> {
                val title = when {
                    current != null -> getString(R.string.now)
                    dayLabel != null -> dayLabel
                    else -> getString(R.string.next)
                }
                val time = if (current != null) getString(R.string.until, Format.time(focus.end)) else Format.time(focus.start)
                LongTextComplicationData.Builder(text(Format.details(focus.subject, focus.room, time)), description)
                    .setTitle(text(title))
                    .setMonochromaticImage(icon())
                    .setTapAction(tap)
                    .build()
            }
            ComplicationType.RANGED_VALUE -> ranged(agenda, at, description, tap, dynamic = !preview)
            else -> empty(type, "")
        }
    }

    /** Progress through the running lesson; empty (0) between lessons, labelled with the next start. */
    private fun ranged(
        agenda: Agenda,
        at: LocalDateTime,
        description: ComplicationText,
        tap: PendingIntent?,
        dynamic: Boolean,
    ): ComplicationData {
        val current = agenda.current
        if (current == null) {
            val next = agenda.focus!!
            return RangedValueComplicationData.Builder(0f, 0f, 1f, description)
                .setText(text(Format.time(next.start)))
                .setTitle(text(next.room.ifBlank { next.subject }))
                .setMonochromaticImage(icon())
                .setTapAction(tap)
                .build()
        }
        val date = agenda.day.date
        val zone = ZoneId.systemDefault()
        val start = date.atTime(current.start).atZone(zone).toInstant()
        val length = Duration.between(current.start, current.end).seconds.toFloat()
        val elapsed = Duration.between(date.atTime(current.start), at).seconds.toFloat().coerceIn(0f, length)
        // Previews must be static.
        val builder = if (dynamic && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            // Evaluated by the face every second: seconds since the lesson started.
            val elapsedNow = DynamicInstant.withSecondsPrecision(start)
                .durationUntil(DynamicInstant.platformTimeWithSecondsPrecision())
                .toIntSeconds()
                .asFloat()
            RangedValueComplicationData.Builder(elapsedNow, elapsed, 0f, length, description)
        } else {
            RangedValueComplicationData.Builder(elapsed, 0f, length, description)
        }
        return builder
            .setText(text(current.room.ifBlank { current.subject }))
            .setTitle(text("–${Format.time(current.end)}"))
            .setMonochromaticImage(icon())
            .setTapAction(tap)
            .build()
    }

    /** A placeholder of [type] (a NoData default would not allow typed timeline entries). */
    private fun empty(type: ComplicationType, message: String): ComplicationData {
        val description = text(message.ifEmpty { getString(R.string.app_name) })
        return when (type) {
            ComplicationType.SHORT_TEXT -> ShortTextComplicationData.Builder(text("–"), description)
                .setMonochromaticImage(icon()).setTapAction(openApp()).build()
            ComplicationType.LONG_TEXT -> LongTextComplicationData.Builder(text(message), description)
                .setTitle(text(getString(R.string.app_name)))
                .setMonochromaticImage(icon()).setTapAction(openApp()).build()
            ComplicationType.RANGED_VALUE -> RangedValueComplicationData.Builder(0f, 0f, 1f, description)
                .setText(text("–")).setMonochromaticImage(icon()).setTapAction(openApp()).build()
            else -> NoDataComplicationData()
        }
    }

    private fun text(s: String) = PlainComplicationText.Builder(s).build()

    private fun icon() = MonochromaticImage.Builder(Icon.createWithResource(this, R.drawable.ic_complication)).build()

    private fun openApp(): PendingIntent = PendingIntent.getActivity(
        this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
}
