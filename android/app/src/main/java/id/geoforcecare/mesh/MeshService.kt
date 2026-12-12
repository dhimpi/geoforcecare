package id.geoforcecare.mesh

import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.ServiceCompat
import id.geoforcecare.GfcApp
import id.geoforcecare.device.Notifications
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * Foreground mesh node. It owns the duty-cycle loop: advertise the beacon, scan
 * for peers, serve the GATT bundle exchange, then sleep for the mode's pause.
 *
 * The OS forces low-power scanning when the app is not in the foreground
 * (CLAUDE.md §3), so this service is the only place the radio is used.
 */
class MeshService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val cycleLock = Mutex()
    private var loop: Job? = null

    private lateinit var advertiser: BleAdvertiser
    private lateinit var scanner: BleScanner
    private lateinit var gatt: GattBundleServer

    /** Set from Settings; overrides the automatic state machine when non-null. */
    private var manualMode: DutyMode? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        advertiser = BleAdvertiser(this)
        scanner = BleScanner(
            this,
            onBeacon = { address, packet -> onBeacon(address, packet) },
            onEwsFragment = { address, payload -> onEwsFragment(address, payload) },
        )
        gatt = GattBundleServer(this) { payload ->
            scope.launch { GfcApp.repository.storeIncomingBundle(payload) }
        }
        gatt.start()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                stopSelf()
                return START_NOT_STICKY
            }

            ACTION_SET_MODE -> {
                manualMode = intent.getStringExtra(EXTRA_MODE)?.let { name ->
                    DutyMode.entries.firstOrNull { it.name == name }
                }
                return START_STICKY
            }
        }

        startAsForeground()
        if (loop == null) loop = scope.launch { runDutyCycle() }
        MeshController.setRunning(true)
        return START_STICKY
    }

    private fun startAsForeground() {
        val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE or
                ServiceInfo.FOREGROUND_SERVICE_TYPE_LOCATION
        } else {
            0
        }
        ServiceCompat.startForeground(
            this,
            Notifications.MESH_NOTIFICATION_ID,
            Notifications.meshNotification(this, getString(id.geoforcecare.R.string.mesh_notification_text)),
            type,
        )
    }

    private suspend fun runDutyCycle() {
        while (scope.isActive) {
            val repository = GfcApp.repository
            val mode = manualMode ?: DutyMode.TREK
            MeshController.setMode(mode)

            if (repository.isRevoked) {
                MeshController.setEncoderReady(false, "Sertifikat perangkat dicabut; pemancar dan relay dimatikan")
                advertiser.stop()
                scanner.stop()
                delay(REVOKED_PAUSE_MS)
                continue
            }

            val packet = repository.beaconPacket()
            MeshController.setEncoderReady(
                packet != null || !repository.isHiker,
                if (packet == null && repository.isHiker) repository.encoderReason() else null,
            )

            cycleLock.withLock {
                if (packet != null) {
                    advertiser.start(packet) { MeshController.onAdvertised() }
                }
                scanner.start()
                val radioWindow = maxOf(mode.advertiseWindowMs, mode.scanWindowMs)
                val ewsFragments = if (!repository.isHiker) repository.ewsBroadcastFragments() else emptyList()
                if (packet == null && ewsFragments.isNotEmpty()) {
                    // KRB has no trip beacon; it offers the verified EWS payload
                    // one 11-byte fragment at a time (index byte + fragment).
                    for (fragment in ewsFragments) {
                        advertiser.startRaw(fragment) { MeshController.onAdvertised() }
                        delay(EWS_FRAGMENT_WINDOW_MS)
                        advertiser.stop()
                        if (!scope.isActive) break
                    }
                } else {
                    delay(radioWindow)
                }
                advertiser.stop()
                scanner.stop()
            }

            refreshSummary()
            delay(mode.pauseMs)
        }
    }

    private suspend fun refreshSummary() {
        runCatching { GfcApp.repository.summaryVector() }.onSuccess { gatt.updateSummary(it) }
    }

    private fun onBeacon(address: String, packet: ByteArray) {
        if (!GfcApp.repository.isHiker) return
        MeshController.onPeer()
        // The beacon itself is an observation; the server verifies the MAC. The
        // node stores it as a bundle so it survives loss of signal.
        scope.launch { GfcApp.repository.recordBeaconObservation(address, packet) }
    }

    private fun onEwsFragment(address: String, payload: ByteArray) {
        scope.launch { GfcApp.repository.onEwsFragment(address, payload) }
    }

    override fun onDestroy() {
        advertiser.stop()
        scanner.stop()
        gatt.stop()
        loop?.cancel()
        scope.cancel()
        MeshController.setRunning(false)
        super.onDestroy()
    }

    companion object {
        const val ACTION_STOP = "id.geoforcecare.action.STOP"
        const val ACTION_SET_MODE = "id.geoforcecare.action.SET_MODE"
        const val EXTRA_MODE = "mode"
        private const val EWS_FRAGMENT_WINDOW_MS = 1_200L
        private const val REVOKED_PAUSE_MS = 30_000L

        fun start(context: Context) {
            context.startForegroundService(Intent(context, MeshService::class.java))
        }

        fun stop(context: Context) {
            context.startService(Intent(context, MeshService::class.java).setAction(ACTION_STOP))
        }

        fun setMode(context: Context, mode: DutyMode) {
            context.startService(
                Intent(context, MeshService::class.java)
                    .setAction(ACTION_SET_MODE)
                    .putExtra(EXTRA_MODE, mode.name),
            )
        }
    }
}
