package id.geoforcecare.data

import android.content.Context
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import id.geoforcecare.mesh.BeaconEncoderFactory
import id.geoforcecare.mesh.BeaconFields
import id.geoforcecare.trust.TripKeyStore
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Device test for the local key path: the trip key is wrapped by the Android
 * Keystore and the shared codec produces a 13-byte beacon. Network activation is
 * covered separately by [id.geoforcecare.sync.BundleUploadTest].
 */
@RunWith(AndroidJUnit4::class)
class TripActivationTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun tripKeyWrapsAndProducesABeacon() {
        val store = TripKeyStore(context.getSharedPreferences("gfc-test-keys", Context.MODE_PRIVATE))
        val tripKey = ByteArray(32) { index -> (index * 7 + 1).toByte() }

        store.save(tripKey)
        assertTrue("kunci perjalanan harus tersimpan terbungkus", store.hasKey())
        val loaded = store.load()
        assertNotNull("kunci harus bisa dibuka kembali", loaded)
        assertArrayEquals(tripKey, loaded)

        val encoder = BeaconEncoderFactory.fromTripKey(loaded)
        val now = System.currentTimeMillis() / 1000
        val packet = encoder.encode(
            encoder.epochOf(now),
            BeaconFields(
                segNo = 3,
                offset = 10,
                sos = false,
                moving = true,
                offTrail = false,
                alertAck = false,
                batteryLevel = 5,
                minute = encoder.minuteOf(now),
            ),
        )
        assertNotNull("beacon harus terbentuk", packet)
        assertEquals("panjang beacon 13 byte", 13, packet?.size)

        store.clear()
        assertFalse("kunci harus terhapus", store.hasKey())
    }
}
