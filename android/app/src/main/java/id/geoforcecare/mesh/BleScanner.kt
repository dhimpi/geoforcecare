package id.geoforcecare.mesh

import android.annotation.SuppressLint
import android.bluetooth.BluetoothManager
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.Context
import android.util.Log

/**
 * Scans for GFC beacons. Android forces `SCAN_MODE_LOW_POWER` while the app is not
 * in the foreground (CLAUDE.md §3), which is why the scan always runs inside
 * [MeshService] with a foreground notification.
 */
class BleScanner(
    context: Context,
    private val onBeacon: (address: String, packet: ByteArray) -> Unit,
    private val onEwsFragment: (address: String, payload: ByteArray) -> Unit = { _, _ -> },
) {
    private val adapter = context.getSystemService(BluetoothManager::class.java)?.adapter
    private var scanning = false

    @SuppressLint("MissingPermission")
    fun start() {
        if (scanning) return
        val scanner = adapter?.bluetoothLeScanner ?: return

        // Defaults (CALLBACK_TYPE_ALL_MATCHES, MATCH_MODE_STICKY, reportDelay 0)
        // already match what GFC needs. Setting them explicitly breaks scanning on
        // some OEM stacks: Huawei/EMUI rejects a ScanSettings built with
        // setCallbackType by throwing "Need BLUETOOTH_PRIVILEGED" asynchronously
        // after registration, so the scan silently never delivers a result.
        val settings = ScanSettings.Builder()
            .setScanMode(ScanSettings.SCAN_MODE_LOW_POWER)
            .build()

        scanning = true
        try {
            scanner.startScan(emptyList(), settings, callback)
        } catch (e: SecurityException) {
            scanning = false
            Log.w(TAG, "startScan ditolak, mencoba pengaturan bawaan", e)
            try {
                scanner.startScan(callback)
                scanning = true
            } catch (second: SecurityException) {
                Log.w(TAG, "startScan gagal total", second)
            }
        }
    }

    @SuppressLint("MissingPermission")
    fun stop() {
        if (!scanning) return
        adapter?.bluetoothLeScanner?.stopScan(callback)
        scanning = false
    }

    private val callback = object : ScanCallback() {
        override fun onScanResult(callbackType: Int, result: ScanResult) {
            val payload = result.scanRecord?.getManufacturerSpecificData(BleAdvertiser.COMPANY_ID) ?: return
            when (payload.size) {
                BleAdvertiser.BEACON_BYTES -> onBeacon(result.device.address, payload)
                BleAdvertiser.EWS_FRAGMENT_BYTES -> onEwsFragment(result.device.address, payload)
            }
        }

        override fun onScanFailed(errorCode: Int) {
            scanning = false
            Log.w(TAG, "Scan gagal: $errorCode")
        }
    }

    companion object {
        private const val TAG = "GfcScan"
    }
}
