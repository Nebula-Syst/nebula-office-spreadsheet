package com.nebulasyst.office.spreadsheet

import android.annotation.SuppressLint
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

/**
 * La app ocupa toda la pantalla, también por debajo de las barras del sistema, y
 * muchas versiones de WebView no dicen a la página cuánto miden. Aquí se le pasan.
 */
class MainActivity : TauriActivity() {
  /** Arriba, derecha, abajo, izquierda y teclado, en píxeles de CSS. */
  @Volatile private var margins = "0,0,0,0,0"

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    if (android.os.Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
  }

  @SuppressLint("JavascriptInterface")
  override fun onWebViewCreate(webView: WebView) {
    webView.addJavascriptInterface(Screen(), "NebulaScreen")
    ViewCompat.setOnApplyWindowInsetsListener(webView) { view, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
      val density = view.resources.displayMetrics.density
      margins = listOf(bars.top, bars.right, bars.bottom, bars.left, keyboard).joinToString(",") { "${it / density}" }
      webView.evaluateJavascript("dispatchEvent(new Event('nebula-screen'))", null)
      ViewCompat.onApplyWindowInsets(view, insets)
    }
  }

  inner class Screen {
    @JavascriptInterface fun margins() = margins

    /** Los iconos de las barras contrastan con el tema de la app, no con el del sistema. */
    @JavascriptInterface fun dark(on: Boolean) = runOnUiThread {
      WindowCompat.getInsetsController(window, window.decorView).run {
        isAppearanceLightStatusBars = !on
        isAppearanceLightNavigationBars = !on
      }
    }
  }
}
