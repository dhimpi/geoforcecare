package id.geoforcecare.trust

/**
 * A signed alert as received. `mode` separates LIVE from SIMULASI; the UI must
 * never mix them (CLAUDE.md §10.2).
 */
data class SignedAlert(
    val alertId: String,
    val mode: String,
    val source: String,
    val volcanoCode: String,
    val levelText: String,
    val recommendationText: String,
    val magmaPublishedAt: String,
    val gfcFetchedAt: String,
    val signedAt: String,
    val ttlSeconds: Long,
    val payload: ByteArray,
    val signature: ByteArray,
)

sealed interface AlertVerdict {
    data object Valid : AlertVerdict
    data class Rejected(val reason: String) : AlertVerdict
}

/**
 * Signature verification for alerts that arrive over the mesh.
 *
 * `gfc-trust` (Ed25519, transparency log) is not exposed through UniFFI yet, so
 * this verifier **rejects every alert** instead of showing an unverified one.
 * That is deliberate: CLAUDE.md §8 forbids displaying an alert whose signature
 * has not been checked. When the FFI binding lands, only this class changes.
 */
class AlertVerifier(private val verifier: AlertSignatureVerifier? = null) {
    fun verify(alert: SignedAlert): AlertVerdict {
        val engine = verifier ?: return AlertVerdict.Rejected("Verifier tanda tangan belum tersedia")
        if (alert.signature.isEmpty()) return AlertVerdict.Rejected("Tanda tangan kosong")
        if (alert.ttlSeconds <= 0) return AlertVerdict.Rejected("Masa berlaku tidak valid")
        return engine.verify(alert.payload, alert.signature)
    }
}

/** Contract implemented later by the `gfc-trust` UniFFI binding. */
fun interface AlertSignatureVerifier {
    fun verify(payload: ByteArray, signature: ByteArray): AlertVerdict
}
