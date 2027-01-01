#!/usr/bin/env python3
"""Configura il progetto Tauri Android generato prima della compilazione APK:
1. Installa le Adaptive Icons Android con safe zone 62% e sfondo #F9F9F7.
2. Configura AndroidManifest.xml: permessi LAN/notifiche/install, FileProvider,
   ciclo di vita singleTop + alwaysRetainTaskState + configChanges completi,
   intent-filter ACTION_SEND / ACTION_SEND_MULTIPLE / ACTION_VIEW (PDF, immagini, octet-stream).
3. Scrive MainActivity.kt con bridge nativo `@JavascriptInterface` (`window.KeyplateAndroid`):
   - Zero FileObserver e zero Process.killProcess()
   - Permessi runtime puliti su richiesta e canale notifiche IMPORTANCE_HIGH ("default")
   - Condivisione file asincrona (background thread + coda thread-safe + fallback disco)
   - Downloader APK con verifica SHA-256 e controllo `canRequestPackageInstalls()` + auto-resume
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

    xml_dir = res_dir / "xml"
    xml_dir.mkdir(parents=True, exist_ok=True)
    (xml_dir / "keyplate_file_paths.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        "<paths>\n"
        '    <files-path name="updates" path="updates/" />\n'
        '    <files-path name="files" path="." />\n'
        '    <cache-path name="cache" path="." />\n'
        "</paths>\n",
        encoding="utf-8",
    )
    print("[android-patch] Adaptive icons e FileProvider paths applicati.")


def upsert_intent_filter(
    activity: ET.Element,
    action_name: str,
    mimes: list[str],
    extra_categories: list[str] | None = None,
) -> None:
    for flt in list(activity.findall("intent-filter")):
        actions = {el.attrib.get(a("name")) for el in flt.findall("action")}
        if action_name in actions:
            activity.remove(flt)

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
        ("android.permission.REQUEST_INSTALL_PACKAGES", {}),
        (
            "android.permission.NEARBY_WIFI_DEVICES",
            {a("usesPermissionFlags"): "neverForLocation"},
        ),
        ("android.permission.ACCESS_LOCAL_NETWORK", {}),
    ]
    for perm_name, extra_attrs in required_perms:
        if perm_name not in existing_perms:
            attrs = {a("name"): perm_name, **extra_attrs}
            root.insert(0, ET.Element("uses-permission", attrs))

    app = root.find("application")
    if app is not None:
        app.set(a("usesCleartextTraffic"), "true")

        has_provider = any(
            el.attrib.get(a("authorities")) in ("${applicationId}.fileprovider", "dev.keyplate.studio.fileprovider")
            for el in app.findall("provider")
        )
        if not has_provider:
            prov = ET.SubElement(
                app,
                "provider",
                {
                    a("name"): "androidx.core.content.FileProvider",
                    a("authorities"): "${applicationId}.fileprovider",
                    a("exported"): "false",
                    a("grantUriPermissions"): "true",
                },
            )
            ET.SubElement(
                prov,
                "meta-data",
                {
                    a("name"): "android.support.FILE_PROVIDER_PATHS",
                    a("resource"): "@xml/keyplate_file_paths",
                },
            )

        for act in app.findall("activity"):
            act_name = act.attrib.get(a("name"), "")
            if act_name.endswith("MainActivity"):
                # singleTop + alwaysRetainTaskState + configChanges completi:
                # evita riavvii a freddo al ritorno dalla Home o dal cambio app.
                act.set(a("launchMode"), "singleTop")
                act.set(a("alwaysRetainTaskState"), "true")
                act.set(
                    a("configChanges"),
                    "orientation|keyboardHidden|keyboard|screenSize|locale|smallestScreenSize|screenLayout|uiMode|density|fontScale|navigation",
                )
                supported_mimes = ["application/pdf", "image/*", "application/octet-stream"]
                upsert_intent_filter(act, "android.intent.action.SEND", supported_mimes)
                upsert_intent_filter(act, "android.intent.action.SEND_MULTIPLE", supported_mimes)
                upsert_intent_filter(
                    act,
                    "android.intent.action.VIEW",
                    ["application/pdf", "image/*"],
                    extra_categories=["android.intent.category.BROWSABLE"],
                )
                break

    tree.write(manifest_path, encoding="utf-8", xml_declaration=True)
    print("[android-patch] AndroidManifest.xml aggiornato (singleTop, lifecycle, FileProvider, share intents).")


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
        import android.app.NotificationChannel
        import android.app.NotificationManager
        import android.content.Intent
        import android.content.pm.PackageManager
        import android.graphics.Color
        import android.net.Uri
        import android.os.Build
        import android.os.Bundle
        import android.provider.OpenableColumns
        import android.provider.Settings
        import android.view.View
        import android.view.ViewGroup
        import android.webkit.JavascriptInterface
        import android.webkit.WebView
        import androidx.core.app.ActivityCompat
        import androidx.core.content.ContextCompat
        import androidx.core.content.FileProvider
        import androidx.core.view.ViewCompat
        import androidx.core.view.WindowInsetsCompat
        import org.json.JSONArray
        import org.json.JSONObject
        import java.io.File
        import java.io.FileOutputStream
        import java.net.HttpURLConnection
        import java.net.URL
        import java.security.MessageDigest
        import java.util.concurrent.Executors
        import java.util.concurrent.atomic.AtomicBoolean

        class MainActivity : TauriActivity() {{
          companion object {{
            private const val PERM_REQ_CODE = 4201
            private const val PREFS_NAME = "keyplate_native_prefs"
            private const val KEY_PERMS_PROMPTED = "runtime_perms_prompted_v4"
            private const val SHARED_QUEUE_FILE = "pending-shared-files.json"
            private const val PERM_ACCESS_LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"
          }}

          private val ioExecutor = Executors.newSingleThreadExecutor()
          private val updateBusy = AtomicBoolean(false)
          private val sharedLock = Any()
          private val pendingShared = LinkedHashSet<String>()

          @Volatile
          private var activeWebView: WebView? = null
          @Volatile
          private var pendingInstallApk: File? = null

          private var hadNotifPerm = false
          private var hadLocalNetPerm = false
          private var hadInstallPerm = false

          override fun onCreate(savedInstanceState: Bundle?) {{
            super.onCreate(savedInstanceState)

            ensureNotificationChannel()
            hadNotifPerm = hasNotificationPermission()
            hadLocalNetPerm = hasLocalNetworkPermission()
            hadInstallPerm = canInstallPackages()
            loadPersistedSharedFiles()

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

            handleIncomingIntent(intent, notifyWebView = false)
            window.decorView.postDelayed({{ requestInitialPermissionsOnce() }}, 900L)
          }}

          override fun onWebViewCreate(webView: WebView) {{
            super.onWebViewCreate(webView)
            activeWebView = webView
            webView.addJavascriptInterface(KeyplateAndroidBridge(), "KeyplateAndroid")
          }}

          override fun onResume() {{
            super.onResume()

            val nowNotif = hasNotificationPermission()
            val nowLocalNet = hasLocalNetworkPermission()
            val nowInstall = canInstallPackages()
            if (nowNotif != hadNotifPerm || nowLocalNet != hadLocalNetPerm || nowInstall != hadInstallPerm) {{
              hadNotifPerm = nowNotif
              hadLocalNetPerm = nowLocalNet
              hadInstallPerm = nowInstall
              if (nowNotif) ensureNotificationChannel()
              dispatchWebViewEvent("keyplate-permissions-updated", buildPermissionsJson().toString())
            }}

            // Se l'utente rientra dalle Impostazioni dopo aver abilitato "Installa app sconosciute",
            // riprende automaticamente l'installazione dell'APK gia' scaricato e verificato.
            val apkToResume = pendingInstallApk
            if (apkToResume != null && nowInstall && apkToResume.isFile) {{
              pendingInstallApk = null
              emitUpdateProgress(apkToResume.length(), apkToResume.length(), 100, "installing", null)
              launchApkInstaller(apkToResume)
            }}
          }}

          override fun onDestroy() {{
            activeWebView = null
            ioExecutor.shutdown()
            super.onDestroy()
          }}

          override fun onNewIntent(intent: Intent) {{
            super.onNewIntent(intent)
            setIntent(intent)
            handleIncomingIntent(intent, notifyWebView = true)
          }}

          override fun onRequestPermissionsResult(
            requestCode: Int,
            permissions: Array<out String>,
            grantResults: IntArray
          ) {{
            super.onRequestPermissionsResult(requestCode, permissions, grantResults)
            if (requestCode != PERM_REQ_CODE) return

            val prefs = getSharedPreferences(PREFS_NAME, MODE_PRIVATE)
            prefs.edit().putBoolean(KEY_PERMS_PROMPTED, true).apply()

            hadNotifPerm = hasNotificationPermission()
            hadLocalNetPerm = hasLocalNetworkPermission()
            if (hadNotifPerm) {{
              ensureNotificationChannel()
            }}
            dispatchWebViewEvent("keyplate-permissions-updated", buildPermissionsJson().toString())
          }}

          private fun hasPerm(perm: String): Boolean =
            ContextCompat.checkSelfPermission(this, perm) == PackageManager.PERMISSION_GRANTED

          private fun hasNotificationPermission(): Boolean =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {{
              hasPerm(Manifest.permission.POST_NOTIFICATIONS)
            }} else {{
              true
            }}

          private fun hasLocalNetworkPermission(): Boolean {{
            if (Build.VERSION.SDK_INT >= 36) {{
              return hasPerm(PERM_ACCESS_LOCAL_NETWORK) || hasPerm(Manifest.permission.NEARBY_WIFI_DEVICES)
            }}
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {{
              return hasPerm(Manifest.permission.NEARBY_WIFI_DEVICES)
            }}
            return true
          }}

          private fun canInstallPackages(): Boolean =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {{
              packageManager.canRequestPackageInstalls()
            }} else {{
              true
            }}

          private fun buildPermissionsJson(): JSONObject {{
            return JSONObject().apply {{
              put("postNotifications", hasNotificationPermission())
              put("localNetwork", hasLocalNetworkPermission())
              put(
                "nearbyWifi",
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {{
                  hasPerm(Manifest.permission.NEARBY_WIFI_DEVICES)
                }} else {{
                  true
                }}
              )
              put("canInstallPackages", canInstallPackages())
              put("sdkInt", Build.VERSION.SDK_INT)
            }}
          }}

          private fun ensureNotificationChannel() {{
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
            val nm = getSystemService(NotificationManager::class.java) ?: return
            val ch = NotificationChannel(
              "default",
              "Keyplate Studio",
              NotificationManager.IMPORTANCE_HIGH
            ).apply {{
              description = "Stampe, avvisi stampante SNMP e aggiornamenti Keyplate"
              enableVibration(true)
            }}
            nm.createNotificationChannel(ch)
          }}

          private fun collectMissingRuntimePermissions(): Array<String> {{
            val toAsk = mutableListOf<String>()
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {{
              if (!hasPerm(Manifest.permission.POST_NOTIFICATIONS)) {{
                toAsk.add(Manifest.permission.POST_NOTIFICATIONS)
              }}
              if (!hasPerm(Manifest.permission.NEARBY_WIFI_DEVICES)) {{
                toAsk.add(Manifest.permission.NEARBY_WIFI_DEVICES)
              }}
            }}
            if (Build.VERSION.SDK_INT >= 36 && !hasPerm(PERM_ACCESS_LOCAL_NETWORK)) {{
              toAsk.add(PERM_ACCESS_LOCAL_NETWORK)
            }}
            return toAsk.toTypedArray()
          }}

          private fun requestInitialPermissionsOnce() {{
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
            val prefs = getSharedPreferences(PREFS_NAME, MODE_PRIVATE)
            if (prefs.getBoolean(KEY_PERMS_PROMPTED, false)) return
            val missing = collectMissingRuntimePermissions()
            prefs.edit().putBoolean(KEY_PERMS_PROMPTED, true).apply()
            if (missing.isNotEmpty()) {{
              ActivityCompat.requestPermissions(this, missing, PERM_REQ_CODE)
            }}
          }}

          private fun openInstallUnknownAppsSettings() {{
            runOnUiThread {{
              try {{
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {{
                  val intent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:$packageName")
                  )
                  startActivity(intent)
                }}
              }} catch (_: Exception) {{
                openAppDetailsSettings()
              }}
            }}
          }}

          private fun openAppDetailsSettings() {{
            runOnUiThread {{
              try {{
                val intent = Intent(
                  Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                  Uri.parse("package:$packageName")
                )
                startActivity(intent)
              }} catch (_: Exception) {{}}
            }}
          }}

          private fun startApkUpdateInternal(
            downloadUrl: String,
            rawFileName: String,
            expectedTotal: Long,
            expectedSha256: String
          ): JSONObject {{
            val cleanUrl = downloadUrl.trim()
            if (!cleanUrl.startsWith("https://") && !cleanUrl.startsWith("http://")) {{
              return JSONObject().apply {{
                put("started", false)
                put("error", "URL aggiornamento non valido")
              }}
            }}
            if (!updateBusy.compareAndSet(false, true)) {{
              return JSONObject().apply {{
                put("started", false)
                put("error", "Download aggiornamento gia' in corso")
              }}
            }}

            val safeName = rawFileName
              .substringAfterLast('/')
              .substringAfterLast('\\\\')
              .replace(Regex("[^A-Za-z0-9._-]"), "_")
              .ifBlank {{ "Keyplate-android-arm64.apk" }}
            val cleanSha = expectedSha256.trim().removePrefix("sha256:").lowercase()

            ioExecutor.execute {{
              try {{
                val updatesDir = File(filesDir, "updates")
                if (!updatesDir.exists()) updatesDir.mkdirs()
                val apkFile = File(updatesDir, safeName)
                val tmpFile = File(updatesDir, "$safeName.part")
                if (tmpFile.exists()) tmpFile.delete()

                emitUpdateProgress(0L, expectedTotal, 0, "downloading", null)
                val conn = openFollowingRedirects(cleanUrl)
                val contentLen = conn.contentLengthLong.takeIf {{ it > 0 }} ?: expectedTotal
                var downloaded = 0L
                var lastEmit = 0L
                val sha = MessageDigest.getInstance("SHA-256")

                conn.inputStream.use {{ input ->
                  FileOutputStream(tmpFile).use {{ output ->
                    val buf = ByteArray(32768)
                    while (true) {{
                      val n = input.read(buf)
                      if (n <= 0) break
                      output.write(buf, 0, n)
                      sha.update(buf, 0, n)
                      downloaded += n
                      val now = System.currentTimeMillis()
                      if (now - lastEmit >= 160L) {{
                        lastEmit = now
                        val pct = if (contentLen > 0) ((downloaded * 100L) / contentLen).toInt().coerceIn(0, 99) else 0
                        emitUpdateProgress(downloaded, contentLen, pct, "downloading", null)
                      }}
                    }}
                  }}
                }}
                conn.disconnect()

                if (downloaded < 1024L) {{
                  tmpFile.delete()
                  throw IllegalStateException("APK scaricato incompleto o vuoto")
                }}

                if (cleanSha.length == 64) {{
                  val actualHex = sha.digest().joinToString("") {{ "%02x".format(it) }}
                  if (actualHex != cleanSha) {{
                    tmpFile.delete()
                    throw IllegalStateException("Verifica SHA-256 fallita: file corrotto durante il download")
                  }}
                }}

                if (apkFile.exists()) apkFile.delete()
                if (!tmpFile.renameTo(apkFile)) {{
                  tmpFile.copyTo(apkFile, overwrite = true)
                  tmpFile.delete()
                }}

                val totalFinal = contentLen.coerceAtLeast(downloaded)
                if (!canInstallPackages()) {{
                  pendingInstallApk = apkFile
                  emitUpdateProgress(
                    downloaded,
                    totalFinal,
                    100,
                    "waiting_permission",
                    null
                  )
                  openInstallUnknownAppsSettings()
                }} else {{
                  pendingInstallApk = null
                  emitUpdateProgress(downloaded, totalFinal, 100, "installing", null)
                  runOnUiThread {{ launchApkInstaller(apkFile) }}
                }}
              }} catch (e: Exception) {{
                emitUpdateProgress(0L, 0L, 0, "error", e.message ?: "Errore download APK")
              }} finally {{
                updateBusy.set(false)
              }}
            }}

            return JSONObject().apply {{
              put("started", true)
              put("path", File(File(filesDir, "updates"), safeName).absolutePath)
            }}
          }}

          private fun openFollowingRedirects(startUrl: String): HttpURLConnection {{
            var current = startUrl
            for (hop in 0 until 6) {{
              val conn = (URL(current).openConnection() as HttpURLConnection).apply {{
                instanceFollowRedirects = false
                connectTimeout = 15000
                readTimeout = 30000
                setRequestProperty("User-Agent", "Keyplate-Android-Updater")
              }}
              val code = conn.responseCode
              if (code in 300..399) {{
                val loc = conn.getHeaderField("Location")
                conn.disconnect()
                if (loc.isNullOrBlank()) throw IllegalStateException("Redirect senza Location")
                current = URL(URL(current), loc).toString()
                continue
              }}
              if (code !in 200..299) {{
                conn.disconnect()
                throw IllegalStateException("Download HTTP $code")
              }}
              return conn
            }}
            throw IllegalStateException("Troppi redirect durante il download")
          }}

          private fun launchApkInstaller(apkFile: File) {{
            try {{
              val uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", apkFile)
              val installIntent = Intent(Intent.ACTION_VIEW).apply {{
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
              }}
              startActivity(installIntent)
            }} catch (e: Exception) {{
              emitUpdateProgress(0L, 0L, 0, "error", e.message ?: "Impossibile avviare l'installer APK")
            }}
          }}

          private fun emitUpdateProgress(
            downloaded: Long,
            total: Long,
            percent: Int,
            stage: String,
            error: String?
          ) {{
            val obj = JSONObject().apply {{
              put("downloaded", downloaded)
              put("total", total)
              put("percent", percent)
              put("stage", stage)
              if (error != null) put("error", error)
            }}
            dispatchWebViewEvent("keyplate-update-progress", obj.toString())
          }}

          private fun handleIncomingIntent(incoming: Intent?, notifyWebView: Boolean) {{
            if (incoming == null) return
            val action = incoming.action ?: return
            if (
              action != Intent.ACTION_SEND &&
              action != Intent.ACTION_SEND_MULTIPLE &&
              action != Intent.ACTION_VIEW
            ) {{
              return
            }}

            val uris = extractSharedUris(incoming)
            // Evita di riprocessare lo stesso Intent dopo rotazione o resume
            incoming.action = ""
            if (uris.isEmpty()) return

            ioExecutor.execute {{
              val copied = mutableListOf<String>()
              for (uri in uris) {{
                copyUriToInbox(uri)?.let {{ copied.add(it) }}
              }}
              if (copied.isEmpty()) {{
                dispatchWebViewEvent(
                  "keyplate-share-error",
                  JSONObject().put("message", "Impossibile leggere il file condiviso da Android").toString()
                )
                return@execute
              }}
              enqueueSharedFiles(copied)
              if (notifyWebView || activeWebView != null) {{
                dispatchWebViewEvent("keyplate-shared-inbox", null)
              }}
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

            val clip = intent.clipData
            if (clip != null) {{
              for (i in 0 until clip.itemCount) {{
                clip.getItemAt(i)?.uri?.let {{ out.add(it) }}
              }}
            }}
            return out.toList()
          }}

          private fun resolveDisplayName(uri: Uri, magicHeader: ByteArray): String {{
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

            val extNow = clean.substringAfterLast('.', "").lowercase()
            val knownExts = setOf("pdf", "png", "jpg", "jpeg", "tif", "tiff", "webp", "bmp")
            if (clean.contains('.') && extNow in knownExts) {{
              return clean
            }}

            val sniffed = when {{
              magicHeader.size >= 5 && String(magicHeader, 0, 5, Charsets.US_ASCII) == "%PDF-" -> "pdf"
              magicHeader.size >= 8 && magicHeader[0] == 0x89.toByte() && magicHeader[1] == 0x50.toByte() -> "png"
              magicHeader.size >= 3 && magicHeader[0] == 0xFF.toByte() && magicHeader[1] == 0xD8.toByte() -> "jpg"
              magicHeader.size >= 12 &&
                String(magicHeader, 0, 4, Charsets.US_ASCII) == "RIFF" &&
                String(magicHeader, 8, 4, Charsets.US_ASCII) == "WEBP" -> "webp"
              magicHeader.size >= 4 &&
                ((magicHeader[0] == 'I'.code.toByte() && magicHeader[1] == 'I'.code.toByte()) ||
                 (magicHeader[0] == 'M'.code.toByte() && magicHeader[1] == 'M'.code.toByte())) -> "tif"
              magicHeader.size >= 2 && magicHeader[0] == 'B'.code.toByte() && magicHeader[1] == 'M'.code.toByte() -> "bmp"
              else -> null
            }}

            val mime = contentResolver.getType(uri)?.lowercase() ?: ""
            val ext = sniffed ?: when {{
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

              val tmpDest = File(inboxDir, ".incoming_${{System.nanoTime()}}.tmp")
              val header = ByteArray(16)
              var headerLen = 0
              var totalBytes = 0L

              contentResolver.openInputStream(uri)?.use {{ input ->
                FileOutputStream(tmpDest).use {{ output ->
                  val buf = ByteArray(32768)
                  while (true) {{
                    val n = input.read(buf)
                    if (n <= 0) break
                    if (headerLen < header.size) {{
                      val take = minOf(header.size - headerLen, n)
                      System.arraycopy(buf, 0, header, headerLen, take)
                      headerLen += take
                    }}
                    output.write(buf, 0, n)
                    totalBytes += n
                  }}
                }}
              }} ?: return null

              if (totalBytes == 0L) {{
                tmpDest.delete()
                return null
              }}

              val name = resolveDisplayName(uri, header.copyOf(headerLen))
              val finalDest = File(inboxDir, "${{System.currentTimeMillis()}}_$name")
              if (!tmpDest.renameTo(finalDest)) {{
                tmpDest.copyTo(finalDest, overwrite = true)
                tmpDest.delete()
              }}
              finalDest.absolutePath
            }} catch (_: Exception) {{
              null
            }}
          }}

          private fun loadPersistedSharedFiles() {{
            synchronized(sharedLock) {{
              val queueFile = File(filesDir, SHARED_QUEUE_FILE)
              if (!queueFile.exists()) return
              try {{
                val existing = JSONArray(queueFile.readText(Charsets.UTF_8))
                for (i in 0 until existing.length()) {{
                  val item = existing.optString(i)
                  if (item.isNotBlank() && File(item).isFile) {{
                    pendingShared.add(item)
                  }}
                }}
              }} catch (_: Exception) {{}}
            }}
          }}

          private fun persistSharedFilesLocked() {{
            val queueFile = File(filesDir, SHARED_QUEUE_FILE)
            if (pendingShared.isEmpty()) {{
              if (queueFile.exists()) queueFile.delete()
              return
            }}
            val arr = JSONArray()
            for (p in pendingShared) arr.put(p)
            val tmp = File(filesDir, "$SHARED_QUEUE_FILE.tmp")
            tmp.writeText(arr.toString(), Charsets.UTF_8)
            tmp.renameTo(queueFile)
          }}

          private fun enqueueSharedFiles(paths: List<String>) {{
            synchronized(sharedLock) {{
              for (p in paths) {{
                if (File(p).isFile) pendingShared.add(p)
              }}
              persistSharedFilesLocked()
            }}
          }}

          private fun drainSharedFiles(): List<String> {{
            synchronized(sharedLock) {{
              val out = pendingShared.filter {{ File(it).isFile }}
              pendingShared.clear()
              persistSharedFilesLocked()
              return out
            }}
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

          private fun dispatchWebViewEvent(name: String, detailJson: String?) {{
            runOnUiThread {{
              val wv = activeWebView ?: findWebView(findViewById(android.R.id.content)) ?: return@runOnUiThread
              val js = if (detailJson != null) {{
                "window.dispatchEvent(new CustomEvent('$name', {{ detail: $detailJson }}));"
              }} else {{
                "window.dispatchEvent(new CustomEvent('$name'));"
              }}
              wv.post {{ wv.evaluateJavascript(js, null) }}
            }}
          }}

          inner class KeyplateAndroidBridge {{
            @JavascriptInterface
            fun isAvailable(): Boolean = true

            @JavascriptInterface
            fun getPermissionsStatus(): String = buildPermissionsJson().toString()

            @JavascriptInterface
            fun requestNotificationPermission(): String {{
              if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return "granted"
              if (hasNotificationPermission()) {{
                ensureNotificationChannel()
                return "granted"
              }}
              runOnUiThread {{
                ActivityCompat.requestPermissions(
                  this@MainActivity,
                  arrayOf(Manifest.permission.POST_NOTIFICATIONS),
                  PERM_REQ_CODE
                )
              }}
              return "prompt"
            }}

            @JavascriptInterface
            fun requestLocalNetworkPermissions(): String {{
              val toAsk = mutableListOf<String>()
              if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !hasPerm(Manifest.permission.NEARBY_WIFI_DEVICES)) {{
                toAsk.add(Manifest.permission.NEARBY_WIFI_DEVICES)
              }}
              if (Build.VERSION.SDK_INT >= 36 && !hasPerm(PERM_ACCESS_LOCAL_NETWORK)) {{
                toAsk.add(PERM_ACCESS_LOCAL_NETWORK)
              }}
              if (toAsk.isEmpty()) return "granted"
              runOnUiThread {{
                ActivityCompat.requestPermissions(this@MainActivity, toAsk.toTypedArray(), PERM_REQ_CODE)
              }}
              return "prompt"
            }}

            @JavascriptInterface
            fun canRequestPackageInstalls(): Boolean = canInstallPackages()

            @JavascriptInterface
            fun openInstallUnknownAppsSettings() {{
              this@MainActivity.openInstallUnknownAppsSettings()
            }}

            @JavascriptInterface
            fun openAppSettings() {{
              this@MainActivity.openAppDetailsSettings()
            }}

            @JavascriptInterface
            fun takeSharedFiles(): String {{
              val arr = JSONArray()
              for (p in drainSharedFiles()) arr.put(p)
              return arr.toString()
            }}

            @JavascriptInterface
            fun startApkUpdate(
              url: String,
              fileName: String,
              totalBytes: Long,
              expectedSha256: String
            ): String = startApkUpdateInternal(url, fileName, totalBytes, expectedSha256).toString()
          }}
        }}
    """)
    p.write_text(code, encoding="utf-8")
    print(f"[android-patch] MainActivity.kt aggiornato ({pkg}, bridge nativo KeyplateAndroid).")


if __name__ == "__main__":
    patch_adaptive_icons()
    patch_manifest()
    patch_main_activity()