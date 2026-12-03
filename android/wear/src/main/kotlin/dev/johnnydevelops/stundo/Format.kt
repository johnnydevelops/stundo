package dev.johnnydevelops.stundo

import android.content.Context
import android.text.format.DateFormat
import java.time.LocalDate
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit

/** Text shared by the app, the tile and the complication. */
object Format {
    private val HM = DateTimeFormatter.ofPattern("HH:mm")

    fun time(t: LocalTime): String = t.format(HM)

    fun range(l: Snapshot.Lesson) = "${time(l.start)}–${time(l.end)}"

    /** "Today", "Tomorrow" or e.g. "Fri, 5 Dec" in the watch's locale. */
    fun day(ctx: Context, date: LocalDate, today: LocalDate): String = when (date) {
        today -> ctx.getString(R.string.today)
        today.plusDays(1) -> ctx.getString(R.string.tomorrow)
        else -> date(ctx, date)
    }

    fun date(ctx: Context, date: LocalDate): String {
        val locale = ctx.resources.configuration.locales[0]
        val pattern = DateFormat.getBestDateTimePattern(locale, "EEEdMMM")
        return date.format(DateTimeFormatter.ofPattern(pattern, locale))
    }

    /** "Today", "Tomorrow", "In 5 days". */
    fun countdown(ctx: Context, date: LocalDate, today: LocalDate): String {
        val days = ChronoUnit.DAYS.between(today, date).toInt()
        return when {
            days <= 0 -> ctx.getString(R.string.today)
            days == 1 -> ctx.getString(R.string.tomorrow)
            else -> ctx.resources.getQuantityString(R.plurals.exam_in_days, days, days)
        }
    }

    /** "R104 · HUB", leaving out what's empty. */
    fun details(vararg parts: String) = parts.filter { it.isNotBlank() }.joinToString(" · ")
}
