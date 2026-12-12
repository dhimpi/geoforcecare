package id.geoforcecare

import android.app.Application
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.device.Notifications
import id.geoforcecare.sync.SyncScheduler

/**
 * Single process-wide container. GFC keeps no dependency-injection framework: the
 * app has one repository, and services read it through [Gfc.repository].
 */
class GfcApp : Application() {
    lateinit var repository: GfcRepository
        private set

    override fun onCreate() {
        super.onCreate()
        instance = this
        repository = GfcRepository(this)
        Notifications.createChannels(this)
        SyncScheduler.schedulePeriodic(this)
    }

    companion object {
        private lateinit var instance: GfcApp

        val repository: GfcRepository
            get() = instance.repository
    }
}
