package id.geoforcecare.dtn

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SprayAndWaitTest {
    @Test
    fun `a peer without the bundle gets one copy`() {
        assertEquals(1, SprayAndWait.copiesToOffer(copiesLeft = 3, peerHasIt = false))
    }

    @Test
    fun `no copies are offered when the peer has it or budget is gone`() {
        assertEquals(0, SprayAndWait.copiesToOffer(copiesLeft = 3, peerHasIt = true))
        assertEquals(0, SprayAndWait.copiesToOffer(copiesLeft = 0, peerHasIt = false))
    }

    @Test
    fun `budget never goes negative`() {
        assertEquals(0, SprayAndWait.afterHandoff(0))
        assertEquals(2, SprayAndWait.afterHandoff(3))
    }

    @Test
    fun `payload is kept until uploaded`() {
        assertTrue(SprayAndWait.keepsPayload(uploaded = false))
        assertFalse(SprayAndWait.keepsPayload(uploaded = true))
    }

    @Test
    fun `priority order puts sos first and alerts before positions`() {
        assertTrue(BundlePriority.SOS.value < BundlePriority.ALERT_ACK.value)
        assertTrue(BundlePriority.ALERT_ACK.value < BundlePriority.POSITION.value)
        assertTrue(BundlePriority.POSITION.value < BundlePriority.OTHER.value)
        assertEquals(BundlePriority.SOS, BundlePriority.of("SOS"))
        assertEquals(BundlePriority.OTHER, BundlePriority.of("APA-SAJA"))
    }
}
