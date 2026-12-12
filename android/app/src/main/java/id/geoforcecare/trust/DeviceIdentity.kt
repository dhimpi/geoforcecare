package id.geoforcecare.trust

import android.content.SharedPreferences
import android.util.Base64
import java.math.BigInteger
import java.security.SecureRandom
import java.security.interfaces.ECPublicKey

/**
 * Stable 16-byte device id plus the raw SEC1 public key the backend registers at
 * activation. The private key never leaves the Android Keystore.
 */
class DeviceIdentity(
    private val prefs: SharedPreferences,
    private val keys: DeviceKeyStore,
) {
    fun deviceId(): ByteArray {
        val stored = prefs.getString(KEY_DEVICE_ID, null)
        if (stored != null) {
            val decoded = Base64.decode(stored, Base64.NO_WRAP)
            if (decoded.size == DEVICE_ID_LEN) return decoded
        }
        val fresh = ByteArray(DEVICE_ID_LEN).also { SecureRandom().nextBytes(it) }
        prefs.edit().putString(KEY_DEVICE_ID, Base64.encodeToString(fresh, Base64.NO_WRAP)).apply()
        return fresh
    }

    fun deviceIdHex(): String = id.geoforcecare.sync.Hex.encode(deviceId())

    /** 65-byte uncompressed P-256 point (0x04 || X || Y), or null without a key. */
    fun publicKeyUncompressed(): ByteArray? {
        val public = keys.publicKey() ?: keys.ensureKey() ?: return null
        return uncompressed(public)
    }

    private fun uncompressed(public: ECPublicKey): ByteArray =
        byteArrayOf(0x04) + fixed32(public.w.affineX) + fixed32(public.w.affineY)

    private fun fixed32(value: BigInteger): ByteArray {
        val bytes = value.toByteArray()
        return when {
            bytes.size == 33 && bytes[0] == 0.toByte() -> bytes.copyOfRange(1, 33)
            bytes.size == 32 -> bytes
            bytes.size < 32 -> ByteArray(32 - bytes.size) + bytes
            else -> bytes.copyOfRange(bytes.size - 32, bytes.size)
        }
    }

    companion object {
        const val DEVICE_ID_LEN = 16
        private const val KEY_DEVICE_ID = "device_id"
    }
}
