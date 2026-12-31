#!/usr/bin/env python3
"""Configura il progetto Tauri Android generato prima della compilazione APK:
1. Installa le Adaptive Icons Android con safe zone 62% e sfondo #F9F9F7.
2. Aggiunge permessi LAN + runtime Android 13+ e intent-filter ACTION_SEND /
   ACTION_SEND_MULTIPLE / ACTION_VIEW in AndroidManifest.xml.
3. Scrive MainActivity.kt con Edge-to-Edge safe area, permessi runtime e
   ricezione sicura dei file condivisi (content:// -> shared-inbox).
"""

from pathlib import Path
import re
import shutil
import textwrap
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parent.parent
TAURI_DIR = ROOT / "apps" / "keyplate-ui" / "src-tauri"
ANDROID_MAIN = TAURI_DIR / "gen" / "android" / "app" / "src" / "main"
ICONS_ANDROID = TAURI_DIR / "icons" / "android"

ANDROID_NS = "http://schemas.android.com/apk/res/android"
ET.register_namespace("android", ANDROID_NS)


def a(name: str) -> str:
    return f"{{{ANDROID_NS}}}{name}"


def patch_adaptive_icons() -> None:
    res_dir = ANDROID_MAIN / "res"
    if not ICONS_ANDROID.exists():
        raise FileNotFoundError(f"Cartella icone Android non trovata: {ICONS_ANDROID}")

    for mipmap_src in ICONS_ANDROID.glob("mipmap-*"):
        dst = res_dir / mipmap_src.name
        dst.mkdir(parents=True, exist_ok=True)
        for png in mipmap_src.glob("*.png"):
            shutil.copy2(png, dst / png.name)

    values_dir = res_dir / "values"
    values_dir.mkdir(parents=True, exist_ok=True)
    bg_xml = values_dir / "ic_launcher_background.xml"
    bg_xml.write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        "<resources>\n"
        '    <color name="ic_launcher_background">#F9F9F7</color>\n'
        "</resources>\n",
        encoding="utf-8",
    )

    anydpi = res_dir / "mipmap-anydpi-v26"
    anydpi.mkdir(parents=True, exist_ok=True)
    adaptive_xml = (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        '    <background android:drawable="@color/ic_launcher_background" />\n'
        '    <foreground android:drawable="@mipmap/ic_launcher_foreground" />\n'
        "</adaptive-icon>\n"
    )
    (anydpi / "ic_launcher.xml").write_text(adaptive_xml, encoding="utf-8")
    (anydpi / "ic_launcher_round.xml").write_text(adaptive_xml, encoding="utf-8")
    print("[android-patch] Adaptive icons applicate con safe zone.")


def add_intent_filter(activity: ET.Element, action_name: str, mimes: list[str], extra_categories: list[str] | None = None) -> None:
    for flt in activity.findall("intent-filter"):
        actions = {el.attrib.get(a("name")) for el in flt.findall("action")}
        if action_name in actions:
            return
    flt = ET.SubElement(activity, "intent-filter")
    ET.SubElement(flt, "action", {a("name"): action_name})
    ET.SubElement(flt, "category", {a("name"): "android.intent.category.DEFAULT"})
    for cat in (extra_categories or []):
        ET.SubElement(flt, "category", {a("name"): cat})
    for mime in mimes:
        ET.SubElement(flt, "data", {a("mimeType"): mime})


def patch_manifest() -> None:
    manifest_path = ANDROID_MAIN / "AndroidManifest.xml"
    tree = ET.parse(manifest_path)
    root = tree.getroot()

    existing_perms = {
        el.attrib.get(a("name")): el for el in root.findall("uses-permission")
    }

    required_perms = [
        ("android.permission.INTERNET", {}),
        ("android.permission.ACCESS_NETWORK_STATE", {}),
        ("android.permission.ACCESS_WIFI_STATE", {}),
        ("android.permission.CHANGE_WIFI_MULTICAST_STATE", {}),
        ("android.permission.POST_NOTIFICATIONS", {}),
        (
            "android.permission.NEARBY_WIFI_DEVICES",
            {a("usesPermissionFlags"): "neverForLocation"},
        ),
    ]
    for perm_name, extra_attrs in required_perms:
        if perm_name not in existing_perms:
            attrs = {a("name"): perm_name, **extra_attrs}
            root.insert(0, ET.Element("uses-permission", attrs))

    app = root.find("application")
    if app is not None:
        app.set(a("usesCleartextTraffic"), "true")
        for act in app.findall("activity"):
            act_name = act.attrib.get(a("name"), "")
            if act_name.endswith("MainActivity"):
                act.set(a("launchMode"), "singleTask")
                supported_mimes = ["application/pdf", "image/*"]
                add_intent_filter(act, "android.intent.action.SEND", supported_mimes)
                add_intent_filter(act, "android.intent.action.SEND_MULTIPLE", supported_mimes)
                add_intent_filter(
                    act,
                    "android.intent.action.VIEW",
                    supported_mimes,
                    extra_categories=["android.intent.category.BROWSABLE"],
                )
                break

    tree.write(manifest_path, encoding="utf-8", xml_declaration=True)
    print("[android-patch] AndroidManifest.xml aggiornato (permessi + share intents).")


def patch_main_activity() -> None:
    java_dir = ANDROID_MAIN / "java"
    matches = list(java_dir.rglob("MainActivity.kt"))
    if not matches:
        raise FileNotFoundError(f"MainActivity.kt non trovato in {java_dir}")

    p = matches[0]
    text = p.read_text(encoding="utf-8")
    m = re.search(r"^\s*package\s+([^\s;]+)", text, re.MULTILINE)
    pkg = m.group(1) if m else "dev.keyplate.studio"

    code = textwrap.dedent(f"""\
        package {pkg}

        import android.Manifest
        import android.content.Intent
        import android.content.pm.PackageManager
        import android.graphics.Color
        import android.net.Uri
        import android.os.Build
        import android.os.Bundle
        import android.provider.OpenableColumns
        import android.view.View
        import android.view.ViewGroup
        import android.webkit.WebView
        import androidx.core.app.ActivityCompat
        import androidx.core.content.ContextCompat
        import androidx.core.view.ViewCompat
        import androidx.core.view.WindowInsetsCompat
        import org.json.JSONArray
        import java.io.File
        import java.io.FileOutputStream

        class MainActivity : TauriActivity() {{
          companion object {{
            private const val PERM_REQ_CODE = 4201
            private const val PREFS_NAME = "keyplate_native_prefs"
            private const val KEY_PERMS_ASKED = "runtime_perms_requested_v1"
          }}

          override fun onCreate(savedInstanceState: Bundle?) {{
            super.onCreate(savedInstanceState)

            val contentView = findViewById<View>(android.R.id.content)
            contentView.setBackgroundColor(Color.parseColor("#131417"))
            ViewCompat.setOnApplyWindowInsetsListener(contentView) {{ view, insets ->
              val bars = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or
                  WindowInsetsCompat.Type.displayCutout() or
                  WindowInsetsCompat.Type.ime()
              )
              view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
              insets
            }}
            ViewCompat.requestApplyInsets(contentView)

            requestRuntimePermissionsIfNeeded()
            handleIncomingIntent(intent, notifyWebView = false)
          }}

          override fun onNewIntent(intent: Intent) {{
            super.onNewIntent(intent)
            setIntent(intent)
            handleIncomingIntent(intent, notifyWebView = true)
          }}

          private fun requestRuntimePermissionsIfNeeded() {{
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
            val prefs = getSharedPreferences(PREFS_NAME, MODE_PRIVATE)
            if (prefs.getBoolean(KEY_PERMS_ASKED, false)) return

            val toAsk = mutableListOf<String>()
            val candidates = arrayOf(
              Manifest.permission.POST_NOTIFICATIONS,
              Manifest.permission.NEARBY_WIFI_DEVICES
            )
            for (perm in candidates) {{
              if (ContextCompat.checkSelfPermission(this, perm) != PackageManager.PERMISSION_GRANTED) {{
                toAsk.add(perm)
              }}
            }}
            prefs.edit().putBoolean(KEY_PERMS_ASKED, true).apply()
            if (toAsk.isNotEmpty()) {{
              ActivityCompat.requestPermissions(this, toAsk.toTypedArray(), PERM_REQ_CODE)
            }}
          }}

          private fun handleIncomingIntent(intent: Intent?, notifyWebView: Boolean) {{
            if (intent == null) return
            val uris = extractSharedUris(intent)
            if (uris.isEmpty()) return

            val copied = mutableListOf<String>()
            for (uri in uris) {{
              copyUriToInbox(uri)?.let {{ copied.add(it) }}
            }}
            if (copied.isEmpty()) return

            appendPendingSharedFiles(copied)
            if (notifyWebView) {{
              notifyWebViewSharedInbox()
            }}
          }}

          @Suppress("DEPRECATION")
          private fun extractSharedUris(intent: Intent): List<Uri> {{
            val out = LinkedHashSet<Uri>()
            when (intent.action) {{
              Intent.ACTION_SEND -> {{
                val single = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {{
                  intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                }} else {{
                  intent.getParcelableExtra(Intent.EXTRA_STREAM)
                }}
                if (single != null) out.add(single)
              }}
              Intent.ACTION_SEND_MULTIPLE -> {{
                val list = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {{
                  intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                }} else {{
                  intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
                }}
                if (list != null) out.addAll(list)
              }}
              Intent.ACTION_VIEW -> {{
                intent.data?.let {{ out.add(it) }}
              }}
            }}

            if (out.isEmpty()) {{
              val clip = intent.clipData
              if (clip != null) {{
                for (i in 0 until clip.itemCount) {{
                  clip.getItemAt(i)?.uri?.let {{ out.add(it) }}
                }}
              }}
            }}
            return out.toList()
          }}

          private fun resolveDisplayName(uri: Uri): String {{
            var raw: String? = null
            try {{
              contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {{ c ->
                if (c.moveToFirst()) {{
                  val idx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                  if (idx >= 0) raw = c.getString(idx)
                }}
              }}
            }} catch (_: Exception) {{}}

            if (raw.isNullOrBlank()) {{
              raw = uri.lastPathSegment
            }}
            val clean = (raw ?: "shared_document")
              .substringAfterLast('/')
              .substringAfterLast(':')
              .replace(Regex("[^A-Za-z0-9._ -]"), "_")
              .trim()
              .trim('.')

            val hasExt = clean.contains('.') && clean.substringAfterLast('.').length in 2..5
            if (hasExt) return clean

            val mime = contentResolver.getType(uri)?.lowercase() ?: ""
            val ext = when {{
              mime.contains("pdf") -> "pdf"
              mime.contains("png") -> "png"
              mime.contains("webp") -> "webp"
              mime.contains("tiff") -> "tif"
              mime.contains("bmp") -> "bmp"
              mime.contains("jpeg") || mime.contains("jpg") -> "jpg"
              else -> "pdf"
            }}
            val base = if (clean.isEmpty()) "shared_document" else clean
            return "$base.$ext"
          }}

          private fun copyUriToInbox(uri: Uri): String? {{
            return try {{
              val inboxDir = File(filesDir, "shared-inbox")
              if (!inboxDir.exists()) inboxDir.mkdirs()

              val name = resolveDisplayName(uri)
              val dest = File(inboxDir, "${{System.currentTimeMillis()}}_$name")
              contentResolver.openInputStream(uri)?.use {{ input ->
                FileOutputStream(dest).use {{ output ->
                  input.copyTo(output)
                }}
              }} ?: return null
              dest.absolutePath
            }} catch (_: Exception) {{
              null
            }}
          }}

          private fun appendPendingSharedFiles(paths: List<String>) {{
            val queueFile = File(filesDir, "pending-shared-files.json")
            val merged = LinkedHashSet<String>()
            try {{
              if (queueFile.exists()) {{
                val existing = JSONArray(queueFile.readText(Charsets.UTF_8))
                for (i in 0 until existing.length()) {{
                  val item = existing.optString(i)
                  if (item.isNotBlank()) merged.add(item)
                }}
              }}
            }} catch (_: Exception) {{}}

            merged.addAll(paths)
            val arr = JSONArray()
            for (p in merged) arr.put(p)
            val tmp = File(filesDir, "pending-shared-files.json.tmp")
            tmp.writeText(arr.toString(), Charsets.UTF_8)
            tmp.renameTo(queueFile)
          }}

          private fun findWebView(view: View?): WebView? {{
            if (view == null) return null
            if (view is WebView) return view
            if (view is ViewGroup) {{
              for (i in 0 until view.childCount) {{
                val found = findWebView(view.getChildAt(i))
                if (found != null) return found
              }}
            }}
            return null
          }}

          private fun notifyWebViewSharedInbox() {{
            val root = findViewById<View>(android.R.id.content)
            val wv = findWebView(root) ?: return
            wv.post {{
              wv.evaluateJavascript(
                "window.dispatchEvent(new CustomEvent('keyplate-shared-inbox'));",
                null
              )
            }}
          }}
        }}
    """)
    p.write_text(code, encoding="utf-8")
    print(f"[android-patch] MainActivity.kt aggiornato ({pkg}).")


if __name__ == "__main__":
    patch_adaptive_icons()
    patch_manifest()
    patch_main_activity()