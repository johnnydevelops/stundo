package dev.johnnydevelops.stundo

import android.util.Log
import androidx.concurrent.futures.CallbackToFutureAdapter
import androidx.wear.protolayout.ActionBuilders
import androidx.wear.protolayout.ColorBuilders.argb
import androidx.wear.protolayout.DimensionBuilders.dp
import androidx.wear.protolayout.DimensionBuilders.expand
import androidx.wear.protolayout.DimensionBuilders.sp
import androidx.wear.protolayout.LayoutElementBuilders
import androidx.wear.protolayout.LayoutElementBuilders.Box
import androidx.wear.protolayout.LayoutElementBuilders.Column
import androidx.wear.protolayout.LayoutElementBuilders.FontStyle
import androidx.wear.protolayout.LayoutElementBuilders.LayoutElement
import androidx.wear.protolayout.LayoutElementBuilders.Row
import androidx.wear.protolayout.LayoutElementBuilders.Spacer
import androidx.wear.protolayout.LayoutElementBuilders.Text
import androidx.wear.protolayout.ModifiersBuilders
import androidx.wear.protolayout.ResourceBuilders
import androidx.wear.protolayout.TimelineBuilders
import androidx.wear.tiles.RequestBuilders
import androidx.wear.tiles.TileBuilders
import androidx.wear.tiles.TileService
import com.google.common.util.concurrent.ListenableFuture
import java.time.LocalDateTime
import java.time.ZoneId
import java.util.concurrent.TimeUnit

/**
 * The timetable tile: the running or next lesson in large type, then the next few.
 *
 * The tile is a timeline with one entry per stretch between lesson boundaries (see
 * [Snapshot.boundaries]), each laid out for its own start time, so the system flips it at
 * the right moment even if neither this service nor the phone runs then.
 */
class LessonTileService : TileService() {

    override fun onTileRequest(requestParams: RequestBuilders.TileRequest): ListenableFuture<TileBuilders.Tile> {
        val width = requestParams.deviceConfiguration.screenWidthDp.takeIf { it > 0 } ?: 192
        val tile = tile(width)
        Log.i(Store.TAG, "tile requested: ${tile.tileTimeline?.timelineEntries?.size} timeline entries")
        return CallbackToFutureAdapter.getFuture { it.set(tile); "tile" }
    }

    override fun onTileResourcesRequest(
        requestParams: RequestBuilders.ResourcesRequest,
    ): ListenableFuture<ResourceBuilders.Resources> {
        val res = ResourceBuilders.Resources.Builder().setVersion(RESOURCES).build()
        return CallbackToFutureAdapter.getFuture { it.set(res); "resources" }
    }

    private fun tile(screenWidth: Int): TileBuilders.Tile {
        val snapshot = Store.current(this)
        val zone = ZoneId.systemDefault()
        val now = LocalDateTime.now()
        val timeline = TimelineBuilders.Timeline.Builder()
        if (snapshot == null) {
            timeline.addTimelineEntry(entry(message(getString(R.string.no_data), screenWidth), null, null))
        } else {
            // Entry i covers [starts[i], starts[i+1]); the first starts now, the last never ends.
            val starts = listOf(now) + snapshot.boundaries(now)
            for ((i, start) in starts.withIndex()) {
                val end = starts.getOrNull(i + 1)
                timeline.addTimelineEntry(
                    entry(
                        layout(snapshot, start, screenWidth),
                        if (i == 0) null else start.atZone(zone).toInstant().toEpochMilli(),
                        end?.atZone(zone)?.toInstant()?.toEpochMilli(),
                    )
                )
            }
        }
        return TileBuilders.Tile.Builder()
            .setResourcesVersion(RESOURCES)
            .setTileTimeline(timeline.build())
            // The timeline covers the boundaries; this only rebuilds it now and then (and
            // after the snapshot runs out of entries). New data triggers an update anyway.
            .setFreshnessIntervalMillis(if (snapshot == null) 0 else TimeUnit.HOURS.toMillis(2))
            .build()
    }

    private fun entry(root: LayoutElement, startMillis: Long?, endMillis: Long?) =
        TimelineBuilders.TimelineEntry.Builder()
            .setLayout(LayoutElementBuilders.Layout.Builder().setRoot(root).build())
            .apply {
                if (startMillis != null || endMillis != null) {
                    val interval = TimelineBuilders.TimeInterval.Builder()
                    startMillis?.let { interval.setStartMillis(it) }
                    endMillis?.let { interval.setEndMillis(it) }
                    setValidity(interval.build())
                }
            }
            .build()

    /** The tile as it should look at [at]. */
    private fun layout(snapshot: Snapshot, at: LocalDateTime, screenWidth: Int): LayoutElement {
        val agenda = snapshot.agendaAt(at)
        val focus = agenda?.focus ?: return message(getString(R.string.no_lessons), screenWidth)
        val width = contentWidth(screenWidth)
        val label = when {
            agenda.current != null -> "${getString(R.string.now)} · ${getString(R.string.until, Format.time(focus.end))}"
            agenda.isToday -> "${getString(R.string.next)} · ${Format.time(focus.start)}"
            else -> "${Format.day(this, agenda.day.date, at.toLocalDate())} · ${Format.time(focus.start)}"
        }
        val column = Column.Builder()
            .setWidth(dp(width))
            .setHorizontalAlignment(LayoutElementBuilders.HORIZONTAL_ALIGN_CENTER)
            .addContent(text(label, 13f, ACCENT, bold = true))
            .addContent(text(focus.subject, 22f, stateColor(focus.state), bold = true))
            .addContent(text(Format.details(focus.room, focus.teacher), 14f, DIM))
        val rest = agenda.after().take(3)
        if (rest.isNotEmpty()) column.addContent(Spacer.Builder().setHeight(dp(8f)).build())
        for (l in rest) column.addContent(row(l, width))
        return Box.Builder()
            .setWidth(expand())
            .setHeight(expand())
            .setModifiers(ModifiersBuilders.Modifiers.Builder().setClickable(openApp()).build())
            .addContent(column.build())
            .build()
    }

    /** "10:45  Physik  PH1" with the subject color as a stripe. */
    private fun row(l: Snapshot.Lesson, width: Float): LayoutElement {
        val color = stateColor(l.state)
        val label = if (l.cancelled) "${l.subject} · ${getString(R.string.cancelled)}" else Format.details(l.subject, l.room)
        return Row.Builder()
            .setWidth(dp(width))
            .setVerticalAlignment(LayoutElementBuilders.VERTICAL_ALIGN_CENTER)
            .addContent(
                Box.Builder().setWidth(dp(3f)).setHeight(dp(14f))
                    .setModifiers(
                        ModifiersBuilders.Modifiers.Builder()
                            .setBackground(
                                ModifiersBuilders.Background.Builder()
                                    .setColor(argb(l.color))
                                    .setCorner(ModifiersBuilders.Corner.Builder().setRadius(dp(1.5f)).build())
                                    .build()
                            )
                            .build()
                    )
                    .build()
            )
            .addContent(Spacer.Builder().setWidth(dp(6f)).build())
            .addContent(text(Format.time(l.start), 13f, DIM))
            .addContent(Spacer.Builder().setWidth(dp(6f)).build())
            .addContent(
                Box.Builder()
                    .setWidth(expand())
                    .setHorizontalAlignment(LayoutElementBuilders.HORIZONTAL_ALIGN_START)
                    .addContent(text(label, 13f, color, align = LayoutElementBuilders.TEXT_ALIGN_START))
                    .build()
            )
            .build()
    }

    private fun message(s: String, screenWidth: Int): LayoutElement = Box.Builder()
        .setWidth(expand())
        .setHeight(expand())
        .setModifiers(ModifiersBuilders.Modifiers.Builder().setClickable(openApp()).build())
        .addContent(
            Column.Builder()
                .setWidth(dp(contentWidth(screenWidth)))
                .setHorizontalAlignment(LayoutElementBuilders.HORIZONTAL_ALIGN_CENTER)
                .addContent(text(getString(R.string.app_name), 13f, ACCENT, bold = true))
                .addContent(Spacer.Builder().setHeight(dp(4f)).build())
                .addContent(text(s, 15f, WHITE, maxLines = 3))
                .build()
        )
        .build()

    private fun text(
        s: String,
        size: Float,
        color: Int,
        bold: Boolean = false,
        maxLines: Int = 1,
        align: Int = LayoutElementBuilders.TEXT_ALIGN_CENTER,
    ): LayoutElement = Text.Builder()
        .setText(s)
        .setMaxLines(maxLines)
        .setOverflow(LayoutElementBuilders.TEXT_OVERFLOW_ELLIPSIZE)
        .setMultilineAlignment(align)
        .setFontStyle(
            FontStyle.Builder()
                .setSize(sp(size))
                .setColor(argb(color))
                .apply { if (bold) setWeight(LayoutElementBuilders.FONT_WEIGHT_BOLD) }
                .build()
        )
        .build()

    private fun openApp() = ModifiersBuilders.Clickable.Builder()
        .setId("open")
        .setOnClick(
            ActionBuilders.LaunchAction.Builder()
                .setAndroidActivity(
                    ActionBuilders.AndroidActivity.Builder()
                        .setPackageName(packageName)
                        .setClassName(MainActivity::class.java.name)
                        .build()
                )
                .build()
        )
        .build()

    private fun stateColor(state: String) = when (state) {
        "cancelled" -> CANCELLED
        "changed" -> CHANGED
        "exam" -> EXAM
        else -> WHITE
    }

    /** Keeps the text inside the round screen's safe area. */
    private fun contentWidth(screenWidth: Int) = screenWidth * 0.76f

    private companion object {
        const val RESOURCES = "1"
        const val WHITE = 0xFFFFFFFF.toInt()
        const val DIM = 0xFF9AA3AB.toInt()
        const val ACCENT = 0xFFFF6A3D.toInt()
        const val CHANGED = 0xFF2EC4A0.toInt()
        const val CANCELLED = 0xFFFF4D4D.toInt()
        const val EXAM = 0xFFFFB020.toInt()
    }
}
