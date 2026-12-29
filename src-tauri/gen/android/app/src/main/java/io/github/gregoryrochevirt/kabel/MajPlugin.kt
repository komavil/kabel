// SPDX-License-Identifier: AGPL-3.0-or-later
// kabel — section Mise à jour sur Android (appelé par src-tauri/src/maj.rs, jamais directement par l'interface) :
//   text(url, max)          contenu texte d'un petit fichier de la release (SHA256SUMS)
//   download(url, name, max) fichier téléchargé dans <cache>/maj/<name> ; renvoie le chemin et l'empreinte SHA-256
//   delete(path)            fichier téléchargé supprimé (empreinte refusée)
//   install(path)           APK ouvert par l'installateur d'Android (l'utilisateur confirme) ; si Android exige
//                           d'abord l'accord « installer des applis inconnues », le réglage est ouvert et la réponse
//                           vaut {"permission": true}
// Adresses acceptées : https://github.com/komavil/kabel/releases/download/… seulement (redirection HTTPS
// vers le stockage des fichiers de GitHub suivie par HttpURLConnection). Aucune donnée de l'utilisateur envoyée.
package io.github.gregoryrochevirt.kabel

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

@TauriPlugin
class MajPlugin(private val activity: Activity) : Plugin(activity) {
    private val prefix = "https://github.com/komavil/kabel/releases/download/"
    private val dir: File get() = File(activity.cacheDir, "maj")

    private fun open(url: String): HttpURLConnection {
        require(url.startsWith(prefix) && !url.contains("..")) { "adresse refusée : $url" }
        val c = URL(url).openConnection() as HttpURLConnection
        c.instanceFollowRedirects = true
        c.connectTimeout = 15000
        c.readTimeout = 60000
        c.setRequestProperty("User-Agent", "kabel-android")
        c.setRequestProperty("Accept", "application/octet-stream")
        val code = c.responseCode
        if (code !in 200..299) {
            c.disconnect()
            throw IllegalStateException("HTTP $code : $url")
        }
        if (c.url.protocol != "https") {
            c.disconnect()
            throw IllegalStateException("redirection refusée : ${c.url}")
        }
        return c
    }

    private fun inCache(path: String): File {
        val f = File(path).canonicalFile
        require(f.parentFile == dir.canonicalFile) { "chemin refusé : $path" }
        return f
    }

    @Command
    fun text(invoke: Invoke) {
        val a = invoke.getArgs()
        val url = a.getString("url")
        val max = a.getLong("max")
        Thread {
            try {
                val c = open(url)
                val bytes = c.inputStream.use { s ->
                    val out = java.io.ByteArrayOutputStream()
                    val buf = ByteArray(16 * 1024)
                    while (true) {
                        val n = s.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                        if (out.size() > max) throw IllegalStateException("fichier trop gros : $url")
                    }
                    out.toByteArray()
                }
                c.disconnect()
                invoke.resolve(JSObject().put("text", String(bytes, Charsets.UTF_8)))
            } catch (e: Exception) {
                invoke.reject(e.message ?: e.toString())
            }
        }.start()
    }

    @Command
    fun download(invoke: Invoke) {
        val a = invoke.getArgs()
        val url = a.getString("url")
        val name = a.getString("name")
        val max = a.getLong("max")
        Thread {
            var part: File? = null
            try {
                require(name.matches(Regex("[A-Za-z0-9._-]{1,199}")) && !name.startsWith(".")) { "nom refusé : $name" }
                dir.mkdirs()
                // anciens téléchargements retirés (un seul APK gardé)
                dir.listFiles()?.forEach { it.delete() }
                val dest = File(dir, name)
                part = File(dir, "$name.part")
                val md = MessageDigest.getInstance("SHA-256")
                val c = open(url)
                var total = 0L
                c.inputStream.use { s ->
                    FileOutputStream(part).use { o ->
                        val buf = ByteArray(64 * 1024)
                        while (true) {
                            val n = s.read(buf)
                            if (n < 0) break
                            total += n
                            if (total > max) throw IllegalStateException("fichier trop gros : $url")
                            md.update(buf, 0, n)
                            o.write(buf, 0, n)
                        }
                    }
                }
                c.disconnect()
                if (!part.renameTo(dest)) throw IllegalStateException("écriture impossible : $dest")
                val hex = md.digest().joinToString("") { "%02x".format(it) }
                invoke.resolve(JSObject().put("path", dest.absolutePath).put("sha256", hex).put("size", total))
            } catch (e: Exception) {
                part?.delete()
                invoke.reject(e.message ?: e.toString())
            }
        }.start()
    }

    @Command
    fun delete(invoke: Invoke) {
        try {
            inCache(invoke.getArgs().getString("path")).delete()
            invoke.resolve(JSObject())
        } catch (e: Exception) {
            invoke.reject(e.message ?: e.toString())
        }
    }

    @Command
    fun install(invoke: Invoke) {
        try {
            val f = inCache(invoke.getArgs().getString("path"))
            require(f.isFile && f.name.endsWith(".apk")) { "APK absent : ${f.name}" }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !activity.packageManager.canRequestPackageInstalls()) {
                val i = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + activity.packageName))
                activity.startActivity(i)
                invoke.resolve(JSObject().put("permission", true))
                return
            }
            val uri = FileProvider.getUriForFile(activity, activity.packageName + ".fileprovider", f)
            val i = Intent(Intent.ACTION_VIEW)
                .setDataAndType(uri, "application/vnd.android.package-archive")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            activity.startActivity(i)
            invoke.resolve(JSObject().put("permission", false))
        } catch (e: Exception) {
            invoke.reject(e.message ?: e.toString())
        }
    }
}
