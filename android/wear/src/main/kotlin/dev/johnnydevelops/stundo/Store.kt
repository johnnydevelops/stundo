package dev.johnnydevelops.stundo

import android.content.ComponentName
import android.content.Context
import android.util.Log
import androidx.wear.tiles.TileService
import androidx.wear.watchface.complications.datasource.ComplicationDataSourceUpdateRequester
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import java.io.File

/**
 * The latest snapshot from the phone, kept as `<filesDir>/watch.json` so the tile and the
 * complication have it after a reboot, without the phone.
 */
object Store {
    const val TAG = "stundo"
    private const val FILE = "watch.json"

    private val state = MutableStateFlow<Snapshot?>(null)
    @Volatile private var loaded = false

    /** The snapshot, updated whenever a new one is saved (for the app UI). */
    fun flow(ctx: Context): StateFlow<Snapshot?> {
        load(ctx)
        return state
    }

    fun current(ctx: Context): Snapshot? {
        load(ctx)
        return state.value
    }

    @Synchronized
    private fun load(ctx: Context) {
        if (loaded) return
        state.value = runCatching { File(ctx.filesDir, FILE).readBytes() }.getOrNull()?.let(Snapshot::parse)
        loaded = true
    }

    /**
     * Replaces the snapshot with [bytes] (written atomically, so a reader never sees half a
     * file) and refreshes the tile and complications. Ignores unchanged or unreadable data;
     * returns whether anything changed.
     */
    @Synchronized
    fun save(ctx: Context, bytes: ByteArray): Boolean {
        val file = File(ctx.filesDir, FILE)
        if (file.isFile && runCatching { file.readBytes() }.getOrNull()?.contentEquals(bytes) == true) {
            load(ctx)
            return false
        }
        val snapshot = Snapshot.parse(bytes) ?: run {
            Log.w(TAG, "ignoring a snapshot that isn't JSON (${bytes.size} bytes)")
            return false
        }
        val tmp = File(ctx.filesDir, "$FILE.tmp")
        tmp.writeBytes(bytes)
        if (!tmp.renameTo(file)) {
            Log.w(TAG, "could not replace $file")
            tmp.delete()
            return false
        }
        state.value = snapshot
        loaded = true
        Log.i(TAG, "snapshot saved: ${snapshot.days.size} day(s), ${snapshot.homework.size} homework, ${snapshot.exams.size} exam(s)")
        refreshSurfaces(ctx)
        return true
    }

    /** Forgets the snapshot (debug builds: test the empty state). */
    @Synchronized
    fun clear(ctx: Context) {
        File(ctx.filesDir, FILE).delete()
        state.value = null
        loaded = true
        refreshSurfaces(ctx)
    }

    /** Asks the system to re-request the tile and every complication using our data source. */
    fun refreshSurfaces(ctx: Context) {
        val app = ctx.applicationContext
        runCatching { TileService.getUpdater(app).requestUpdate(LessonTileService::class.java) }
            .onFailure { Log.w(TAG, "tile update request failed", it) }
        runCatching {
            ComplicationDataSourceUpdateRequester
                .create(app, ComponentName(app, LessonComplicationService::class.java))
                .requestUpdateAll()
        }.onFailure { Log.w(TAG, "complication update request failed", it) }
    }
}
