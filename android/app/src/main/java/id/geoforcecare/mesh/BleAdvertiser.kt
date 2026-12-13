package id.geoforcecare.mesh

import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.bluetooth.le.AdvertiseCallback
import android.bluetooth.le.AdvertiseData
import android.bluetooth.le.AdvertiseSettings
import android.content.Context
import android.util.Log

/**
 * Advertises the 13-byte beacon as BLE Manufacturer Specific Data with the test
 * company id 0xFFFF (CLAUDE.md §6.1). The small company id puts the packet inside
 * the 31-byte legacy advertising limit; a production build would use an assigned
 * Bluetooth SIG id (roadmap).
 */
class BleAdvertiser(context: Context) {
    private val adapter: BluetoothAdapter? =
        context.getSystemService(BluetoothManager::class.java)?.adapter
    private var running = false

    @SuppressLint("MissingPermission")
    fun start(packet: ByteArray, onStarted: () -> Unit) {
        if (packet.size != BEACON_BYTES || running) return
        startRaw(packet, onStarted)
    }

    /**
     * Advertises any manufacturer payload (13-byte beacon or 12-byte indexed EWS
     * fragment). The company id is the test id 0xFFFF.
     */
    @SuppressLint("MissingPermission")
    fun startRaw(payload: ByteArray, onStarted: () -> Unit) {
        if (payload.isEmpty() || running) return
        val advertiser = adapter?.bluetoothLeAdvertiser ?: return

        val settings = AdvertiseSettings.Builder()
            .setAdvertiseMode(AdvertiseSettings.ADVERTISE_MODE_LOW_POWER)
            .setTxPowerLevel(AdvertiseSettings.ADVERTISE_TX_POWER_MEDIUM)
            .setConnectable(true)
            .setTimeout(0)
            .build()

        val data = AdvertiseData.Builder()
            .addManufacturerData(COMPANY_ID, payload)
            .setIncludeDeviceName(false)
            .setIncludeTxPowerLevel(false)
            .build()

        running = true
        advertiser.startAdvertising(settings, data, object : AdvertiseCallback() {
            override fun onStartSuccess(settingsInEffect: AdvertiseSettings?) {
                onStarted()
            }

            override fun onStartFailure(errorCode: Int) {
                running = false
                Log.w(TAG, "Advertise gagal: $errorCode")
            }
        })
    }

    @SuppressLint("MissingPermission")
    fun stop() {
        if (!running) return
        adapter?.bluetoothLeAdvertiser?.stopAdvertising(object : AdvertiseCallback() {})
        running = false
    }

    companion object {
        const val COMPANY_ID = 0xFFFF
        const val BEACON_BYTES = 13
        /** Index byte + 11-byte EWS fragment. */
        const val EWS_FRAGMENT_BYTES = 12
        private const val TAG = "GfcAdvertise"
    }
}
