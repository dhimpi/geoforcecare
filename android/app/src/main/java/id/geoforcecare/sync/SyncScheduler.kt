package id.geoforcecare.sync

import android.content.Context
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import java.util.concurrent.TimeUnit

/**
 * Network work is opportunistic: WorkManager drains bundles when connectivity
 * returns and pulls alerts on a schedule. The mesh service keeps working while
 * both wait.
 */
object SyncScheduler {
    private const val UPLOAD_PERIODIC = "gfc-upload-periodic"
    private const val UPLOAD_NOW = "gfc-upload-now"
    private const val SYNC_PERIODIC = "gfc-sync-periodic"
    private const val SYNC_NOW = "gfc-sync-now"

    fun schedulePeriodic(context: Context) {
        WorkManager.getInstance(context).enqueueUniquePeriodicWork(
            UPLOAD_PERIODIC,
            ExistingPeriodicWorkPolicy.KEEP,
            PeriodicWorkRequestBuilder<UploadWorker>(15, TimeUnit.MINUTES)
                .setConstraints(network())
                .build(),
        )
        WorkManager.getInstance(context).enqueueUniquePeriodicWork(
            SYNC_PERIODIC,
            ExistingPeriodicWorkPolicy.KEEP,
            PeriodicWorkRequestBuilder<SyncWorker>(15, TimeUnit.MINUTES)
                .setConstraints(network())
                .build(),
        )
    }

    fun uploadNow(context: Context) {
        WorkManager.getInstance(context).enqueueUniqueWork(
            UPLOAD_NOW,
            ExistingWorkPolicy.KEEP,
            OneTimeWorkRequestBuilder<UploadWorker>().setConstraints(network()).build(),
        )
    }

    fun syncNow(context: Context) {
        WorkManager.getInstance(context).enqueueUniqueWork(
            SYNC_NOW,
            ExistingWorkPolicy.KEEP,
            OneTimeWorkRequestBuilder<SyncWorker>().setConstraints(network()).build(),
        )
    }

    private fun network(): Constraints =
        Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()
}
