package dev.johnnydevelops.stundo

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Color
import android.os.Bundle
import android.util.Log
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.TextView

/**
 * Sign in with Microsoft 365: shows the school's WebUntis page in a WebView, which sends
 * the user through the Microsoft login and back. On every page of the school's server
 * under `/WebUntis/` the script from Rust (`platform::SSO_SCRIPT`) runs; it reads the
 * Untis Mobile app credentials and posts them to [Js.result]. The result goes to Rust
 * once (`Bridge.nativeSsoResult`); closing the page reports null (cancelled).
 *
 * Only the TOTP secret from the result is kept, so the WebView's cookies are cleared
 * before and after.
 */
class SsoActivity : Activity() {
    companion object {
        const val EXTRA_REQUEST = "request"
        const val EXTRA_URL = "url"
        const val EXTRA_PREFIX = "prefix"
        const val EXTRA_SCRIPT = "script"
    }

    private var request = 0L
    private var delivered = false
    private lateinit var web: WebView
    private lateinit var prefix: String
    private lateinit var script: String

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        request = intent.getLongExtra(EXTRA_REQUEST, 0)
        prefix = intent.getStringExtra(EXTRA_PREFIX) ?: ""
        script = intent.getStringExtra(EXTRA_SCRIPT) ?: ""
        val start = intent.getStringExtra(EXTRA_URL)
        if (savedInstanceState == null) clearCookies()

        val dp = { v: Int ->
            TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v.toFloat(), resources.displayMetrics).toInt()
        }
        val dark = (resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK) ==
            android.content.res.Configuration.UI_MODE_NIGHT_YES
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(if (dark) Color.rgb(0x1d, 0x20, 0x23) else Color.WHITE)
            addView(ImageButton(this@SsoActivity).apply {
                setImageResource(android.R.drawable.ic_menu_close_clear_cancel)
                setColorFilter(if (dark) Color.WHITE else Color.BLACK)
                background = null
                contentDescription = getString(R.string.close)
                setOnClickListener { finish() }
            }, LinearLayout.LayoutParams(dp(56), dp(56)))
            addView(TextView(this@SsoActivity).apply {
                text = getString(R.string.sso_title)
                setTextColor(if (dark) Color.WHITE else Color.BLACK)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 18f)
            })
        }
        web = WebView(this)
        web.settings.javaScriptEnabled = true
        web.settings.domStorageEnabled = true
        CookieManager.getInstance().setAcceptCookie(true)
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, true)
        web.addJavascriptInterface(Js(), "StundoSso")
        web.webViewClient = object : WebViewClient() {
            override fun onPageFinished(view: WebView, url: String) {
                if (isSchoolPage(url)) view.evaluateJavascript(script, null)
            }
        }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(if (dark) Color.rgb(0x1d, 0x20, 0x23) else Color.WHITE)
            addView(bar, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(56)))
            addView(web, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))
        }
        // Edge to edge (target SDK 35+): keep clear of the status/navigation bars and IME.
        // WindowInsets.Type exists from API 30 only: touching it on Android 8–10 crashes.
        root.setOnApplyWindowInsetsListener { v, insets ->
            if (android.os.Build.VERSION.SDK_INT >= 30) {
                val i = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
                v.setPadding(i.left, i.top, i.right, i.bottom)
            } else {
                @Suppress("DEPRECATION")
                v.setPadding(
                    insets.systemWindowInsetLeft, insets.systemWindowInsetTop,
                    insets.systemWindowInsetRight, insets.systemWindowInsetBottom,
                )
            }
            insets
        }
        setContentView(root)
        if (savedInstanceState != null) web.restoreState(savedInstanceState)
        else if (start != null) web.loadUrl(start)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        web.saveState(outState)
    }

    /** The school's server under /WebUntis/, not the OAuth hand-off. */
    private fun isSchoolPage(url: String): Boolean =
        url.startsWith(prefix) && !url.contains("/oauth2/")

    override fun onDestroy() {
        // Cancelled unless the page already answered (also when the system kills us).
        if (isFinishing) deliver(null)
        web.removeJavascriptInterface("StundoSso")
        web.destroy()
        if (isFinishing) clearCookies()
        super.onDestroy()
    }

    private fun deliver(result: String?) {
        if (delivered) return
        delivered = true
        Bridge.nativeSsoResult(request, result)
    }

    private fun clearCookies() {
        CookieManager.getInstance().removeAllCookies(null)
        CookieManager.getInstance().flush()
        WebView(this).apply { clearCache(true); destroy() }
    }

    private inner class Js {
        /** Called by the page script, on a background thread. */
        @JavascriptInterface
        fun result(value: String) {
            runOnUiThread {
                // Only trust results posted from the school's own server.
                if (!isSchoolPage(web.url ?: "")) {
                    Log.w(Bridge.TAG, "SSO result from an unexpected page ignored")
                    return@runOnUiThread
                }
                Log.i(Bridge.TAG, "SSO page answered (${value.substringBefore(':')})")
                deliver(value)
                finish()
            }
        }
    }
}
