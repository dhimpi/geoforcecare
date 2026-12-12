package id.geoforcecare.mesh

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import java.util.concurrent.atomic.AtomicLong

/** What the UI needs to know about the local mesh node. */
data class MeshStatus(
    val running: Boolean = false,
    val mode: DutyMode = DutyMode.TREK,
    val peersSeen: Int = 0,
    val beaconsAdvertised: Long = 0,
    val bundlesReceived: Long = 0,
    val lastError: String? = null,
    val encoderReady: Boolean = false,
)

/**
 * Shared mesh state. The foreground service writes it; Compose reads it. Keeping
 * the counters here (rather than in the service) means the UI keeps working while
 * the service is restarting.
 */
object MeshController {
    private val _status = MutableStateFlow(MeshStatus())
    val status: StateFlow<MeshStatus> = _status

    private val advertised = AtomicLong(0)
    private val received = AtomicLong(0)
    private val peers = AtomicLong(0)

    fun setRunning(running: Boolean) {
        _status.value = _status.value.copy(running = running)
    }

    fun setMode(mode: DutyMode) {
        _status.value = _status.value.copy(mode = mode)
    }

    fun setEncoderReady(ready: Boolean, reason: String? = null) {
        _status.value = _status.value.copy(encoderReady = ready, lastError = reason)
    }

    fun onAdvertised() {
        _status.value = _status.value.copy(beaconsAdvertised = advertised.incrementAndGet())
    }

    fun onBundleReceived() {
        _status.value = _status.value.copy(bundlesReceived = received.incrementAndGet())
    }

    fun onPeer() {
        _status.value = _status.value.copy(peersSeen = peers.incrementAndGet().toInt())
    }
}
