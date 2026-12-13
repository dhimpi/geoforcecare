package id.geoforcecare.sync

import android.content.Context
import android.util.Log
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import id.geoforcecare.GfcApp
import id.geoforcecare.ffi.ObservationRecordFfi
import id.geoforcecare.ffi.bundleSigningPayload
import id.geoforcecare.ffi.encodeObservation
import kotlin.math.roundToLong

/**
 * Uploads pending beacons as one signed bundle of 27-byte observation records
 * (`POST /api/v1/gfc/bundles`), then keeps them until the server returns a
 * receipt. The relay coordinates come from the phone's last known fix; without
 * a fix the batch waits instead of inventing a position.
 */
class UploadWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val repository = GfcApp.repository
        val cert = repository.certificateJson()
        if (cert == null) return Result.success()

        val pending = repository.bundles.pending(limit = MAX_BATCH)
        if (pending.isEmpty()) return Result.success()

        val fix = LastLocation(applicationContext).current() ?: run {
            Log.i(TAG, "Belum ada lokasi relay; unggahan ditunda")
            return Result.retry()
        }

        val records = java.io.ByteArrayOutputStream()
        val uploadable = mutableListOf<String>()
        for (bundle in pending) {
            val record = when (bundle.payload.size) {
                BEACON_LEN -> encodeObservation(
                    ObservationRecordFfi(
                        beacon = bundle.payload,
                        rxTime = (bundle.createdAt / 1000).toUInt(),
                        rxLatE7 = (fix.first * 10_000_000).roundToLong().toInt(),
                        rxLonE7 = (fix.second * 10_000_000).roundToLong().toInt(),
                        rssi = 0,
                        flags = 0u,
                    ),
                )
                // A KRB node stores 27-byte records it received from a hiker over
                // GATT; those are already in wire format.
                RECORD_LEN -> bundle.payload
                else -> continue
            }
            records.write(record)
            uploadable.add(bundle.id)
        }

        val raw = records.toByteArray()
        if (raw.isEmpty()) return Result.success()

        val deviceId = repository.identity.deviceId()
        val batchSeq = nextBatchSeq()
        val digest = bundleSigningPayload(deviceId, batchSeq.toULong(), raw)
        val signature = DeviceSigner.sign(repository.deviceKeys, digest) ?: run {
            Log.w(TAG, "Tanda tangan perangkat tidak tersedia")
            return Result.retry()
        }

        val result = repository.apiUpload(cert, batchSeq, raw, signature, digest)
        return result.fold(
            onSuccess = { receipt ->
                repository.bundles.markUploaded(uploadable, receipt)
                repository.refreshBundles()
                Result.success()
            },
            onFailure = { error ->
                Log.w(TAG, "Unggahan gagal: ${error.message}")
                Result.retry()
            },
        )
    }

    private fun nextBatchSeq(): Long {
        val prefs = applicationContext.getSharedPreferences("gfc", Context.MODE_PRIVATE)
        val next = prefs.getLong("bundle_batch_seq", 0) + 1
        prefs.edit().putLong("bundle_batch_seq", next).apply()
        return next
    }

    companion object {
        private const val TAG = "GfcUpload"
        private const val MAX_BATCH = 50
        private const val BEACON_LEN = 13
        private const val RECORD_LEN = 27
    }
}
