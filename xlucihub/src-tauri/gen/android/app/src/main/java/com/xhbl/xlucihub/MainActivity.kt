package com.xhbl.xlucihub

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.View
import android.webkit.*
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.webkit.WebViewCompat

class MainActivity : TauriActivity() {
  private var askedLocalNetwork = false
  private var pendingFileCallback: ValueCallback<Array<Uri?>?>? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)


    // Opaque white behind the system bars: the page never shows through them
    window.setBackgroundDrawable(ColorDrawable(Color.WHITE))

    // Toolbar and system bars are light, so keep the system icons dark
    val controller = WindowInsetsControllerCompat(window, window.decorView)
    controller.isAppearanceLightStatusBars = true
    controller.isAppearanceLightNavigationBars = true

    // Keep the WebView inside the system bars and cutouts:
    // - the top is handled by the CSS --sbh variable alone (so it does not stack with the toolbar padding)
    // - in landscape the cutout sits on a side and the navigation bar may be on the right, so both sides inset
    // - in portrait left/right are usually 0 and the layout is unchanged
    val content = findViewById<View>(android.R.id.content)
    content.setBackgroundColor(Color.WHITE)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val bars = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
      )
      // OPPO / OnePlus report only the navigation bar's inset in landscape, never the cutout side.
      // The cutout width is taken from ro.oppo.screen.heteromorphism = "x1,y1:x2,y2" (physical pixels, portrait).
      // "left == 0 means the cutout" cannot be hard-coded: rotated 180 degrees the bar moves left (left>0) and the cutout right (right==0),
      // so whichever side reports a zero inset gets the padding - no dependence on rotation, both landscape orientations are safe.
      @Suppress("DEPRECATION")
      val rotation = try { window.windowManager.defaultDisplay.rotation } catch (e: Exception) { 0 }
      val landscape = rotation == 1 || rotation == 3
      val cutout = if (landscape) oppoCutoutShortPx() else 0
      var extraLeft = 0
      var extraRight = 0
      if (cutout > 0) {
        when {
          bars.left == 0 && bars.right > 0 -> extraLeft = cutout   // bar right -> cutout left
          bars.right == 0 && bars.left > 0 -> extraRight = cutout  // bar left -> cutout right
          bars.left == 0 && bars.right == 0 -> {                   // neither side reported (gesture navigation) -> fall back to the rotation
            if (rotation == 1) extraLeft = cutout else extraRight = cutout
          }
        }
      }
      view.setPadding(bars.left + extraLeft, 0, bars.right + extraRight, bars.bottom)
      insets
    }
  }

  override fun onResume() {
    super.onResume()
    // Asked here rather than in onCreate: a request made before the window is up is dropped by the
    // platform without showing anything, which leaves the app on timeouts with no way to answer.
    // Once per run is enough; a refusal is the user's choice and is not repeated.
    if (!askedLocalNetwork) {
      askedLocalNetwork = true
      requestLocalNetworkAccess()
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)

    // Android WebView inherits the system font size, which makes every page (our UI and LuCI)
    // larger than a normal browser. Start at 100%; the in-app slider raises it explicitly via JNI.
    webView.settings.textZoom = 100

    // Tauri's generated client assumes the chooser intent always has a MIME type. LuCI's file
    // inputs carry no `accept`, so that assumption threw before a picker appeared and uploads did
    // nothing. Keep the generated client for dialogs, permissions and console messages, but wrap
    // it with a chooser that tolerates an empty accept list and answers its callback exactly once.
    val original = webView.webChromeClient
    webView.webChromeClient = object : WebChromeClient() {
      override fun onShowFileChooser(
        view: WebView,
        filePathCallback: ValueCallback<Array<Uri?>?>,
        params: FileChooserParams
      ): Boolean {
        pendingFileCallback?.onReceiveValue(null)
        pendingFileCallback = filePathCallback

        val intent = try { params.createIntent() } catch (e: Exception) { null }
        if (intent == null) {
          pendingFileCallback = null
          filePathCallback.onReceiveValue(null)
          return false
        }

        val types = LinkedHashSet<String>()
        val mime = MimeTypeMap.getSingleton()
        for (raw in params.acceptTypes ?: arrayOf<String>()) {
          val type = raw.trim()
          if (type.isEmpty()) continue
          if (type.startsWith(".")) {
            mime.getMimeTypeFromExtension(type.substring(1))?.let { types.add(it) }
          } else {
            type.split(",").map { it.trim() }.filter { it.isNotEmpty() }.forEach { types.add(it) }
          }
        }
        if (intent.type.isNullOrEmpty()) intent.type = types.firstOrNull() ?: "*/*"
        if (types.isNotEmpty()) {
          if (intent.type!!.startsWith(".")) intent.type = types.first()
          if (types.size > 1) intent.putExtra(Intent.EXTRA_MIME_TYPES, types.toTypedArray())
        }
        if (params.mode == FileChooserParams.MODE_OPEN_MULTIPLE) {
          intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }

        this@MainActivity.launchActivityForResult(intent) { result ->
          val callback = pendingFileCallback
          pendingFileCallback = null
          val data = result?.data
          val uris = if (result?.resultCode == Activity.RESULT_OK && data != null) {
            val clip = data.clipData
            if (clip != null && clip.itemCount > 0) {
              Array(clip.itemCount) { index -> clip.getItemAt(index).uri }
            } else {
              data.data?.let { arrayOf<Uri?>(it) }
            }
          } else {
            null
          }
          callback?.onReceiveValue(uris)
        }
        return true
      }

      override fun onJsAlert(view: WebView, url: String, message: String, result: JsResult): Boolean =
        original?.onJsAlert(view, url, message, result) ?: super.onJsAlert(view, url, message, result)

      override fun onJsConfirm(view: WebView, url: String, message: String, result: JsResult): Boolean =
        original?.onJsConfirm(view, url, message, result) ?: super.onJsConfirm(view, url, message, result)

      override fun onJsPrompt(
        view: WebView,
        url: String,
        message: String,
        defaultValue: String,
        result: JsPromptResult
      ): Boolean = original?.onJsPrompt(view, url, message, defaultValue, result)
        ?: super.onJsPrompt(view, url, message, defaultValue, result)

      override fun onPermissionRequest(request: PermissionRequest) {
        original?.onPermissionRequest(request) ?: super.onPermissionRequest(request)
      }

      override fun onGeolocationPermissionsShowPrompt(
        origin: String,
        callback: GeolocationPermissions.Callback
      ) {
        original?.onGeolocationPermissionsShowPrompt(origin, callback)
          ?: super.onGeolocationPermissionsShowPrompt(origin, callback)
      }

      override fun onConsoleMessage(message: ConsoleMessage): Boolean =
        original?.onConsoleMessage(message) ?: super.onConsoleMessage(message)

      override fun getDefaultVideoPoster(): Bitmap {
        val poster = original?.getDefaultVideoPoster() ?: super.getDefaultVideoPoster()
        return poster ?: Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)
      }

      override fun onShowCustomView(view: View, callback: CustomViewCallback) {
        original?.onShowCustomView(view, callback) ?: super.onShowCustomView(view, callback)
      }

      override fun onHideCustomView() {
        original?.onHideCustomView() ?: super.onHideCustomView()
      }

      override fun onReceivedTitle(view: WebView, title: String) {
        original?.onReceivedTitle(view, title) ?: super.onReceivedTitle(view, title)
      }
    }

    // In edge-to-edge mode the decorView's statusBars top inset is often 0,
    // so the real height is read from the status_bar_height resource.
    // The value is in physical pixels while CSS uses dp, so it has to be converted.
    val sbhCss = systemDimenPx("status_bar_height") / resources.displayMetrics.density

    window.decorView.post {
      val script = buildStartScript(sbhCss, buildHideScript())
      // Injected at document-start so the toolbar exists before first paint and never flickers
      WebViewCompat.addDocumentStartJavaScript(webView, script, setOf("*"))
      webView.evaluateJavascript(script, null)
      webView.postDelayed({ webView.evaluateJavascript(script, null) }, 800)
    }
  }

  /**
   * Asks for local network access where the platform gates it (Android 16 and later).
   *
   * The permission is dangerous, so declaring it in the manifest only makes the request possible:
   * without the answer every socket to a 192.168.x.x address is dropped and each card reports a
   * timeout while the phone is plainly on the same subnet. A platform that does not know the
   * permission simply returns "granted" here and nothing is shown.
   */
  private fun requestLocalNetworkAccess() {
    // 36 = Android 16, the release that started gating the local network
    if (Build.VERSION.SDK_INT < 36) return
    val granted = try {
      checkSelfPermission(LOCAL_NETWORK_PERMISSION) == PackageManager.PERMISSION_GRANTED
    } catch (e: Exception) {
      true
    }
    if (granted) return
    try {
      requestPermissions(arrayOf(LOCAL_NETWORK_PERMISSION), LOCAL_NETWORK_REQUEST)
    } catch (e: Exception) {
      // No such permission on this build: nothing to ask for
    }
  }

  private fun systemDimenPx(name: String): Int {
    val id = resources.getIdentifier(name, "dimen", "android")
    return if (id > 0) resources.getDimensionPixelSize(id) else 0
  }

  private companion object {
    const val LOCAL_NETWORK_PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
    const val LOCAL_NETWORK_REQUEST = 4711
  }

  /**
   * Reads the cutout's short side (physical pixels) from the OPPO screen property.
   * In portrait the cutout is at the top; the format is "x1,y1:x2,y2", e.g. "229,0:492,53",
   * so the short side (y2 - y1 = 53) is the width to leave free once it moves to a side in landscape.
   */
  private fun oppoCutoutShortPx(): Int {
    return try {
      val cls = Class.forName("android.os.SystemProperties")
      val get = cls.getDeclaredMethod("get", String::class.java, String::class.java)
      get.isAccessible = true
      val raw = get.invoke(null, "ro.oppo.screen.heteromorphism", "") as? String ?: return 0
      val parts = raw.split(":", ",")
      if (parts.size != 4) return 0
      val x1 = parts[0].toIntOrNull() ?: return 0
      val x2 = parts[2].toIntOrNull() ?: return 0
      val y1 = parts[1].toIntOrNull() ?: return 0
      val y2 = parts[3].toIntOrNull() ?: return 0
      // The cutout sits on the long top edge in portrait, so its height is the shorter span
      val w = kotlin.math.abs(x2 - x1)
      val h = kotlin.math.abs(y2 - y1)
      if (w < h) w else h
    } catch (e: Exception) {
      0
    }
  }

  private fun buildStartScript(sbhCss: Float, hideScript: String): String {
    val sbh = fmt(sbhCss)
    return """
      (function(){
        try{
          var sbh = $sbh;
          var root = document.documentElement;
          function setVars(){
            if (!root) return;
            root.style.setProperty('--sbh', sbh + 'px');
          }
          setVars();
          document.addEventListener('DOMContentLoaded', setVars, {once:true});
        }catch(e){}
      })();
      ${buildLuciToolbarScript(sbhCss)}
      $hideScript
    """.trimIndent()
  }

  /** dp -> a string ready to embed in a JS CSS value, one decimal place */
  private fun fmt(value: Float): String = String.format(java.util.Locale.US, "%.1f", value)

  /**
   * Toolbar for a device page (LuCI): back / home on the left, device name, refresh on the right.
   * The toolbar background covers the status bar and the page content shifts down.
   * Device name and home URL come from sessionStorage (written by Rust when a device opens),
   * so the title stays correct after internal navigation and Home always points at the list.
   */
  private fun buildLuciToolbarScript(sbhCss: Float): String {
    val sbh = fmt(sbhCss)
    return """
    (function () {
      if (window.top !== window.self) return;
      var h = location.hostname || '';
      if (h === '' || h === 'localhost' || h === 'tauri.localhost') return;

      var BAR = 48;
      var TOP = $sbh;
      var total = BAR + TOP;

      function storedName(){
        try { return sessionStorage.getItem('__xlh_dev') || ''; } catch (e) { return ''; }
      }

      function install() {
        try {
          var root = document.documentElement;
          if (!root) return;
          if (document.getElementById('__xlh_nav')) return;

          var host = document.createElement('div');
          host.id = '__xlh_nav';
          host.setAttribute('style', 'all:initial;position:fixed;top:0;left:0;width:0;height:0;z-index:2147483647;');
          var sr = host.attachShadow ? host.attachShadow({ mode: 'open' }) : null;
          if (!sr) return;

          var style = document.createElement('style');
          style.textContent =
            '.bar{position:fixed;top:0;left:0;right:0;box-sizing:border-box;height:' + total + 'px;' +
            'padding:' + TOP + 'px 8px 0;display:flex;align-items:center;justify-content:space-between;' +
            'background:#fff;border-bottom:1px solid #e5e8f0;box-shadow:0 1px 2px rgba(15,23,42,.05);' +
            "font-family:system-ui,-apple-system,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif}" +
            ".grp{display:flex;align-items:center;gap:4px;flex:0 0 auto;z-index:1}" +
            '.btn{flex:0 0 36px;width:36px;height:36px;display:grid;place-items:center;border:0;' +
            'background:transparent;color:#334155;border-radius:10px;padding:0;cursor:pointer;' +
            '-webkit-tap-highlight-color:transparent}' +
            '.btn:active{background:#f1f5f9}' +
            '.btn svg{width:20px;height:20px;display:block}' +
            // The title is centred with symmetric padding and long names ellipsise before the buttons.
            // Narrow screens cannot fit the URL, so phones show the name only (the desktop has name + URL on two lines)
            '.ttl{position:absolute;left:0;right:0;top:' + TOP + 'px;height:' + BAR + 'px;' +
            'line-height:' + BAR + 'px;box-sizing:border-box;padding:0 96px;text-align:center;' +
            'font-size:15px;font-weight:700;letter-spacing:-0.01em;color:#1f2937;' +
            'white-space:nowrap;overflow:hidden;text-overflow:ellipsis;pointer-events:none;z-index:0}';

          var bar = document.createElement('div');
          bar.className = 'bar';
          bar.innerHTML =
            '<div class="grp">' +
              '<button class="btn" id="bk" aria-label="返回">' +
                '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
                'stroke-linecap="round" stroke-linejoin="round"><path d="M15 18l-6-6 6-6"/></svg>' +
              '</button>' +
              '<button class="btn" id="hm" aria-label="返回设备列表">' +
                '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
                'stroke-linecap="round" stroke-linejoin="round">' +
                '<path d="M3 10.2 12 3l9 7.2"/><path d="M5.5 9v11.2h13V9"/></svg>' +
              '</button>' +
            '</div>' +
            '<div class="ttl" id="ttl"></div>' +
            '<div class="grp">' +
              '<button class="btn" id="rf" aria-label="刷新">' +
                '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
                'stroke-linecap="round" stroke-linejoin="round">' +
                '<path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/>' +
                '</svg>' +
              '</button>' +
            '</div>';

          sr.appendChild(style);
          sr.appendChild(bar);
          (document.body || root).appendChild(host);

          var ttl = sr.getElementById('ttl');
          if (ttl) ttl.textContent = storedName();
          window.__xlhSetTitle = function (n) {
            if (ttl) ttl.textContent = n || '';
          };

          var bk = sr.getElementById('bk');
          if (bk) bk.addEventListener('click', function (e) {
            e.preventDefault();
            try { history.back(); } catch (err) {}
          });

          // Home: return to the device list.
          // Going back in history is preferred (the list page is just the previous entry and is not reloaded);
          // if that does not land on the app page, navigate to the URL Rust passed in.
          var hm = sr.getElementById('hm');
          if (hm) hm.addEventListener('click', function (e) {
            e.preventDefault();
            var home = '';
            try { home = sessionStorage.getItem('__xlh_home') || ''; } catch (err) {}
            if (!home) home = 'http://tauri.localhost/';

            var steps = 0;
            try { steps = history.length - 1; } catch (err) {}
            if (steps > 0) {
              try { history.go(-steps); } catch (err) {}
            }
            setTimeout(function () {
              var cur = '';
              try { cur = location.hostname || ''; } catch (err) {}
              if (cur && cur !== 'localhost' && cur !== 'tauri.localhost') {
                try { location.href = home; } catch (err) {}
              }
            }, 350);
          });

          var rf = sr.getElementById('rf');
          if (rf) rf.addEventListener('click', function (e) {
            e.preventDefault();
            try { location.reload(); } catch (err) {}
          });

          var push = document.createElement('style');
          push.id = '__xlh_push';
          push.textContent =
            'html{padding-top:' + total + 'px !important;box-sizing:border-box !important}' +
            'body{padding-bottom:0 !important}' +
            'header,nav,.navbar,.mainmenu,#mainmenu{top:' + total + 'px !important}' +
            // LuCI anchors its modal overlay at top:0 with only a small margin, so dialogs
            // (including the file picker dialog) hide behind our fixed toolbar. Push only
            // the overlay content down; the dark backdrop still covers the whole viewport.
            '#modal_overlay{padding-top:' + total + 'px !important;box-sizing:border-box !important}';
          (document.head || root).appendChild(push);
        } catch (e) {}
      }

      install();
      if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', install, { once: true });
      }
      setTimeout(install, 400);
    })();
  """.trimIndent()
  }

  /**
   * Login overlay: covers the LuCI login page at document-start with a white spinner screen,
   * so LuCI's own login form is never shown. Shares one protocol with the Rust login script:
   * - __xlh_after_login is set (reload after a successful login) -> skip the overlay
   * - the login script sets __xlhAutoActive=true -> the overlay stays until login finishes
   * - nobody takes over within 2 seconds (manual login) -> drop the overlay so the user can type
   * - hard fallback at 10 seconds so the screen never stays blank
   */
  private fun buildHideScript(): String = """
    (function(){
      try{
        if (window.top !== window.self) return;
        var host = location.hostname || '';
        if (host === '' || host === 'localhost' || host === 'tauri.localhost') return;
        var path = (location.pathname || '').replace(/\/+$/,'/');
        if (path !== '/cgi-bin/luci/' && path !== '/cgi-bin/luci') return;

        var marker = null;
        try { marker = sessionStorage.getItem('__xlh_after_login'); } catch(e){}
        if (marker) {
          try { sessionStorage.removeItem('__xlh_after_login'); } catch(e){}
          return;
        }
        if (document.getElementById('__xlh_overlay')) return;
        var root = document.documentElement;
        if (!root) return;

        var hostEl = document.createElement('div');
        hostEl.id = '__xlh_overlay';
        hostEl.setAttribute('style','all:initial;position:fixed;left:0;top:0;width:0;height:0;z-index:2147483647;');
        var sr = hostEl.attachShadow ? hostEl.attachShadow({mode:'open'}) : null;
        if (!sr) return;
        var st = document.createElement('style');
        st.textContent =
          '.ov{position:fixed;inset:0;background:#fff;display:flex;flex-direction:column;' +
          'align-items:center;justify-content:center;gap:16px;font-family:system-ui,-apple-system,sans-serif}' +
          '.sp{width:36px;height:36px;box-sizing:border-box;border:3px solid #e2e8f0;' +
          'border-top-color:#2563eb;border-radius:50%;animation:xlhspin .8s linear infinite}' +
          '@keyframes xlhspin{to{transform:rotate(360deg)}}' +
          '.tx{font-size:13px;color:#94a3b8}';
        var ov = document.createElement('div');
        ov.className = 'ov';
        ov.innerHTML = '<div class="sp"></div><div class="tx">正在登录…</div>';
        sr.appendChild(st);
        sr.appendChild(ov);
        (document.body || root).appendChild(hostEl);

        window.__xlhHideOverlay = function(){
          try { if (hostEl && hostEl.parentNode) hostEl.parentNode.removeChild(hostEl); } catch(e){}
        };
        // Compatible with the older visibility-based hiding
        window.__xlhShow = window.__xlhHideOverlay;

        var waited = 0;
        var timer = setInterval(function(){
          waited += 200;
          if (window.__xlhAutoActive) { clearInterval(timer); return; }
          if (waited >= 2000) { clearInterval(timer); window.__xlhHideOverlay(); }
        }, 200);
        setTimeout(function(){ window.__xlhHideOverlay(); }, 10000);
      }catch(e){}
    })();
  """.trimIndent()
}
