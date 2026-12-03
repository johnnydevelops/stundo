package dev.johnnydevelops.stundo

import android.app.Activity
import android.app.Application
import android.app.NativeActivity
import android.os.Build
import android.os.Bundle
import android.view.WindowInsets
import java.lang.ref.WeakReference

/**
 * Runs first in every process start (activity, WorkManager worker, receivers, widget):
 * loads the Rust library and installs the Android platform before anything else runs.
 * Also tracks the foreground activity for calls that need one (QR scanner, permission
 * request, chooser dialogs).
 */
class StundoApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Bridge.init(this)
        registerActivityLifecycleCallbacks(object : ActivityLifecycleCallbacks {
            override fun onActivityCreated(a: Activity, b: Bundle?) {
                track(a)
                if (a is NativeActivity) reportInsets(a)
            }
            override fun onActivityStarted(a: Activity) = track(a)
            override fun onActivityResumed(a: Activity) = track(a)
            override fun onActivityPaused(a: Activity) {}
            override fun onActivityStopped(a: Activity) {}
            override fun onActivitySaveInstanceState(a: Activity, b: Bundle) {}
            override fun onActivityDestroyed(a: Activity) {
                if (Bridge.activity?.get() === a) Bridge.activity = null
            }
        })
    }

    private fun track(a: Activity) {
        Bridge.activity = WeakReference(a)
    }

    /**
     * Reports the system bars and the display cutout to Rust after every layout. Slint
     * takes its safe area from `WindowMetrics`, which on devices whose status bar is
     * taller than the default (a camera cutout) reports the default height, so the UI
     * slid under the status bar. The UI uses the larger of both values.
     * A layout listener, because Slint owns the decor view's insets listener.
     */
    private fun reportInsets(a: Activity) {
        val view = a.window.decorView
        var last: List<Int>? = null
        view.viewTreeObserver.addOnGlobalLayoutListener {
            val wi = view.rootWindowInsets ?: return@addOnGlobalLayoutListener
            val edges = if (Build.VERSION.SDK_INT >= 30) {
                val i = wi.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                listOf(i.top, i.bottom, i.left, i.right)
            } else {
                @Suppress("DEPRECATION")
                listOf(wi.stableInsetTop, wi.stableInsetBottom, wi.stableInsetLeft, wi.stableInsetRight)
            }
            if (edges != last) {
                last = edges
                Bridge.nativeInsets(edges[0], edges[1], edges[2], edges[3])
            }
        }
    }
}
