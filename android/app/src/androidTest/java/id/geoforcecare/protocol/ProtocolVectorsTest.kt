package id.geoforcecare.protocol

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import id.geoforcecare.ffi.BeaconFieldsRecord
import id.geoforcecare.ffi.TripBeaconKeys
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Runs the shared golden vectors (`crates/gfc-protocol/tests/vectors.json`) through
 * the same UniFFI binding the app uses. If Kotlin and Rust ever disagree about the
 * 13-byte packet, this test fails — that is the cross-check CLAUDE.md §6.1 asks for.
 *
 * Instrumented (needs a device or emulator for the native library):
 * `./gradlew :app:connectedDebugAndroidTest`
 */
@RunWith(AndroidJUnit4::class)
class ProtocolVectorsTest {
    @Test
    fun positiveVectorsEncodeToThePublishedPacket() {
        val json = readVectors()
        val vectors = json.getJSONArray("vectors")
        var checked = 0

        for (index in 0 until vectors.length()) {
            val vector = vectors.getJSONObject(index)
            val keys = TripBeaconKeys.fromRawKeys(
                hex(vector.getString("k_id")),
                hex(vector.getString("k_enc")),
                hex(vector.getString("k_mac")),
            )
            val fields = vector.getJSONObject("fields")
            val packet = keys.encode(
                vector.getString("epoch").toULong(),
                BeaconFieldsRecord(
                    segNo = fields.getInt("seg_no").toUShort(),
                    offset = fields.getInt("offset").toUByte(),
                    sos = fields.getBoolean("sos"),
                    moving = fields.getBoolean("moving"),
                    offTrail = fields.getBoolean("off_trail"),
                    alertAck = fields.getBoolean("alert_ack"),
                    batteryLevel = fields.getInt("battery_level").toUByte(),
                    minute = fields.getInt("minute").toUByte(),
                ),
            )

            assertEquals(vector.getString("name"), vector.getString("packet"), toHex(packet))
            assertEquals(
                vector.getString("name"),
                vector.getString("pid"),
                keys.pseudonym(vector.getString("epoch").toULong()).toString(16).padStart(8, '0'),
            )
            checked += 1
        }

        // Every published vector must run; the guard only catches an accidental
        // shrink of the fixture (the count itself is asserted against the file).
        assertEquals("jumlah vektor yang dijalankan", vectors.length(), checked)
        assertTrue("vektor lebih sedikit dari yang diharapkan", checked >= 20)
    }

    private fun readVectors(): JSONObject {
        val context = InstrumentationRegistry.getInstrumentation().context
        val text = context.assets.open("vectors.json").bufferedReader().use { it.readText() }
        return JSONObject(text)
    }

    private fun hex(value: String): ByteArray =
        ByteArray(value.length / 2) { index ->
            value.substring(index * 2, index * 2 + 2).toInt(16).toByte()
        }

    private fun toHex(bytes: ByteArray): String = bytes.joinToString("") { "%02x".format(it) }
}
