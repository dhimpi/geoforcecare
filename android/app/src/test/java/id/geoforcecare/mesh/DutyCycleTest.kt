package id.geoforcecare.mesh

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DutyCycleTest {
    @Test
    fun `sos and active alerts take priority`() {
        // Walking normally stays on Trek; an SOS or a live alert jumps to Siaga.
        assertEquals(DutyMode.TREK, DutyMode.automatic(false, false, 90, true, false, 0))
        assertEquals(DutyMode.STANDBY, DutyMode.automatic(true, false, 90, true, false, 0))
        assertEquals(DutyMode.STANDBY, DutyMode.automatic(false, true, 90, false, false, 0))
    }

    @Test
    fun `low battery falls back to reserve`() {
        assertEquals(DutyMode.RESERVE, DutyMode.automatic(false, false, 10, true, false, 0))
    }

    @Test
    fun `gateway wins over everything`() {
        assertEquals(DutyMode.GATEWAY, DutyMode.automatic(true, true, 5, true, true, 600))
    }

    @Test
    fun `still or moving picks camp or trek`() {
        assertEquals(DutyMode.CAMP, DutyMode.automatic(false, false, 80, false, false, 25))
        assertEquals(DutyMode.BURST, DutyMode.automatic(false, false, 80, false, false, 2))
        assertEquals(DutyMode.TREK, DutyMode.automatic(false, false, 80, true, false, 0))
    }

    @Test
    fun `radio ratio stays between zero and one`() {
        DutyMode.entries.forEach { mode ->
            assertTrue(mode.label, mode.radioRatio in 0.0..1.0)
            assertTrue(mode.label, mode.cycleMs > 0)
        }
    }

    @Test
    fun `reserve mode stops relaying`() {
        assertTrue(DutyMode.entries.filter { it != DutyMode.RESERVE }.all { it.relaysBundles })
        assertEquals(false, DutyMode.RESERVE.relaysBundles)
    }
}
