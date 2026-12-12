package id.geoforcecare.mesh

import android.annotation.SuppressLint
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattServer
import android.bluetooth.BluetoothGattServerCallback
import android.bluetooth.BluetoothGattService
import android.bluetooth.BluetoothManager
import android.content.Context
import android.util.Log
import java.util.UUID

/**
 * GATT surface for the bundle exchange (CLAUDE.md §8).
 *
 * - `SUMMARY` (read): the peer's Bloom filter of bundle ids.
 * - `BUNDLE` (write): one bundle payload per write; the receiver stores it in the
 *   DTN store, and spray-and-wait decides whether it is forwarded again.
 *
 * Advertising carries only the 13-byte beacon, so the (larger) bundle transfer
 * happens over GATT after the two nodes have seen each other.
 */
class GattBundleServer(
    private val context: Context,
    private val onBundle: (ByteArray) -> Unit,
) {
    private val manager = context.getSystemService(BluetoothManager::class.java)
    private var server: BluetoothGattServer? = null
    private var summaryValue = ByteArray(0)

    @SuppressLint("MissingPermission")
    fun start() {
        if (server != null) return
        val gattServer = manager?.openGattServer(context, callback) ?: return

        val service = BluetoothGattService(SERVICE_UUID, BluetoothGattService.SERVICE_TYPE_PRIMARY)

        val summary = BluetoothGattCharacteristic(
            SUMMARY_UUID,
            BluetoothGattCharacteristic.PROPERTY_READ,
            BluetoothGattCharacteristic.PERMISSION_READ,
        )
        val bundle = BluetoothGattCharacteristic(
            BUNDLE_UUID,
            BluetoothGattCharacteristic.PROPERTY_WRITE,
            BluetoothGattCharacteristic.PERMISSION_WRITE,
        )
        service.addCharacteristic(summary)
        service.addCharacteristic(bundle)
        gattServer.addService(service)
        server = gattServer
    }

    /** Refresh what a peer gets when it reads the summary characteristic. */
    fun updateSummary(filter: ByteArray) {
        summaryValue = filter
    }

    @SuppressLint("MissingPermission")
    fun stop() {
        server?.close()
        server = null
    }

    private val callback = object : BluetoothGattServerCallback() {
        @SuppressLint("MissingPermission")
        override fun onCharacteristicReadRequest(
            device: BluetoothDevice,
            requestId: Int,
            offset: Int,
            characteristic: BluetoothGattCharacteristic,
        ) {
            if (characteristic.uuid != SUMMARY_UUID) {
                server?.sendResponse(device, requestId, BluetoothGatt.GATT_FAILURE, offset, null)
                return
            }
            val slice = summaryValue.copyOfRange(offset.coerceAtMost(summaryValue.size), summaryValue.size)
            server?.sendResponse(device, requestId, BluetoothGatt.GATT_SUCCESS, offset, slice)
        }

        override fun onCharacteristicWriteRequest(
            device: BluetoothDevice,
            requestId: Int,
            characteristic: BluetoothGattCharacteristic,
            preparedWrite: Boolean,
            responseNeeded: Boolean,
            offset: Int,
            value: ByteArray?,
        ) {
            if (characteristic.uuid != BUNDLE_UUID || value == null) {
                if (responseNeeded) {
                    server?.sendResponse(device, requestId, BluetoothGatt.GATT_FAILURE, offset, null)
                }
                return
            }
            if (!preparedWrite) {
                try {
                    onBundle(value)
                } catch (error: Exception) {
                    Log.w(TAG, "Bundel ditolak", error)
                }
            }
            if (responseNeeded) {
                server?.sendResponse(device, requestId, BluetoothGatt.GATT_SUCCESS, offset, null)
            }
        }
    }

    companion object {
        private const val TAG = "GfcGatt"

        /** Base UUID for the GFC exchange service; generated once, kept stable. */
        val SERVICE_UUID: UUID = UUID.fromString("6d2f0001-9c3a-4f28-9a5b-6a1d3f7c8e01")
        val SUMMARY_UUID: UUID = UUID.fromString("6d2f0001-9c3a-4f28-9a5b-6a1d3f7c8e02")
        val BUNDLE_UUID: UUID = UUID.fromString("6d2f0001-9c3a-4f28-9a5b-6a1d3f7c8e03")
    }
}
