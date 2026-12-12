package id.geoforcecare.data

import android.content.Context
import android.os.BatteryManager
import android.util.Log
import id.geoforcecare.GfcApp
import id.geoforcecare.dtn.BundleDatabase
import id.geoforcecare.dtn.BundleStore
import id.geoforcecare.dtn.BundleSummary
import id.geoforcecare.ffi.deriveTripKey
import id.geoforcecare.ffi.verifySignedAlert
import id.geoforcecare.mesh.BeaconEncoder
import id.geoforcecare.mesh.BeaconEncoderFactory
import id.geoforcecare.mesh.BeaconFields
import id.geoforcecare.mesh.DisabledBeaconEncoder
import id.geoforcecare.sync.DeviceSigner
import id.geoforcecare.sync.GfcApi
import id.geoforcecare.sync.Hex
import id.geoforcecare.trust.DeviceIdentity
import id.geoforcecare.trust.DeviceKeyStore
import id.geoforcecare.trust.TripKeyStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.withContext

/** Local trip state; `null` means the device has not been activated for a trip. */
data class TripState(
    val bookingToken: String,
    val mountainName: String,
    val segNo: Int = 0,
    val offset: Int = 0,
    val moving: Boolean = false,
    val offTrail: Boolean = false,
    val sos: Boolean = false,
    val alertAck: Boolean = false,
    val batteryPercent: Int = 100,
)

/** A signed alert that passed Ed25519 verification on this device. */
data class VerifiedAlert(
    val alertId: String,
    val mode: String,
    val source: String,
    val volcanoCode: String,
    val levelText: String,
    val recommendationText: String,
    val expiresAt: Long,
    val receivedAt: Long,
)

/** Result of the last `/v1/gfc/sync`. */
data class SyncState(
    val serverTime: Long = 0,
    val mode: String? = null,
    val deviceStatus: String = "unknown",
    val alerts: Int = 0,
    val lastSyncAt: Long = 0,
    val error: String? = null,
)

class GfcRepository(context: Context) {
    private val appContext = context.applicationContext
    private val prefs = appContext.getSharedPreferences("gfc", Context.MODE_PRIVATE)

    val tripKeys = TripKeyStore(prefs)
    val deviceKeys = DeviceKeyStore()
    val identity = DeviceIdentity(prefs, deviceKeys)
    private val api = GfcApi()

    private val dao = BundleDatabase.get(appContext).bundles()
    val bundles = BundleStore(dao)

    private val _trip = MutableStateFlow<TripState?>(null)
    val trip: StateFlow<TripState?> = _trip

    private val _bundleSummary = MutableStateFlow(BundleSummary())
    val bundleSummary: StateFlow<BundleSummary> = _bundleSummary

    private val _alerts = MutableStateFlow<List<VerifiedAlert>>(emptyList())
    val alerts: StateFlow<List<VerifiedAlert>> = _alerts

    private val _sync = MutableStateFlow(SyncState())
    val sync: StateFlow<SyncState> = _sync

    @Volatile
    private var encoder: BeaconEncoder = BeaconEncoderFactory.fromTripKey(tripKeys.load())

    init {
        val storedToken = prefs.getString(KEY_BOOKING_TOKEN, null)
        val storedMountain = prefs.getString(KEY_MOUNTAIN, null)
        if (storedToken != null && storedMountain != null) {
            _trip.value = TripState(bookingToken = storedToken, mountainName = storedMountain)
        }
    }

    val isActivated: Boolean
        get() = prefs.getString(KEY_CERT, null) != null && tripKeys.hasKey()

    fun deviceIdHex(): String = identity.deviceIdHex()

    fun encoderReason(): String = (encoder as? DisabledBeaconEncoder)?.reason.orEmpty()

    fun isEncoderReady(): Boolean = encoder !is DisabledBeaconEncoder

    /**
     * Activates the device against the backend: registers the P-256 public key
     * with the booking token, then derives `K_trip` locally from the device key.
     * The device key itself is never sent to the server.
     */
    suspend fun activate(
        bookingToken: String,
        tripIdHex: String,
        deviceKeyHex: String,
        mountainName: String,
    ): Result<Unit> = withContext(Dispatchers.IO) {
        val tripId = Hex.decode(tripIdHex)
            ?: return@withContext Result.failure(IllegalArgumentException("Trip id harus hex"))
        val deviceKey = Hex.decode(deviceKeyHex)
            ?: return@withContext Result.failure(IllegalArgumentException("Device key harus hex"))
        if (tripId.size != 16) return@withContext Result.failure(IllegalArgumentException("Trip id harus 16 byte"))
        if (deviceKey.size != 16) return@withContext Result.failure(IllegalArgumentException("Device key harus 16 byte"))
        if (bookingToken.isBlank()) return@withContext Result.failure(IllegalArgumentException("Booking token kosong"))

        val publicKey = identity.publicKeyUncompressed()
            ?: return@withContext Result.failure(IllegalStateException("Keystore tidak tersedia"))

        val activation = api.activate(bookingToken.trim(), tripId, identity.deviceId(), publicKey)
        if (activation.isFailure) {
            return@withContext Result.failure(
                activation.exceptionOrNull() ?: IllegalStateException("Aktivasi gagal"),
            )
        }

        return@withContext runCatching {
            val value = activation.getOrThrow()
            val kTrip = deriveTripKey(deviceKey, tripId)
            tripKeys.save(kTrip)
            encoder = BeaconEncoderFactory.fromTripKey(kTrip)
            prefs.edit()
                .putString(KEY_BOOKING_TOKEN, bookingToken.trim())
                .putString(KEY_MOUNTAIN, mountainName.trim().ifEmpty { "Gunung" })
                .putString(KEY_TRIP_ID, Hex.encode(tripId))
                .putString(KEY_CERT, value.certJson)
                .putString(KEY_REGION_ID, value.regionId)
                .apply()
            _trip.value = TripState(
                bookingToken = bookingToken.trim(),
                mountainName = mountainName.trim().ifEmpty { "Gunung" },
            )
        }
    }

    fun deactivateTrip() {
        tripKeys.clear()
        encoder = BeaconEncoderFactory.fromTripKey(null)
        prefs.edit()
            .remove(KEY_BOOKING_TOKEN)
            .remove(KEY_MOUNTAIN)
            .remove(KEY_TRIP_ID)
            .remove(KEY_CERT)
            .remove(KEY_REGION_ID)
            .apply()
        _trip.value = null
    }

    fun setSos(sos: Boolean) {
        _trip.value = _trip.value?.copy(sos = sos)
    }

    fun setAlertAck(ack: Boolean) {
        _trip.value = _trip.value?.copy(alertAck = ack)
    }

    fun setSegment(segNo: Int, offset: Int, offTrail: Boolean, moving: Boolean) {
        _trip.value = _trip.value?.copy(
            segNo = segNo.coerceIn(0, 1023),
            offset = offset.coerceIn(0, 63),
            offTrail = offTrail,
            moving = moving,
        )
    }

    /** The 13-byte advertisement for `now`, or null when the trip is not ready. */
    fun beaconPacket(nowSeconds: Long = System.currentTimeMillis() / 1000): ByteArray? {
        val trip = _trip.value ?: return null
        if (!isEncoderReady()) return null
        val batteryPercent = batteryPercent()
        _trip.value = trip.copy(batteryPercent = batteryPercent)
        val epoch = encoder.epochOf(nowSeconds)
        val fields = BeaconFields(
            segNo = trip.segNo,
            offset = trip.offset,
            sos = trip.sos,
            moving = trip.moving,
            offTrail = trip.offTrail,
            alertAck = trip.alertAck,
            batteryLevel = (batteryPercent * 7 / 100).coerceIn(0, 7),
            minute = encoder.minuteOf(nowSeconds),
        )
        return encoder.encode(epoch, fields)
    }

    suspend fun recordBeaconObservation(peerAddress: String, packet: ByteArray) {
        bundles.add(kind = OBSERVATION_KIND, payload = packet)
        refreshBundles()
    }

    suspend fun storeIncomingBundle(payload: ByteArray) {
        bundles.add(kind = OTHER_KIND, payload = payload)
        refreshBundles()
    }

    suspend fun summaryVector(): ByteArray = bundles.summaryVector()

    suspend fun refreshBundles() {
        bundles.purgeExpired()
        _bundleSummary.value = bundles.summary()
    }

    fun batteryPercent(): Int {
        val manager = appContext.getSystemService(BatteryManager::class.java) ?: return 0
        return manager.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY).coerceIn(0, 100)
    }

    // ---- backend: sync and alert verification --------------------------------

    /** Certificate JSON issued at activation; required for `/sync` and uploads. */
    fun certificateJson(): String? = prefs.getString(KEY_CERT, null)

    /** Uploads one signed bundle and returns a receipt identifier for the store. */
    suspend fun apiUpload(
        certJson: String,
        batchSeq: Long,
        records: ByteArray,
        signature: ByteArray,
    ): Result<String> = withContext(Dispatchers.IO) {
        api.uploadBundle(certJson, batchSeq, records, signature).mapCatching { result ->
            result.merkleRootHex?.takeIf { it.isNotBlank() } ?: "receipt-$batchSeq"
        }
    }

    /** Device key is never stored; only used once at activation. */
    fun tripIdHex(): String? = prefs.getString(KEY_TRIP_ID, null)

    /**
     * Calls `GET /v1/gfc/sync`, then verifies each alert's Ed25519 signature with
     * the shared codec. Alerts that fail verification never reach the UI.
     * Returns the count of verified alerts.
     */
    suspend fun sync(): Result<Int> = withContext(Dispatchers.IO) {
        certificateJson() ?: return@withContext Result.failure(IllegalStateException("Perangkat belum aktivasi"))

        val deviceId = identity.deviceId()
        val timestamp = System.currentTimeMillis() / 1000
        val signature = DeviceSigner.sign(deviceKeys, DeviceSigner.syncPayload(deviceId, timestamp))
            ?: return@withContext Result.failure(IllegalStateException("Tanda tangan perangkat gagal"))

        val response = api.sync(deviceId, signature)
        if (response.isFailure) {
            val message = response.exceptionOrNull()?.message ?: "Sinkronisasi gagal"
            _sync.value = _sync.value.copy(error = message, lastSyncAt = timestamp)
            return@withContext Result.failure(IllegalStateException(message))
        }

        val sync = response.getOrThrow()
        val rootKey = sync.rootPublicKey
            ?: Hex.decode(prefs.getString(KEY_ROOT_KEY, null).orEmpty())
            ?: return@withContext Result.failure(IllegalStateException("Kunci akar belum diterima"))
        prefs.edit().putString(KEY_ROOT_KEY, Hex.encode(rootKey)).apply()

        // Alerts are signed by the EWS/receipt key; `/sync` carries it explicitly.
        val signerKey = sync.signerPublicKey
            ?: Hex.decode(prefs.getString(KEY_SIGNER_KEY, null).orEmpty())
            ?: return@withContext Result.failure(IllegalStateException("Kunci penanda tangan belum diterima"))
        prefs.edit().putString(KEY_SIGNER_KEY, Hex.encode(signerKey)).apply()

        val now = System.currentTimeMillis() / 1000
        Log.i(TAG, "sync: signer=${Hex.encode(signerKey)} alerts=${sync.signedAlertsJson.size} mode=${sync.mode}")
        val verified = sync.signedAlertsJson.mapNotNull { json ->
            runCatching {
                val verdict = verifySignedAlert(
                    signerKey,
                    json,
                    now.toULong(),
                    sync.mode,
                    MAX_CLOCK_SKEW_SECS.toULong(),
                )
                VerifiedAlert(
                    alertId = verdict.alertId,
                    mode = verdict.mode,
                    source = verdict.source,
                    volcanoCode = verdict.volcanoCode,
                    levelText = verdict.levelText,
                    recommendationText = verdict.recommendationText,
                    expiresAt = verdict.expiresAt.toLong(),
                    receivedAt = now,
                )
            }.onFailure { Log.w(TAG, "Peringatan ditolak: ${it.message}") }.getOrNull()
        }

        _alerts.value = verified.sortedByDescending { it.receivedAt }
        _sync.value = SyncState(
            serverTime = sync.serverTime,
            mode = sync.mode,
            deviceStatus = sync.deviceStatus,
            alerts = verified.size,
            lastSyncAt = now,
            error = null,
        )
        Result.success(verified.size)
    }

    companion object {
        private const val TAG = "GfcRepository"
        private const val KEY_BOOKING_TOKEN = "booking_token"
        private const val KEY_MOUNTAIN = "mountain_name"
        private const val KEY_TRIP_ID = "trip_id"
        private const val KEY_CERT = "device_cert"
        private const val KEY_REGION_ID = "region_id"
        private const val KEY_ROOT_KEY = "root_public_key"
        private const val KEY_SIGNER_KEY = "alert_signer_public_key"
        private const val OBSERVATION_KIND = "POSITION"
        private const val OTHER_KIND = "OTHER"
        private const val MAX_CLOCK_SKEW_SECS = 300L

        fun get(): GfcRepository = GfcApp.repository
    }
}
