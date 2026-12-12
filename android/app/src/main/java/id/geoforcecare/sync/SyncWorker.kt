package id.geoforcecare.sync

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import android.util.Log
import id.geoforcecare.GfcApp

/**
 * Pulls `/api/v1/gfc/sync`: active signed alerts (verified on device with
 * Ed25519), revocation status, and the root public key. Runs only after the
 * device has a certificate, so a fresh install does not retry forever.
 */
class SyncWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val repository = GfcApp.repository
        if (!repository.isActivated) return Result.success()

        return repository.sync().fold(
            onSuccess = { Result.success() },
            onFailure = { error ->
                Log.w(TAG, "Sinkronisasi gagal: ${error.message}")
                Result.retry()
            },
        )
    }

    companion object {
        private const val TAG = "GfcSync"
    }
}
