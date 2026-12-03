package dev.johnnydevelops.stundo

import android.Manifest
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.widget.Toast
import androidx.core.content.FileProvider
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import java.io.File
import java.lang.ref.WeakReference
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/**
 * The JNI surface between Rust (`app/src/android/`) and Android.
 *
 * Rust calls the `@JvmStatic` methods below by name and signature (keep them in sync with
 * `app/src/android/platform.rs`; R8 keeps this class unobfuscated, see proguard-rules.pro).
 * Calls may arrive on any thread. The `external` functions are implemented in Rust
 * (`app/src/android/natives.rs`).
 */
object Bridge {
    const val TAG = "stundo"
    private const val SYNC_WORK = "timetable-sync"

    @Volatile private var initialised = false
    lateinit var app: Context
        private set

    /** The foreground activity, tracked by [StundoApp]. */
    @Volatile var activity: WeakReference<Activity>? = null

    private val main = Handler(Looper.getMainLooper())

    // --- Rust ---------------------------------------------------------------------------

    /** Installs the Rust Android platform (VM + this class cached on the Rust side). */
    @JvmStatic external fun nativeInit()

    /** Background check, see `background::check_changes`. Returns a JSON array of
     *  `{"id": Long, "title": String, "body": String}`. Blocks (network). */
    @JvmStatic external fun nativeCheckChanges(filesDir: String): String

    /** Completes `scanQr(request)`; `text` is null when cancelled or failed. */
    @JvmStatic external fun nativeQrResult(request: Long, text: String?)

    /** Completes `ssoLogin(request)`: `ok:<link>`, `err:<code>`, or null if closed. */
    @JvmStatic external fun nativeSsoResult(request: Long, result: String?)

    /** System bars + display cutout in pixels (see `StundoApp.reportInsets`). */
    @JvmStatic external fun nativeInsets(top: Int, bottom: Int, left: Int, right: Int)

    /** Debug hook: exercises the Rust -> Kotlin direction (see natives.rs). */
    @JvmStatic external fun nativeSelfTest(action: String): String

    /** Loads libstundo.so into the JVM and initialises the Rust side. Idempotent. */
    @JvmStatic
    @Synchronized
    fun init(context: Context) {
        if (context is Activity && activity == null) activity = WeakReference(context)
        if (initialised) return
        app = context.applicationContext
        System.loadLibrary("stundo")
        nativeInit()
        Notifications.createChannels(app)
        initialised = true
    }

    // --- Called from Rust ---------------------------------------------------------------

    @JvmStatic fun language(): String =
        app.resources.configuration.locales[0].toLanguageTag()

    @JvmStatic fun seal(data: ByteArray): ByteArray? = Secure.seal(data)

    @JvmStatic fun unseal(data: ByteArray): ByteArray? = Secure.unseal(data)

    @JvmStatic fun canScanQr(): Boolean =
        GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(app) ==
            ConnectionResult.SUCCESS

    /** Opens the Google code scanner (QR only, needs no camera permission). */
    @JvmStatic fun scanQr(request: Long) {
        val done = AtomicBoolean(false)
        fun finish(text: String?) {
            if (done.compareAndSet(false, true)) nativeQrResult(request, text)
        }
        main.post {
            try {
                val options = GmsBarcodeScannerOptions.Builder()
                    .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
                    .enableAutoZoom()
                    .build()
                val ctx: Context = activity?.get() ?: app
                GmsBarcodeScanning.getClient(ctx, options).startScan()
                    .addOnSuccessListener { finish(it.rawValue) }
                    .addOnCanceledListener { finish(null) }
                    .addOnFailureListener {
                        Log.w(TAG, "QR scanner failed", it)
                        finish(null)
                    }
            } catch (e: Exception) {
                Log.w(TAG, "QR scanner unavailable", e)
                finish(null)
            }
        }
    }

    /** Opens [SsoActivity] for the Microsoft 365 sign-in; see `Platform::sso_login`. */
    @JvmStatic fun ssoLogin(request: Long, startUrl: String, prefix: String, script: String): Boolean {
        val intent = Intent(app, SsoActivity::class.java)
            .putExtra(SsoActivity.EXTRA_REQUEST, request)
            .putExtra(SsoActivity.EXTRA_URL, startUrl)
            .putExtra(SsoActivity.EXTRA_PREFIX, prefix)
            .putExtra(SsoActivity.EXTRA_SCRIPT, script)
        start(intent)
        return true
    }

    @JvmStatic fun openFile(path: String, mime: String) {
        val uri = contentUri(path) ?: return
        val intent = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, mime)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        start(intent)
    }

    @JvmStatic fun shareFile(path: String, mime: String, title: String) {
        val uri = contentUri(path) ?: return
        val send = Intent(Intent.ACTION_SEND)
            .setType(mime)
            .putExtra(Intent.EXTRA_STREAM, uri)
            .putExtra(Intent.EXTRA_SUBJECT, title)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        send.clipData = ClipData.newRawUri(title, uri)
        start(Intent.createChooser(send, title))
    }

    @JvmStatic fun openUrl(url: String) {
        start(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
    }

    @JvmStatic fun exportDir(): String =
        File(app.cacheDir, "exports").apply { mkdirs() }.absolutePath

    @JvmStatic fun requestNotificationPermission() {
        if (Build.VERSION.SDK_INT < 33) return
        if (app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) ==
            PackageManager.PERMISSION_GRANTED
        ) return
        main.post {
            val a = activity?.get()
            if (a == null) Log.w(TAG, "no activity to ask for the notification permission")
            else a.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
        }
    }

    @JvmStatic fun scheduleNotification(id: Long, atUnix: Long, title: String, body: String) =
        Alarms.schedule(app, id, atUnix * 1000, title, body)

    @JvmStatic fun cancelNotification(id: Long) = Alarms.cancel(app, id)

    /** WorkManager periodic check (minimum 15 min, needs a network). */
    @JvmStatic fun setBackgroundSync(enabled: Boolean, minutes: Int) {
        val wm = WorkManager.getInstance(app)
        if (!enabled) {
            wm.cancelUniqueWork(SYNC_WORK)
            Log.i(TAG, "background sync off")
            return
        }
        val interval = maxOf(15, minutes).toLong()
        val request = PeriodicWorkRequestBuilder<SyncWorker>(interval, TimeUnit.MINUTES)
            .setConstraints(
                Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()
            )
            .build()
        wm.enqueueUniquePeriodicWork(SYNC_WORK, ExistingPeriodicWorkPolicy.UPDATE, request)
        Log.i(TAG, "background sync every $interval min")
    }

    /** Called after Rust rewrote widget.json / watch.json: home-screen widget and watch. */
    @JvmStatic fun refreshWidget() {
        StundoWidget.requestUpdate(app)
        WatchSync.push(app)
    }

    // --- Helpers ------------------------------------------------------------------------

    private fun contentUri(path: String): Uri? = try {
        FileProvider.getUriForFile(app, "${app.packageName}.files", File(path))
    } catch (e: IllegalArgumentException) {
        Log.w(TAG, "not shareable (outside files/cache dir): $path", e)
        null
    }

    /** Starts from the foreground activity if there is one, else as a new task. */
    private fun start(intent: Intent) {
        main.post {
            val a = activity?.get()
            try {
                if (a != null) a.startActivity(intent)
                else app.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            } catch (e: ActivityNotFoundException) {
                Log.w(TAG, "no activity for $intent", e)
                Toast.makeText(app, R.string.no_app, Toast.LENGTH_SHORT).show()
            }
        }
    }
}
