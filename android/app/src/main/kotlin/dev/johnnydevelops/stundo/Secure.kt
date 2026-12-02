package dev.johnnydevelops.stundo

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * AES-256-GCM with a non-exportable key in the AndroidKeyStore.
 * Sealed format: 12-byte IV ‖ ciphertext ‖ 16-byte tag (the tag is appended by GCM).
 */
object Secure {
    private const val ALIAS = "stundo_account"
    private const val IV_LEN = 12
    private const val TAG_BITS = 128

    @Synchronized
    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(
                ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        Log.i(Bridge.TAG, "created Keystore key $ALIAS")
        return gen.generateKey()
    }

    fun seal(data: ByteArray): ByteArray? = try {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        // The Keystore picks a random IV (callers may not supply one for encryption).
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val iv = cipher.iv
        check(iv.size == IV_LEN) { "unexpected IV length ${iv.size}" }
        iv + cipher.doFinal(data)
    } catch (e: Exception) {
        Log.e(Bridge.TAG, "seal failed", e)
        null
    }

    fun unseal(data: ByteArray): ByteArray? = try {
        require(data.size > IV_LEN) { "sealed data too short" }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, data, 0, IV_LEN))
        cipher.doFinal(data, IV_LEN, data.size - IV_LEN)
    } catch (e: Exception) {
        Log.w(Bridge.TAG, "unseal failed: $e")
        null
    }
}
