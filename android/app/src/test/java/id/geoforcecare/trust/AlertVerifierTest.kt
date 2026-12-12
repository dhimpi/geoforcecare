package id.geoforcecare.trust

import org.junit.Assert.assertTrue
import org.junit.Test

class AlertVerifierTest {
    private fun alert(signature: ByteArray = byteArrayOf(1, 2, 3)) = SignedAlert(
        alertId = "a",
        mode = "LIVE",
        source = "MAGMA Indonesia, PVMBG",
        volcanoCode = "IBU",
        levelText = "Level II (Waspada)",
        recommendationText = "Tidak beraktivitas dalam radius 2 km.",
        magmaPublishedAt = "2026-12-12T15:31:00+09:00",
        gfcFetchedAt = "2026-12-12T15:31:10+09:00",
        signedAt = "2026-12-12T15:31:12+09:00",
        ttlSeconds = 3600,
        payload = byteArrayOf(9, 9, 9),
        signature = signature,
    )

    @Test
    fun `no verifier means every alert is rejected`() {
        val verdict = AlertVerifier().verify(alert())
        assertTrue(verdict is AlertVerdict.Rejected)
    }

    @Test
    fun `empty signature is rejected before touching the engine`() {
        val engine = AlertSignatureVerifier { _, _ -> AlertVerdict.Valid }
        val verdict = AlertVerifier(engine).verify(alert(signature = ByteArray(0)))
        assertTrue(verdict is AlertVerdict.Rejected)
    }

    @Test
    fun `a working engine can accept an alert`() {
        val engine = AlertSignatureVerifier { _, _ -> AlertVerdict.Valid }
        assertTrue(AlertVerifier(engine).verify(alert()) is AlertVerdict.Valid)
    }
}
