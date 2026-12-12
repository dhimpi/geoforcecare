package id.geoforcecare.mesh

import android.util.Log
import id.geoforcecare.ffi.BeaconFieldsRecord
import id.geoforcecare.ffi.TripBeaconKeys

/**
 * Text-free wrapper around the shared codec. Android never reimplements the
 * beacon cryptography (CLAUDE.md §8): the 13-byte packet comes from
 * `gfc-protocol` through `gfc-ffi`, the same code the server verifies with.
 */
data class BeaconFields(
    val segNo: Int,
    val offset: Int,
    val sos: Boolean,
    val moving: Boolean,
    val offTrail: Boolean,
    val alertAck: Boolean,
    val batteryLevel: Int,
    val minute: Int,
)

interface BeaconEncoder {
    /** Epoch (15-minute) index for a Unix second, as the protocol defines it. */
    fun epochOf(unixSeconds: Long): Long

    /** Minute inside the epoch, 0–14. */
    fun minuteOf(unixSeconds: Long): Int

    /** 13-byte beacon, or null when the fields are outside protocol ranges. */
    fun encode(epoch: Long, fields: BeaconFields): ByteArray?

    /** Rotating pseudonym for the epoch; never leaves the device in clear text. */
    fun pseudonym(epoch: Long): Long
}

/**
 * Fail-closed stand-in used before a trip is activated. It still exposes the
 * epoch arithmetic so the UI can show when the next pseudonym rotation happens.
 */
class DisabledBeaconEncoder(val reason: String) : BeaconEncoder {
    override fun epochOf(unixSeconds: Long): Long = Math.floorDiv(unixSeconds, EPOCH_SECONDS)
    override fun minuteOf(unixSeconds: Long): Int = ((unixSeconds % EPOCH_SECONDS) / 60).toInt()
    override fun encode(epoch: Long, fields: BeaconFields): ByteArray? = null
    override fun pseudonym(epoch: Long): Long = 0L
}

object BeaconEncoderFactory {
    private const val TAG = "GfcBeacon"

    fun fromTripKey(tripKey: ByteArray?): BeaconEncoder {
        if (tripKey == null || tripKey.size != 32) {
            return DisabledBeaconEncoder("Kunci perjalanan belum ada (aktivasi perangkat belum selesai)")
        }
        return try {
            FfiBeaconEncoder(TripBeaconKeys.fromTripKey(tripKey))
        } catch (error: Exception) {
            Log.w(TAG, "Kunci perjalanan ditolak codec", error)
            DisabledBeaconEncoder("Kunci perjalanan ditolak codec")
        }
    }
}

private const val EPOCH_SECONDS = 900L

class FfiBeaconEncoder(private val keys: TripBeaconKeys) : BeaconEncoder {
    override fun epochOf(unixSeconds: Long): Long = id.geoforcecare.ffi.epochOf(unixSeconds.toULong()).toLong()

    override fun minuteOf(unixSeconds: Long): Int =
        id.geoforcecare.ffi.minuteOf(unixSeconds.toULong()).toInt()

    override fun encode(epoch: Long, fields: BeaconFields): ByteArray? = try {
        keys.encode(
            epoch.toULong(),
            BeaconFieldsRecord(
                segNo = fields.segNo.toUShort(),
                offset = fields.offset.toUByte(),
                sos = fields.sos,
                moving = fields.moving,
                offTrail = fields.offTrail,
                alertAck = fields.alertAck,
                batteryLevel = fields.batteryLevel.toUByte(),
                minute = fields.minute.toUByte(),
            ),
        )
    } catch (error: Exception) {
        Log.w("GfcBeacon", "encode ditolak: ${error.message}")
        null
    }

    override fun pseudonym(epoch: Long): Long = keys.pseudonym(epoch.toULong()).toLong()
}
