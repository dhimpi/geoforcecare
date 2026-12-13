package id.geoforcecare.sync

import id.geoforcecare.activation.ActivationPayload
import android.Manifest
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import id.geoforcecare.GfcApp
import id.geoforcecare.ffi.ObservationRecordFfi
import id.geoforcecare.ffi.encodeObservation
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import kotlin.math.roundToLong

/**
 * End-to-end check of the ingest contract against a running backend:
 * one beacon -> 27-byte record -> domain digest -> Keystore signature ->
 * `POST /api/v1/gfc/bundles`.
 *
 * Requires an activated device (or activation arguments), a relay position
 * (last-known fix or `rxLat`/`rxLon` runner arguments), and
 * `adb reverse tcp:8001 tcp:8001`.
 */
@RunWith(AndroidJUnit4::class)
class BundleUploadTest {
    @get:Rule
    val permissions: GrantPermissionRule = GrantPermissionRule.grant(
        Manifest.permission.ACCESS_FINE_LOCATION,
        Manifest.permission.ACCESS_COARSE_LOCATION,
    )

    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val repository = (context.applicationContext as GfcApp).repository

    @Test
    fun aSignedBundleIsAcceptedByTheBackend() {
        val args = InstrumentationRegistry.getArguments()
        val booking = args.getString("bookingToken")
        val tripId = args.getString("tripIdHex")
        val deviceKey = args.getString("deviceKeyHex")
        assumeTrue("argumen bookingToken/tripIdHex/deviceKeyHex diperlukan", booking != null && tripId != null && deviceKey != null)

        if (!repository.isActivated) {
            val payload = ActivationPayload(
                version = 1,
                kind = repository.variant.kind,
                apiBaseUrl = args.getString("apiBaseUrl"),
                tripIdHex = tripId,
                volcanoCode = args.getString("volcanoCode") ?: "MAR",
                epochStart = null,
                epochEnd = null,
                bookingToken = booking,
                deviceKeyHex = deviceKey,
            )
            val activated = runBlocking { repository.activate(payload, booking, deviceKey, null) }
            assertTrue("aktivasi ke backend gagal: ${activated.exceptionOrNull()?.message}", activated.isSuccess)
        }

        val cert = repository.certificateJson()
        assumeTrue("sertifikat belum ada", cert != null)

        val argLat = args.getString("rxLat")?.toDoubleOrNull()
        val argLon = args.getString("rxLon")?.toDoubleOrNull()
        val fix = if (argLat != null && argLon != null) {
            argLat to argLon
        } else {
            LastLocation(context).current()
        }
        assumeTrue("emulator belum punya lokasi (adb emu geo fix / rxLat+rxLon)", fix != null)
        val (lat, lon) = fix!!

        val beacon = repository.beaconPacket()
        assertTrue("beacon 13 byte harus terbentuk", beacon != null && beacon.size == 13)

        val record = encodeObservation(
            ObservationRecordFfi(
                beacon = beacon!!,
                rxTime = (System.currentTimeMillis() / 1000).toUInt(),
                rxLatE7 = (lat * 10_000_000).roundToLong().toInt(),
                rxLonE7 = (lon * 10_000_000).roundToLong().toInt(),
                rssi = 0,
                flags = 0u,
            ),
        )
        assertTrue("rekaman harus 27 byte", record.size == 27)

        val deviceId = repository.identity.deviceId()
        val digest = DeviceSigner.bundleDigest(deviceId, 1, record)
        val signature = DeviceSigner.sign(repository.deviceKeys, digest)
        assertTrue("tanda tangan perangkat harus tersedia", signature != null)

        // The receipt is verified against the signer key from /sync, so sync first.
        val synced = runBlocking { repository.sync() }
        assertTrue("sinkronisasi gagal: ${synced.exceptionOrNull()?.message}", synced.isSuccess)

        val result = runBlocking {
            repository.apiUpload(cert!!, 1, record, signature!!, digest)
        }
        assertTrue("server harus menerima bundel: ${result.exceptionOrNull()?.message}", result.isSuccess)
        assertTrue("tanda terima harus terverifikasi", result.getOrThrow().startsWith("receipt-"))
    }
}
