package dev.johnnydevelops.stundo

import android.os.Bundle
import android.text.format.DateUtils
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.wear.compose.foundation.lazy.TransformingLazyColumn
import androidx.wear.compose.foundation.lazy.TransformingLazyColumnScope
import androidx.wear.compose.foundation.lazy.rememberTransformingLazyColumnState
import androidx.wear.compose.foundation.pager.rememberPagerState
import androidx.wear.compose.material3.AnimatedPage
import androidx.wear.compose.material3.AppScaffold
import androidx.wear.compose.material3.Card
import androidx.wear.compose.material3.CardDefaults
import androidx.wear.compose.material3.ColorScheme
import androidx.wear.compose.material3.HorizontalPagerScaffold
import androidx.wear.compose.material3.ListHeader
import androidx.wear.compose.material3.MaterialTheme
import androidx.wear.compose.material3.ScreenScaffold
import androidx.wear.compose.material3.SurfaceTransformation
import androidx.wear.compose.material3.Text
import androidx.wear.compose.material3.lazy.rememberTransformationSpec
import androidx.wear.compose.material3.lazy.transformedHeight
import androidx.wear.compose.foundation.pager.HorizontalPager
import kotlinx.coroutines.delay
import java.time.Instant
import java.time.LocalDateTime

/**
 * Three pages: the day's lessons, open homework and upcoming exams. Everything comes from
 * the phone's latest snapshot ([Store]); the current lesson is worked out from this
 * watch's clock, re-checked every minute.
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // In case the listener missed the latest item.
        DataLayerService.fetch(this)
        setContent { StundoApp() }
    }
}

private val Accent = Color(0xFFFF6A3D)
private val Dim = Color(0xFF9AA3AB)
private val Changed = Color(0xFF2EC4A0)
private val Cancelled = Color(0xFFFF4D4D)
private val ExamColor = Color(0xFFFFB020)

@Composable
private fun StundoApp() {
    val ctx = LocalContext.current
    val snapshot by Store.flow(ctx).collectAsState()
    // Ticks on the minute, so "now" moves on while the app stays open.
    val now by produceState(LocalDateTime.now()) {
        while (true) {
            delay(60_000L - System.currentTimeMillis() % 60_000L + 50)
            value = LocalDateTime.now()
        }
    }
    MaterialTheme(colorScheme = ColorScheme(primary = Accent, onPrimary = Color.Black)) {
        AppScaffold {
            val data = snapshot
            if (data == null) {
                Box(Modifier.fillMaxSize().padding(horizontal = 28.dp), contentAlignment = Alignment.Center) {
                    Empty(stringResource(R.string.no_data), stringResource(R.string.no_data_hint))
                }
                return@AppScaffold
            }
            val pager = rememberPagerState(pageCount = { 3 })
            HorizontalPagerScaffold(pagerState = pager) {
                HorizontalPager(state = pager) { page ->
                    AnimatedPage(pageIndex = page, pagerState = pager) {
                        when (page) {
                            0 -> LessonsPage(data, now)
                            1 -> HomeworkPage(data, now)
                            else -> ExamsPage(data, now)
                        }
                    }
                }
            }
        }
    }
}

/** A scrolling page with the curved list transformations. */
@Composable
private fun Page(initialItem: Int = -1, content: TransformingLazyColumnScope.() -> Unit) {
    val state = rememberTransformingLazyColumnState(initialAnchorItemIndex = initialItem)
    ScreenScaffold(scrollState = state) { padding ->
        TransformingLazyColumn(state = state, contentPadding = padding) { content() }
    }
}

@Composable
private fun LessonsPage(data: Snapshot, now: LocalDateTime) {
    val ctx = LocalContext.current
    val agenda = data.agendaAt(now)
    val lessons = agenda?.day?.lessons.orEmpty()
    // Start at the featured lesson (header and stale note come first).
    val focusIndex = lessons.indexOfFirst { it === agenda?.focus }
    val stale = data.isStale(Instant.now())
    val offset = if (stale) 2 else 1
    Page(initialItem = if (focusIndex > 0) focusIndex + offset else -1) {
        item {
            ListHeader {
                Text(agenda?.let { Format.day(ctx, it.day.date, now.toLocalDate()) } ?: stringResource(R.string.today))
            }
        }
        if (stale) item { Updated(data) }
        if (agenda == null) {
            item { Empty(stringResource(R.string.no_lessons), null) }
            item { BetaNote() }
            return@Page
        }
        lessons.forEach { l ->
            item {
                val spec = rememberTransformationSpec()
                LessonCard(
                    l,
                    current = l === agenda.current,
                    modifier = Modifier.fillMaxWidth().transformedHeight(this, spec),
                    transformation = SurfaceTransformation(spec),
                )
            }
        }
        item { BetaNote() }
    }
}

/** The watch app is new and not yet tried on every watch: say so below the lessons. */
@Composable
private fun BetaNote() {
    Text(
        stringResource(R.string.beta_version),
        style = MaterialTheme.typography.labelSmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
        modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
    )
}

@Composable
private fun LessonCard(l: Snapshot.Lesson, current: Boolean, modifier: Modifier, transformation: SurfaceTransformation) {
    val colors = if (current) {
        CardDefaults.cardColors(containerColor = Accent.copy(alpha = 0.28f))
    } else {
        CardDefaults.cardColors()
    }
    Card(modifier = modifier, colors = colors, transformation = transformation) {
        Row(Modifier.height(IntrinsicSize.Min)) {
            Box(
                Modifier.width(4.dp).fillMaxHeight()
                    .background(Color(l.color), RoundedCornerShape(2.dp))
            )
            Spacer(Modifier.width(8.dp))
            Column {
                val subjectColor = when (l.state) {
                    "cancelled" -> Cancelled
                    "changed" -> Changed
                    else -> MaterialTheme.colorScheme.onSurface
                }
                Text(
                    l.subject,
                    color = subjectColor,
                    fontWeight = if (current) FontWeight.Bold else FontWeight.Medium,
                    textDecoration = if (l.cancelled) TextDecoration.LineThrough else null,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    Format.details(Format.range(l), l.room),
                    style = MaterialTheme.typography.bodySmall,
                    color = Dim,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val tag = when {
                    current -> stringResource(R.string.now) to Accent
                    else -> when (l.state) {
                        "cancelled" -> stringResource(R.string.cancelled) to Cancelled
                        "exam" -> stringResource(R.string.exam) to ExamColor
                        else -> null
                    }
                }
                tag?.let { (s, c) -> Text(s, style = MaterialTheme.typography.labelSmall, color = c) }
            }
        }
    }
}

@Composable
private fun HomeworkPage(data: Snapshot, now: LocalDateTime) {
    val ctx = LocalContext.current
    val today = now.toLocalDate()
    Page {
        item { ListHeader { Text(stringResource(R.string.homework)) } }
        if (data.homework.isEmpty()) {
            item { Empty(stringResource(R.string.no_homework), null) }
            return@Page
        }
        data.homework.groupBy { it.due }.forEach { (due, list) ->
            item {
                Text(
                    Format.day(ctx, due, today),
                    style = MaterialTheme.typography.labelMedium,
                    color = Accent,
                    modifier = Modifier.padding(top = 6.dp),
                )
            }
            list.forEach { h ->
                item {
                    val spec = rememberTransformationSpec()
                    Card(
                        modifier = Modifier.fillMaxWidth().transformedHeight(this, spec),
                        transformation = SurfaceTransformation(spec),
                    ) {
                        if (h.subject.isNotBlank()) Text(h.subject, fontWeight = FontWeight.Bold)
                        Text(h.text, style = MaterialTheme.typography.bodySmall, maxLines = 5, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

@Composable
private fun ExamsPage(data: Snapshot, now: LocalDateTime) {
    val ctx = LocalContext.current
    val today = now.toLocalDate()
    // The snapshot may be a few days old: drop what is over by the watch's clock.
    val exams = data.exams.filter { it.date > today || (it.date == today && (it.end == null || it.end > now.toLocalTime())) }
    Page {
        item { ListHeader { Text(stringResource(R.string.exams)) } }
        if (exams.isEmpty()) {
            item { Empty(stringResource(R.string.no_exams), null) }
            return@Page
        }
        exams.forEach { e ->
            item {
                val spec = rememberTransformationSpec()
                Card(
                    modifier = Modifier.fillMaxWidth().transformedHeight(this, spec),
                    transformation = SurfaceTransformation(spec),
                ) {
                    Text(Format.countdown(ctx, e.date, today), style = MaterialTheme.typography.labelSmall, color = ExamColor)
                    Text(e.title, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    val time = if (e.start != null && e.end != null) "${Format.time(e.start)}–${Format.time(e.end)}" else ""
                    Text(
                        Format.details(Format.date(ctx, e.date), time, e.room),
                        style = MaterialTheme.typography.bodySmall,
                        color = Dim,
                    )
                }
            }
        }
    }
}

/** "Updated 2 days ago": shown when the phone hasn't synced for a day. */
@Composable
private fun Updated(data: Snapshot) {
    val updated = data.updated ?: return
    val ago = DateUtils.getRelativeTimeSpanString(
        updated.toEpochMilli(), System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS,
    ).toString()
    Text(
        stringResource(R.string.updated, ago),
        style = MaterialTheme.typography.labelSmall,
        color = ExamColor,
        textAlign = TextAlign.Center,
        modifier = Modifier.fillMaxWidth(),
    )
}

@Composable
private fun Empty(title: String, hint: String?) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 8.dp)) {
        Text(title, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth())
        if (hint != null) {
            Text(
                hint,
                style = MaterialTheme.typography.bodySmall,
                color = Dim,
                textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
            )
        }
    }
}
