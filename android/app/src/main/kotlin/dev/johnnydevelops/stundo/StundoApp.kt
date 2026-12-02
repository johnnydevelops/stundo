package dev.johnnydevelops.stundo

import android.app.Activity
import android.app.Application
import android.os.Bundle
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
            override fun onActivityCreated(a: Activity, b: Bundle?) = track(a)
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
}
