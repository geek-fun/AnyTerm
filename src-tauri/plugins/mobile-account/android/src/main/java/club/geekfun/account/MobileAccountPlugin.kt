package club.geekfun.account

import android.app.Activity
import android.view.ViewGroup
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.updateLayoutParams
import android.content.Intent
import android.net.Uri
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.lifecycleScope
import androidx.credentials.CredentialManager
import androidx.credentials.GetCredentialRequest
import androidx.credentials.exceptions.GetCredentialCancellationException
import com.google.android.libraries.identity.googleid.GetSignInWithGoogleOption
import com.google.android.libraries.identity.googleid.GoogleIdTokenCredential
import kotlinx.coroutines.launch
import android.os.Build
import android.provider.Settings
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.security.KeyStore
import java.security.MessageDigest
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

@InvokeArg
class AppearanceArgs { var dark: Boolean = false }

@InvokeArg
class SessionArgs { lateinit var value: String }

@InvokeArg
class ProviderArgs { lateinit var clientId: String }

@InvokeArg
class LegalArgs { lateinit var document: String }

@TauriPlugin
class MobileAccountPlugin(private val host: Activity) : Plugin(host) {
    private external fun initTls(context: android.content.Context)

    init { initTls(host.applicationContext) }

    override fun load(webView: WebView) {
        if (Build.VERSION.SDK_INT >= 33) host.setRecentsScreenshotEnabled(false)
        ViewCompat.setOnApplyWindowInsetsListener(webView) { view, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            val bottom = maxOf(bars.bottom, insets.getInsets(WindowInsetsCompat.Type.ime()).bottom)
            val params = view.layoutParams as? ViewGroup.MarginLayoutParams
            if (params != null && (params.topMargin != bars.top || params.bottomMargin != bottom ||
                params.leftMargin != bars.left || params.rightMargin != bars.right)) {
                view.updateLayoutParams<ViewGroup.MarginLayoutParams> {
                    setMargins(bars.left, bars.top, bars.right, bottom)
                }
            }
            WindowInsetsCompat.CONSUMED
        }
        ViewCompat.requestApplyInsets(webView)
    }

    private val alias = "geekfun.mobile-session.v1"
    private val vaultAlias = "anyterm.ssh-vault.v1"
    private val file by lazy { AtomicFile(File(host.noBackupFilesDir, alias)) }
    private val vaultFile by lazy { AtomicFile(File(host.noBackupFilesDir, vaultAlias)) }

    @Synchronized
    private fun key(alias: String): SecretKey {
        val vault = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (vault.getKey(alias, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(KeyGenParameterSpec.Builder(alias,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        return generator.generateKey()
    }

    @Command
    fun appearance(invoke: Invoke) {
        val dark = invoke.parseArgs(AppearanceArgs::class.java).dark
        host.runOnUiThread {
            val window = host.window
            // Keep the exposed inset margins in sync with the workspace chrome.
            val color = if (dark) 0xff1c1e22.toInt() else 0xfff5f7f8.toInt()
            window.setBackgroundDrawable(android.graphics.drawable.ColorDrawable(color))
            val controller = androidx.core.view.WindowCompat.getInsetsController(window, window.decorView)
            controller.isAppearanceLightStatusBars = !dark
            controller.isAppearanceLightNavigationBars = !dark
            invoke.resolve(JSObject())
        }
    }

    @Command
    fun documentName(invoke: Invoke) {
        val uri = Uri.parse(invoke.parseArgs(SessionArgs::class.java).value)
        if (uri.scheme != "content") { invoke.reject("Invalid document"); return }
        try {
            val column = android.provider.OpenableColumns.DISPLAY_NAME
            val name = host.contentResolver.query(uri, arrayOf(column), null, null, null)?.use {
                if (it.moveToFirst()) it.getString(it.getColumnIndexOrThrow(column)) else null
            }
            if (name.isNullOrBlank()) invoke.reject("Missing file name")
            else invoke.resolve(JSObject().apply { put("value", name) })
        } catch (_: Exception) { invoke.reject("Document unavailable") }
    }

    @Command
    fun readSession(invoke: Invoke) = read(invoke, file, alias)

    @Command
    fun readVaultKey(invoke: Invoke) = read(invoke, vaultFile, vaultAlias)

    private fun read(invoke: Invoke, file: AtomicFile, alias: String) {
        try {
            val bytes = try { file.readFully() } catch (_: java.io.FileNotFoundException) { null }
            val value = if (bytes != null) {
                val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                cipher.init(Cipher.DECRYPT_MODE, key(alias), GCMParameterSpec(128, bytes, 0, 12))
                String(cipher.doFinal(bytes, 12, bytes.size - 12), Charsets.UTF_8)
            } else ""
            invoke.resolve(JSObject().apply { put("value", value) })
        } catch (_: Exception) { invoke.reject("Keystore unavailable") }
    }

    @Command
    fun writeSession(invoke: Invoke) = write(invoke, file, alias)

    @Command
    fun writeVaultKey(invoke: Invoke) = write(invoke, vaultFile, vaultAlias)

    @Command
    fun deleteVaultKey(invoke: Invoke) {
        try {
            KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry(vaultAlias)
            vaultFile.delete()
            invoke.resolve(JSObject().apply { put("removed", true) })
        } catch (_: Exception) { invoke.reject("Keystore unavailable") }
    }

    private fun write(invoke: Invoke, file: AtomicFile, alias: String) {
        try {
            val args = invoke.parseArgs(SessionArgs::class.java)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, key(alias))
            val bytes = cipher.iv + cipher.doFinal(args.value.toByteArray(Charsets.UTF_8))
            val output = file.startWrite()
            try {
                output.write(bytes)
                file.finishWrite(output)
            } catch (error: Exception) {
                file.failWrite(output)
                throw error
            }
            invoke.resolve(JSObject().apply { put("saved", true) })
        } catch (_: Exception) { invoke.reject("Keystore unavailable") }
    }

    @Command
    fun device(invoke: Invoke) {
        val id = Settings.Secure.getString(host.contentResolver, Settings.Secure.ANDROID_ID)
        if (id.isNullOrBlank()) { invoke.reject("Device unavailable"); return }
        val digest = MessageDigest.getInstance("SHA-256").digest("geekfun.device.v1:$id".toByteArray())
        invoke.resolve(JSObject().apply {
            put("deviceKey", digest.joinToString("") { "%02x".format(it) })
            put("brand", Build.BRAND)
            put("model", Build.MODEL)
        })
    }
    @Command
    fun legal(invoke: Invoke) {
        val doc = invoke.parseArgs(LegalArgs::class.java).document
        if (doc !in listOf("privacy", "terms")) { invoke.reject("Invalid document"); return }
        val url = Uri.parse("https://console.geekfun.club/legal/$doc")
        try {
            host.startActivity(Intent(Intent.ACTION_VIEW, url))
            invoke.resolve(JSObject().apply { put("opened", true) })
        } catch (_: Exception) { invoke.reject("Unable to open link") }
    }

    @Command
    fun google(invoke: Invoke) {
        val client = invoke.parseArgs(ProviderArgs::class.java).clientId
        (host as LifecycleOwner).lifecycleScope.launch {
            try {
                val option = GetSignInWithGoogleOption.Builder(client).build()
                val request = GetCredentialRequest.Builder().addCredentialOption(option).build()
                val result = CredentialManager.create(host).getCredential(context = host, request = request)
                val credential = result.credential
                if (credential.type != GoogleIdTokenCredential.TYPE_GOOGLE_ID_TOKEN_CREDENTIAL) {
                    invoke.reject("Invalid credential"); return@launch
                }
                val idToken = GoogleIdTokenCredential.createFrom(credential.data).idToken
                invoke.resolve(JSObject().apply { put("idToken", idToken) })
            } catch (_: GetCredentialCancellationException) {
                invoke.resolve(JSObject().apply { put("cancelled", true) })
            } catch (_: Exception) { invoke.reject("Google unavailable") }
        }
    }
}
