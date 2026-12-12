package id.geoforcecare.trust

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import java.security.KeyStore
import java.security.Signature
import java.security.interfaces.ECPublicKey

/**
 * Device credential: ECDSA P-256 generated inside the Android Keystore and never
 * exported (CLAUDE.md §8). The public key is registered during activation; the
 * private key signs the batch hash on upload.
 */
class DeviceKeyStore {
    fun ensureKey(): ECPublicKey? = try {
        val store = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        (store.getCertificate(ALIAS)?.publicKey as? ECPublicKey) ?: generate()
    } catch (error: Exception) {
        Log.w(TAG, "Keystore tidak bisa dibuka", error)
        null
    }

    fun publicKey(): ECPublicKey? = try {
        val store = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        store.getCertificate(ALIAS)?.publicKey as? ECPublicKey
    } catch (error: Exception) {
        null
    }

    /** DER-encoded ECDSA signature over [data] (SHA-256 with ECDSA). */
    fun sign(data: ByteArray): ByteArray? = try {
        val store = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        val privateKey = store.getEntry(ALIAS, null) as? KeyStore.PrivateKeyEntry
        if (privateKey == null) {
            null
        } else {
            Signature.getInstance(SIGNATURE_ALGORITHM).run {
                initSign(privateKey.privateKey)
                update(data)
                sign()
            }
        }
    } catch (error: Exception) {
        Log.w(TAG, "Tanda tangan perangkat gagal", error)
        null
    }

    private fun generate(): ECPublicKey {
        val generator = java.security.KeyPairGenerator.getInstance(
            KeyProperties.KEY_ALGORITHM_EC,
            ANDROID_KEYSTORE,
        )
        generator.initialize(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_SIGN or KeyProperties.PURPOSE_VERIFY)
                .setAlgorithmParameterSpec(java.security.spec.ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256)
                .build(),
        )
        generator.generateKeyPair()
        val store = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        return store.getCertificate(ALIAS).publicKey as ECPublicKey
    }

    companion object {
        private const val TAG = "GfcDeviceKey"
        private const val ANDROID_KEYSTORE = "AndroidKeyStore"
        private const val ALIAS = "gfc_device_p256"
        private const val SIGNATURE_ALGORITHM = "SHA256withECDSA"
    }
}
