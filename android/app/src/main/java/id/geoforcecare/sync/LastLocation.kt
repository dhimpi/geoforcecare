package id.geoforcecare.sync

import android.annotation.SuppressLint
import android.content.Context
import android.location.Location
import android.location.LocationManager
import android.os.Build
import android.os.CancellationSignal
import androidx.core.content.ContextCompat
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * The relay's own coordinates for each observation record.
 *
 * Uploads must carry the relay position, so a stale last-known fix is fine but
 * a missing one is not: when the device has never had a fix we ask for a single
 * current location instead of silently dropping the upload.
 */
class LastLocation(private val context: Context) {
    private val manager = context.getSystemService(LocationManager::class.java)

    @SuppressLint("MissingPermission")
    fun current(timeoutMs: Long = 5_000): Pair<Double, Double>? {
        val service = manager ?: return null
        val providers = runCatching { service.getProviders(true) }.getOrNull().orEmpty()

        for (provider in providers) {
            val fix = runCatching { service.getLastKnownLocation(provider) }.getOrNull() ?: continue
            return fix.latitude to fix.longitude
        }

        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return null
        val provider = providers.firstOrNull { it == LocationManager.GPS_PROVIDER }
            ?: providers.firstOrNull { it == LocationManager.NETWORK_PROVIDER }
            ?: return null

        val latch = CountDownLatch(1)
        val signal = CancellationSignal()
        var found: Location? = null
        runCatching {
            service.getCurrentLocation(provider, signal, ContextCompat.getMainExecutor(context)) { fix ->
                found = fix
                latch.countDown()
            }
        }.onFailure { latch.countDown() }
        latch.await(timeoutMs, TimeUnit.MILLISECONDS)
        signal.cancel()
        return found?.let { it.latitude to it.longitude }
    }
}
