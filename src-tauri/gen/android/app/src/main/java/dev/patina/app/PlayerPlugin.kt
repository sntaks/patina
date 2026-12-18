package dev.patina.app

import android.annotation.SuppressLint
import android.app.Activity
import android.content.pm.ActivityInfo
import android.graphics.Color
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.util.Log
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.ByteArrayInputStream

private const val TAG = "PatinaPlayer"
/** Reveal anyway if the provider page's load event is held up (slow ad requests). */
private const val REVEAL_FALLBACK_MS = 6_000L

/** Rust decides; see `src-tauri/src/android.rs`. */
object PlayerNative {
  @JvmStatic external fun navigationAllowed(url: String): Boolean
  @JvmStatic external fun shouldBlock(url: String, mainFrame: Boolean, accept: String, source: String): Boolean
  @JvmStatic external fun onEvent(json: String)
  @JvmStatic external fun onReady()
}

@InvokeArg
class InsetArgs {
  var top: Double = 0.0
  var bottom: Double = 0.0
  var right: Double = 0.0
  var css_width: Double = 0.0
}

@InvokeArg
class OpenArgs {
  lateinit var url: String
  lateinit var allow: Array<String>
  lateinit var inset: InsetArgs
  lateinit var script: String
}

@InvokeArg
class BoundsArgs {
  lateinit var inset: InsetArgs
}

/**
 * The guarded player: a second WebView over the watch page, placed by the
 * insets the page reports. Navigation, sub-frame and ad-block decisions and
 * every message from the provider page go to Rust through [PlayerNative].
 */
@TauriPlugin
class PlayerPlugin(private val activity: Activity) : Plugin(activity) {
  private val ui = Handler(Looper.getMainLooper())
  private var main: WebView? = null
  private var web: WebView? = null
  private var inset = InsetArgs()
  private var revealed = false
  /** The provider page's URL, the ad blocker's source when a request has no Referer. */
  @Volatile private var pageUrl = ""
  private var custom: View? = null
  private var customCallback: WebChromeClient.CustomViewCallback? = null
  private var orientationBefore = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED

  /** Back leaves the player's fullscreen first; otherwise the watch page handles it. */
  private val exitFullscreenOnBack = object : OnBackPressedCallback(false) {
    override fun handleOnBackPressed() {
      customCallback?.onCustomViewHidden() ?: hideCustom()
    }
  }

  private val root: FrameLayout
    get() = activity.findViewById(android.R.id.content)

  override fun load(webView: WebView) {
    main = webView
    activity.runOnUiThread {
      (activity as? ComponentActivity)?.onBackPressedDispatcher?.addCallback(exitFullscreenOnBack)
      // Rotation and resizes: refit after the page's own layout pass.
      webView.addOnLayoutChangeListener { v, _, _, _, _, _, _, _, _ -> v.post { place() } }
    }
  }

  @SuppressLint("SetJavaScriptEnabled")
  @Command
  fun open(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(OpenArgs::class.java)
    } catch (e: Exception) {
      invoke.reject("bad player arguments: ${e.message}")
      return
    }
    if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT) ||
      !WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)
    ) {
      invoke.reject("This device's Android System WebView is too old for the in-app player. Update it from the Play Store.")
      return
    }
    activity.runOnUiThread {
      try {
        destroyPlayer()
        inset = args.inset
        revealed = false
        pageUrl = args.url
        val view = WebView(activity)
        configure(view, args)
        view.visibility = View.INVISIBLE
        web = view
        root.addView(view, FrameLayout.LayoutParams(0, 0))
        place()
        view.loadUrl(args.url)
        ui.postDelayed({ if (web === view) reveal(view) }, REVEAL_FALLBACK_MS)
        invoke.resolve()
      } catch (e: Exception) {
        Log.e(TAG, "open failed", e)
        destroyPlayer()
        invoke.reject("The player could not start: ${e.message}")
      }
    }
  }

  @Command
  fun bounds(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(BoundsArgs::class.java)
    } catch (e: Exception) {
      invoke.reject("bad player arguments: ${e.message}")
      return
    }
    activity.runOnUiThread {
      inset = args.inset
      place()
      invoke.resolve()
    }
  }

  @Command
  fun close(invoke: Invoke) {
    activity.runOnUiThread {
      destroyPlayer()
      invoke.resolve()
    }
  }

  override fun onPause(activity: AppCompatActivity) {
    web?.onPause()
  }

  override fun onResume(activity: AppCompatActivity) {
    web?.onResume()
  }

  @SuppressLint("SetJavaScriptEnabled")
  private fun configure(view: WebView, args: OpenArgs) {
    view.setBackgroundColor(Color.BLACK)
    view.settings.apply {
      javaScriptEnabled = true
      domStorageEnabled = true
      mediaPlaybackRequiresUserGesture = false
      // Popups reach onCreateWindow, which denies them all.
      setSupportMultipleWindows(true)
      javaScriptCanOpenWindowsAutomatically = false
    }
    CookieManager.getInstance().setAcceptThirdPartyCookies(view, true)
    WebViewCompat.addDocumentStartJavaScript(view, args.script, setOf("*"))
    // The bridge exists only in frames of the provider's own origins, and only
    // the top frame's messages are taken.
    val origins = args.allow.flatMap { listOf("https://$it", "https://*.$it") }.toSet()
    WebViewCompat.addWebMessageListener(view, "patinaBridge", origins) { _, message, _, isMainFrame, _ ->
      val data = message.data
      if (isMainFrame && data != null) PlayerNative.onEvent(data)
    }

    view.webViewClient = object : WebViewClient() {
      override fun shouldOverrideUrlLoading(v: WebView, req: WebResourceRequest): Boolean {
        val ok = PlayerNative.navigationAllowed(req.url.toString())
        if (!ok) Log.i(TAG, "navigation blocked: ${req.url.host}")
        return !ok
      }

      override fun shouldInterceptRequest(v: WebView, req: WebResourceRequest): WebResourceResponse? {
        val headers = req.requestHeaders
        val accept = headers["Accept"] ?: headers["accept"] ?: ""
        val source = headers["Referer"] ?: headers["referer"] ?: pageUrl
        return if (PlayerNative.shouldBlock(req.url.toString(), req.isForMainFrame, accept, source)) {
          WebResourceResponse("text/plain", "utf-8", 204, "No Content", emptyMap(), ByteArrayInputStream(ByteArray(0)))
        } else {
          null
        }
      }

      override fun onPageStarted(v: WebView, url: String, favicon: android.graphics.Bitmap?) {
        if (url.startsWith("https://")) pageUrl = url
      }

      override fun onPageFinished(v: WebView, url: String) {
        if (url.startsWith("https://") || url.startsWith("http://")) reveal(v)
      }
    }

    view.webChromeClient = object : WebChromeClient() {
      override fun onCreateWindow(v: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: Message): Boolean {
        Log.i(TAG, "popup denied")
        return false
      }

      override fun onShowCustomView(v: View, callback: CustomViewCallback) {
        if (custom != null) {
          callback.onCustomViewHidden()
          return
        }
        custom = v
        customCallback = callback
        orientationBefore = activity.requestedOrientation
        root.addView(v, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        WindowCompat.getInsetsController(activity.window, activity.window.decorView).apply {
          hide(WindowInsetsCompat.Type.systemBars())
          systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
        exitFullscreenOnBack.isEnabled = true
      }

      override fun onHideCustomView() {
        hideCustom()
      }
    }
  }

  private fun hideCustom() {
    val v = custom ?: return
    root.removeView(v)
    custom = null
    customCallback = null
    exitFullscreenOnBack.isEnabled = false
    activity.requestedOrientation = orientationBefore
    WindowCompat.getInsetsController(activity.window, activity.window.decorView)
      .show(WindowInsetsCompat.Type.systemBars())
  }

  private fun reveal(view: WebView) {
    if (revealed || web !== view) return
    revealed = true
    view.visibility = View.VISIBLE
    // On a TV the remote then drives the provider's controls.
    view.requestFocus()
    PlayerNative.onReady()
  }

  /** Fits the player to the main page minus the insets, converting CSS px with the page's own width. */
  private fun place() {
    val view = web ?: return
    val page = main ?: return
    val ratio = if (inset.css_width > 0) page.width / inset.css_width else activity.resources.displayMetrics.density.toDouble()
    val top = (inset.top * ratio).toInt()
    val lp = FrameLayout.LayoutParams(
      maxOf(0, page.width - (inset.right * ratio).toInt()),
      maxOf(0, page.height - top - (inset.bottom * ratio).toInt()),
    )
    lp.leftMargin = page.left
    lp.topMargin = page.top + top
    view.layoutParams = lp
  }

  private fun destroyPlayer() {
    customCallback?.onCustomViewHidden()
    hideCustom()
    val view = web ?: return
    web = null
    ui.removeCallbacksAndMessages(null)
    root.removeView(view)
    view.stopLoading()
    view.destroy()
    main?.requestFocus()
  }
}
