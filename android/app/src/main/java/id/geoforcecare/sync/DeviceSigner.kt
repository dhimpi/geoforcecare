package id.geoforcecare.sync

import id.geoforcecare.trust.DeviceKeyStore
import java.security.MessageDigest

/**
 * Byte-exact copy of the backend's canonical encodings
 * (`crates/gfc-ledger/src/ingest.rs` and the `/v1/gfc/sync` contract).
 *
 * Android signs with `SHA256withECDSA`, which hashes the input once before
 * signing. The server verifies with ECDSA_P256_SHA256 over the same input, so
 * both sides hash exactly once.
 */
object DeviceSigner {
    private val SYNC_DOMAIN = "GFC/v1/sync".toByteArray(Charsets.UTF_8)
    private val BUNDLE_DOMAIN = "GFC/v1/relay-bundle".toByteArray(Charsets.UTF_8)

    fun syncPayload(deviceId: ByteArray, timestamp: Long): ByteArray =
        SYNC_DOMAIN + deviceId + Hex.u64be(timestamp)

    fun bundleDigest(deviceId: ByteArray, batchSeq: Long, records: ByteArray): ByteArray {
        val digest = MessageDigest.getInstance("SHA-256")
        digest.update(BUNDLE_DOMAIN)
        digest.update(deviceId)
        digest.update(Hex.u64be(batchSeq))
        digest.update(Hex.u32be(records.size))
        digest.update(records)
        return digest.digest()
    }

    fun sign(keys: DeviceKeyStore, message: ByteArray): ByteArray? = keys.sign(message)
}
