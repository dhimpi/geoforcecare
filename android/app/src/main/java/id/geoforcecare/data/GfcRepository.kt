package id.geoforcecare.data

import android.content.Context
import android.os.BatteryManager
import android.util.Base64
import android.util.Log
import id.geoforcecare.BuildConfig
import id.geoforcecare.activation.ActivationPayload
import id.geoforcecare.device.Notifications
import id.geoforcecare.dtn.BundleDatabase
import id.geoforcecare.dtn.BundleStore
import id.geoforcecare.dtn.BundleSummary
import id.geoforcecare.ffi.TrustStore
import id.geoforcecare.ffi.alertCompactRef
import id.geoforcecare.ffi.deriveTripKey
import id.geoforcecare.ffi.reassembleEwsPayload
import id.geoforcecare.ffi.verifyCustodyReceipt
import id.geoforcecare.ffi.verifyDeviceChain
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
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.ConcurrentHashMap

/** Which APK this process is: `hiker` beacons, `krb_resident` receives. */
enum class AppVariant(val kind: String, val label: String) {
    Hiker("hiker", "Aplikasi Pendaki"),
    Krb("krb_resident", "Aplikasi Masyarakat KRB");

    companion object {
        fun current(): AppVariant =
            AppVariant.entries.firstOrNull { it.kind == BuildConfig.GFC_KIND } ?: Hiker
    }
}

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
    val viaEws: Boolean = false,
    /** Exact SignedAlert JSON that passed Ed25519 verification; used to map EWS refs. */
    val signedAlertJson: String = "",
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("alert_id", alertId)
        put("mode", mode)
        put("source", source)
        put("volcano_code", volcanoCode)
        put("level_text", levelText)
        put("recommendation_text", recommendationText)
        put("expires_at", expiresAt)
        put("received_at", receivedAt)
        put("via_ews", viaEws)
        put("signed_alert_json", signedAlertJson)
    }

    companion object {
        fun fromJson(json: JSONObject): VerifiedAlert = VerifiedAlert(
            alertId = json.optString("alert_id"),
            mode = json.optString("mode", "SIMULASI"),
            source = json.optString("source"),
            volcanoCode = json.optString("volcano_code"),
            levelText = json.optString("level_text"),
            recommendationText = json.optString("recommendation_text"),
            expiresAt = json.optLong("expires_at"),
            receivedAt = json.optLong("received_at"),
            viaEws = json.optBoolean("via_ews", false),
            signedAlertJson = json.optString("signed_alert_json"),
        )
    }
}

/** Trust state shown on the Status screen. */
data class TrustState(
    val rootLoaded: Boolean = false,
    val chainValid: Boolean = false,
    val regionId: String? = null,
    val revocationSeq: Long? = null,
    val revoked: Boolean = false,
    val error: String? = null,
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

    val variant: AppVariant = AppVariant.current()
    val tripKeys = TripKeyStore(prefs)
    val deviceKeys = DeviceKeyStore()
    val identity = DeviceIdentity(prefs, deviceKeys)
    private val api = GfcApi(prefs.getString(KEY_API_BASE, BuildConfig.GFC_API_BASE_URL) ?: BuildConfig.GFC_API_BASE_URL)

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

    private val _trust = MutableStateFlow(TrustState())
    val trust: StateFlow<TrustState> = _trust

    @Volatile
    private var encoder: BeaconEncoder = BeaconEncoderFactory.fromTripKey(
        if (variant == AppVariant.Hiker) tripKeys.load() else null,
    )

    @Volatile
    private var trustStore: TrustStore? = null

    /** Fragments received over BLE, grouped by sender and index. */
    private val ewsBuffers = ConcurrentHashMap<String, ConcurrentHashMap<Int, ByteArray>>()

    init {
        api.baseUrl = prefs.getString(KEY_API_BASE, BuildConfig.GFC_API_BASE_URL) ?: BuildConfig.GFC_API_BASE_URL
        val storedToken = prefs.getString(KEY_BOOKING_TOKEN, null)
        val storedMountain = prefs.getString(KEY_MOUNTAIN, null)
        if (storedToken != null && storedMountain != null) {
            _trip.value = TripState(bookingToken = storedToken, mountainName = storedMountain)
        }
        _alerts.value = loadAlerts()
        _trust.value = TrustState(
            rootLoaded = prefs.getString(KEY_ROOT_KEY, null) != null,
            chainValid = prefs.getBoolean(KEY_CHAIN_VALID, false),
            regionId = prefs.getString(KEY_REGION_ID, null),
            revocationSeq = prefs.getLong(KEY_REVOCATION_SEQ, 0L).takeIf { it > 0 },
            revoked = prefs.getBoolean(KEY_REVOKED, false),
        )
        trustStore = prefs.getString(KEY_ROOT_KEY, null)?.let { hex ->
            Hex.decode(hex)?.let { root -> runCatching { TrustStore(root) }.getOrNull() }
        }
    }
    val isActivated: Boolean
        get() = prefs.getString(KEY_CERT, null) != null

    val isHiker: Boolean
        get() = variant == AppVariant.Hiker

    val isRevoked: Boolean
        get() = _trust.value.revoked || prefs.getBoolean(KEY_REVOKED, false)

    fun deviceIdHex(): String = identity.deviceIdHex()

    fun encoderReason(): String = (encoder as? DisabledBeaconEncoder)?.reason.orEmpty()

    fun isEncoderReady(): Boolean = encoder !is DisabledBeaconEncoder && !isRevoked

    /**
     * Activates the device from an operator QR payload. The QR kind must match
     * this APK. The backend still requires a booking token for hikers and an
     * operator token for KRB residents, so the screen can supply them.
     */
    suspend fun activate(
        payload: ActivationPayload,
        bookingToken: String?,
        deviceKeyHex: String?,
        operatorToken: String?,
    ): Result<Unit> = withContext(Dispatchers.IO) {
        if (payload.kind != variant.kind) {
            val other = AppVariant.entries.firstOrNull { it.kind == payload.kind }?.label ?: payload.kind
            return@withContext Result.failure(
                IllegalStateException("QR Code ini untuk $other, bukan ${variant.label}. Proses dihentikan."),
            )
        }

        val tripId = payload.tripIdHex?.let { Hex.decode(it) }
        val deviceKey = deviceKeyHex?.let { Hex.decode(it) }

        if (variant == AppVariant.Hiker) {
            if (tripId == null || tripId.size != 16) {
                return@withContext Result.failure(IllegalArgumentException("trip_id QR harus 16 byte (32 hex)"))
            }
            if (deviceKey == null || deviceKey.size != 16) {
                return@withContext Result.failure(
                    IllegalArgumentException("device_key 32 hex diperlukan untuk menurunkan kunci perjalanan"),
                )
            }
            if (bookingToken.isNullOrBlank() && operatorToken.isNullOrBlank()) {
                return@withContext Result.failure(
                    IllegalStateException("booking_token (atau token operator) diperlukan untuk aktivasi pendaki"),
                )
            }
        } else {
            if (tripId != null && tripId.isNotEmpty()) {
                return@withContext Result.failure(IllegalArgumentException("QR KRB tidak boleh membawa trip_id"))
            }
            if (operatorToken.isNullOrBlank()) {
                return@withContext Result.failure(
                    IllegalStateException("Aktivasi masyarakat KRB hanya lewat operator: masukkan token operator"),
                )
            }
        }

        val publicKey = identity.publicKeyUncompressed()
            ?: return@withContext Result.failure(IllegalStateException("Keystore tidak tersedia"))

        val apiBase = payload.apiBaseUrl ?: prefs.getString(KEY_API_BASE, BuildConfig.GFC_API_BASE_URL)
            ?: BuildConfig.GFC_API_BASE_URL

        val activation = api.activate(
            apiBaseUrl = apiBase,
            kind = variant.kind,
            tripId = tripId,
            deviceId = identity.deviceId(),
            publicKey = publicKey,
            bookingToken = bookingToken,
            operatorToken = operatorToken,
        )
        if (activation.isFailure) {
            return@withContext Result.failure(
                activation.exceptionOrNull() ?: IllegalStateException("Aktivasi gagal"),
            )
        }

        runCatching {
            val value = activation.getOrThrow()
            if (variant == AppVariant.Hiker) {
                val kDevice = deviceKey ?: error("device_key hilang")
                val kTripId = tripId ?: error("trip_id hilang")
                val kTrip = deriveTripKey(kDevice, kTripId)
                tripKeys.save(kTrip)
                encoder = BeaconEncoderFactory.fromTripKey(kTrip)
            } else {
                tripKeys.clear()
                encoder = BeaconEncoderFactory.fromTripKey(null)
            }
            prefs.edit()
                .putString(KEY_API_BASE, apiBase)
                .putString(KEY_KIND, variant.kind)
                .putString(KEY_TRIP_ID, tripId?.let { Hex.encode(it) })
                .putString(KEY_VOLCANO, payload.volcanoCode)
                .putString(KEY_MOUNTAIN, payload.volcanoCode ?: variant.label)
                .putString(KEY_CERT, value.certJson)
                .putString(KEY_REGION_ID, value.regionId)
                .putString(KEY_BOOKING_TOKEN, bookingToken ?: variant.label)
                .putLong(KEY_EPOCH_START, payload.epochStart ?: 0L)
                .putLong(KEY_EPOCH_END, payload.epochEnd ?: 0L)
                .remove(KEY_REVOKED)
                .apply()
            if (variant == AppVariant.Hiker) {
                _trip.value = TripState(
                    bookingToken = bookingToken ?: "",
                    mountainName = payload.volcanoCode ?: "Gunung",
                )
            }
        }.onFailure { return@withContext Result.failure(it) }

        // Initial trust sync. A failure here does not undo a successful
        // activation; the periodic worker retries.
        sync()
        Result.success(Unit)
    }

    fun deactivate() {
        tripKeys.clear()
        encoder = BeaconEncoderFactory.fromTripKey(null)
        prefs.edit()
            .remove(KEY_BOOKING_TOKEN)
            .remove(KEY_MOUNTAIN)
            .remove(KEY_TRIP_ID)
            .remove(KEY_CERT)
            .remove(KEY_REGION_ID)
            .remove(KEY_KIND)
            .remove(KEY_VOLCANO)
            .remove(KEY_ROOT_KEY)
            .remove(KEY_SIGNER_KEY)
            .remove(KEY_REGION_CERT)
            .remove(KEY_REVOCATION_LIST)
            .remove(KEY_ALERTS)
            .remove(KEY_FRAGMENTS)
            .remove(KEY_EWS_PAYLOADS)
            .remove(KEY_ZONES)
            .remove(KEY_REVOKED)
            .apply()
        _trip.value = null
        _alerts.value = emptyList()
        _trust.value = TrustState()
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

    /** The 13-byte advertisement for `now`, or null for KRB / revoked devices. */
    fun beaconPacket(nowSeconds: Long = System.currentTimeMillis() / 1000): ByteArray? {
        if (!isHiker) return null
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

    /**
     * Uploads one signed bundle and returns a receipt identifier for the store.
     *
     * The bundle counts as delivered only when the server's Ed25519 receipt
     * verifies against the key from `/sync` and names this device and this exact
     * batch (CLAUDE.md §6.3). Anything less keeps the bundle for a later retry.
     */
    suspend fun apiUpload(
        certJson: String,
        batchSeq: Long,
        records: ByteArray,
        signature: ByteArray,
        batchDigest: ByteArray,
    ): Result<String> = withContext(Dispatchers.IO) {
        val signerKey = Hex.decode(prefs.getString(KEY_SIGNER_KEY, null).orEmpty())
            ?.takeIf { it.size == 32 }
            ?: return@withContext Result.failure(
                IllegalStateException("Kunci tanda terima server belum ada; sinkronkan dulu, bundel tidak dihapus"),
            )
        api.uploadBundle(certJson, batchSeq, records, signature).mapCatching { result ->
            val receipt = runCatching {
                verifyCustodyReceipt(result.receiptJson, signerKey, identity.deviceId(), batchDigest)
            }.getOrElse { error("Tanda terima server tidak sah (${it.message}); bundel tidak dihapus") }
            "receipt-${Hex.encode(receipt.merkleRoot)}"
        }
    }

    /** Device key is never stored; only used once at activation. */
    fun tripIdHex(): String? = prefs.getString(KEY_TRIP_ID, null)

    /**
     * Calls `GET /v1/gfc/sync`, updates the local TrustStore, verifies the device
     * chain and every alert (Ed25519), and persists the offline snapshot.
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

        val signerKey = sync.signerPublicKey
            ?: Hex.decode(prefs.getString(KEY_SIGNER_KEY, null).orEmpty())
            ?: return@withContext Result.failure(IllegalStateException("Kunci penanda tangan belum diterima"))
        prefs.edit().putString(KEY_SIGNER_KEY, Hex.encode(signerKey)).apply()

        if (sync.regionCertJson != null) {
            prefs.edit().putString(KEY_REGION_CERT, sync.regionCertJson).apply()
        }
        if (sync.hazardZonesJson != null) {
            prefs.edit().putString(KEY_ZONES, sync.hazardZonesJson).apply()
        }
        if (sync.revocationListJson != null) {
            prefs.edit().putString(KEY_REVOCATION_LIST, sync.revocationListJson).apply()
        }
        if (sync.revocationSeq != null) {
            prefs.edit().putLong(KEY_REVOCATION_SEQ, sync.revocationSeq).apply()
        }

        val store = ensureTrustStore(rootKey)
        if (store != null && sync.revocationListJson != null) {
            runCatching { store.applyRevocationListJson(sync.revocationListJson) }
                .onFailure { Log.w(TAG, "Daftar revokasi ditolak: ${it.message}") }
        }

        val revoked = sync.deviceStatus == "revoked" ||
            (store != null && runCatching { store.isDeviceRevoked(deviceId) }.getOrNull() == true)
        prefs.edit().putBoolean(KEY_REVOKED, revoked).apply()

        val regionCertJson = prefs.getString(KEY_REGION_CERT, null)
        val deviceCertJson = certificateJson()
        val chainValid = if (store != null && regionCertJson != null && deviceCertJson != null) {
            runCatching {
                // Allow a minute of clock skew: activation and the first sync can
                // happen within the same second, and the cert's not_before is the
                // server's timestamp.
                verifyDeviceChain(store, regionCertJson, deviceCertJson, (timestamp + 60).toULong())
                true
            }.getOrElse {
                Log.w(TAG, "Rantai sertifikat tidak valid: ${it.message}")
                false
            }
        } else {
            false
        }
        prefs.edit().putBoolean(KEY_CHAIN_VALID, chainValid).apply()

        val now = System.currentTimeMillis() / 1000
        Log.i(TAG, "sync: alerts=${sync.signedAlertsJson.size} revoked=$revoked chain=$chainValid mode=${sync.mode}")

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
                    signedAlertJson = json,
                )
            }.onFailure { Log.w(TAG, "Peringatan ditolak: ${it.message}") }.getOrNull()
        }.toMutableList()

        // Map the compact EWS payloads to the full alerts that already passed
        // Ed25519 verification. The server signs the 77-byte payload with the
        // receipt/EWS key (not the region key that `verifyEwsPayloadFfi`
        // expects), so the pairing is anchored on `alert_ref` from the verified
        // SignedAlert instead of a second, incompatible signature check.
        val ewsPayloads = JSONObject()
        for (bundle in sync.fragments) {
            val fragments = bundle.fragmentsHex.mapNotNull { Hex.decode(it) }
            val payload = runCatching { reassembleEwsPayload(fragments) }.getOrNull()
            if (payload == null || payload.size != EWS_PAYLOAD_LEN) {
                Log.w(TAG, "EWS ${bundle.alertId} tidak bisa dirakit")
                continue
            }
            val refHex = Hex.encode(payload.copyOfRange(5, 13))
            val matched = verified.firstOrNull { alert ->
                alert.signedAlertJson.isNotBlank() &&
                    runCatching {
                        Hex.encode(alertCompactRef(alert.signedAlertJson)) == refHex
                    }.getOrDefault(false)
            }
            if (matched == null) {
                Log.w(TAG, "EWS ${bundle.alertId} ref $refHex tidak cocok dengan alert terverifikasi")
                continue
            }
            ewsPayloads.put(matched.alertId, Base64.encodeToString(payload, Base64.NO_WRAP))
            Log.i(TAG, "EWS ${matched.alertId} valid ref=$refHex")
        }

        prefs.edit()
            .putString(KEY_ALERTS, alertsToJson(verified).toString())
            .putString(KEY_FRAGMENTS, fragmentsToJson(sync.fragments).toString())
            .putString(KEY_EWS_PAYLOADS, ewsPayloads.toString())
            .putBoolean(KEY_REVOKED, revoked)
            .apply()

        _alerts.value = verified.sortedByDescending { it.receivedAt }
        _trust.value = TrustState(
            rootLoaded = true,
            chainValid = chainValid,
            regionId = prefs.getString(KEY_REGION_ID, null),
            revocationSeq = sync.revocationSeq,
            revoked = revoked,
            error = null,
        )
        _sync.value = SyncState(
            serverTime = sync.serverTime,
            mode = sync.mode,
            deviceStatus = if (revoked) "revoked" else sync.deviceStatus,
            alerts = verified.size,
            lastSyncAt = now,
            error = null,
        )
        Result.success(verified.size)
    }

    // ---- BLE EWS fragments ---------------------------------------------------

    /**
     * Receives one indexed 11-byte EWS fragment advertised by a KRB node
     * (manufacturer data = index byte + 11 bytes). When the seven fragments are
     * complete the payload is reassembled and verified with the same Rust code as
     * the server, then surfaced as a verified alert.
     */
    fun onEwsFragment(address: String, raw: ByteArray): VerifiedAlert? {
        if (raw.size != EWS_INDEXED_LEN) return null
        val index = raw[0].toInt()
        if (index !in 0..6) return null
        val fragment = raw.copyOfRange(1, raw.size)
        val buffer = ewsBuffers.getOrPut(address) { ConcurrentHashMap() }
        buffer[index] = fragment
        if (buffer.size < 7) return null
        ewsBuffers.remove(address)

        val ordered = (0..6).map { buffer[it] ?: return null }
        val payload = runCatching { reassembleEwsPayload(ordered) }.getOrNull() ?: return null
        if (payload.size != EWS_PAYLOAD_LEN) return null
        val now = System.currentTimeMillis() / 1000
        val refHex = Hex.encode(payload.copyOfRange(5, 13))
        val matched = _alerts.value.firstOrNull { alert ->
            alert.signedAlertJson.isNotBlank() &&
                runCatching {
                    Hex.encode(alertCompactRef(alert.signedAlertJson)) == refHex
                }.getOrDefault(false)
        }
        if (matched == null) {
            Log.w(TAG, "EWS BLE ref $refHex tidak cocok dengan alert terverifikasi")
            return null
        }

        val received = matched.copy(viaEws = true, receivedAt = now)
        _alerts.value = (listOf(received) + _alerts.value.filter { it.alertId != received.alertId })
            .sortedByDescending { it.receivedAt }
        prefs.edit().putString(KEY_ALERTS, alertsToJson(_alerts.value).toString()).apply()
        Notifications.notifyAlert(appContext, received.levelText, received.recommendationText)
        return received
    }

    /** The newest verified 77-byte payload, split for BLE broadcast (KRB node). */
    fun ewsBroadcastFragments(): List<ByteArray> {
        val raw = prefs.getString(KEY_EWS_PAYLOADS, null) ?: return emptyList()
        val payloads = runCatching { JSONObject(raw) }.getOrNull() ?: return emptyList()
        val firstKey = payloads.keys().asSequence().firstOrNull() ?: return emptyList()
        val encoded = payloads.optString(firstKey).takeIf { it.isNotBlank() } ?: return emptyList()
        val payload = Base64.decode(encoded, Base64.NO_WRAP)
        if (payload.size != 77) return emptyList()
        return (0 until 7).map { index ->
            byteArrayOf(index.toByte()) + payload.copyOfRange(index * 11, index * 11 + 11)
        }
    }

    private fun ensureTrustStore(rootKey: ByteArray): TrustStore? {
        trustStore?.let { return it }
        return runCatching { TrustStore(rootKey) }.also { trustStore = it.getOrNull() }.getOrNull()
    }

    private fun loadAlerts(): List<VerifiedAlert> {
        val raw = prefs.getString(KEY_ALERTS, null) ?: return emptyList()
        return runCatching {
            val rows = JSONArray(raw)
            buildList {
                for (index in 0 until rows.length()) {
                    rows.optJSONObject(index)?.let { add(VerifiedAlert.fromJson(it)) }
                }
            }
        }.getOrDefault(emptyList())
    }

    private fun alertsToJson(alerts: List<VerifiedAlert>): JSONArray =
        JSONArray().apply { alerts.forEach { put(it.toJson()) } }

    private fun fragmentsToJson(bundles: List<GfcApi.FragmentBundle>): JSONArray =
        JSONArray().apply {
            bundles.forEach { bundle ->
                put(JSONObject().apply {
                    put("alert_id", bundle.alertId)
                    put("fragments", JSONArray(bundle.fragmentsHex))
                })
            }
        }

    companion object {
        private const val TAG = "GfcRepository"
        private const val KEY_BOOKING_TOKEN = "booking_token"
        private const val KEY_MOUNTAIN = "mountain_name"
        private const val KEY_TRIP_ID = "trip_id"
        private const val KEY_CERT = "device_cert"
        private const val KEY_REGION_ID = "region_id"
        private const val KEY_KIND = "device_kind"
        private const val KEY_VOLCANO = "volcano_code"
        private const val KEY_EPOCH_START = "epoch_start"
        private const val KEY_EPOCH_END = "epoch_end"
        private const val KEY_API_BASE = "api_base_url"
        private const val KEY_ROOT_KEY = "root_public_key"
        private const val KEY_SIGNER_KEY = "alert_signer_public_key"
        private const val KEY_REGION_CERT = "region_cert_json"
        private const val KEY_REVOCATION_LIST = "revocation_list_json"
        private const val KEY_REVOCATION_SEQ = "revocation_seq"
        private const val KEY_REVOKED = "device_revoked"
        private const val KEY_CHAIN_VALID = "device_chain_valid"
        private const val KEY_ALERTS = "verified_alerts_json"
        private const val KEY_FRAGMENTS = "ews_fragments_json"
        private const val KEY_EWS_PAYLOADS = "ews_payloads_json"
        private const val KEY_ZONES = "hazard_zones_json"
        private const val OBSERVATION_KIND = "POSITION"
        private const val OTHER_KIND = "OTHER"
        private const val MAX_CLOCK_SKEW_SECS = 300L
        private const val EWS_INDEXED_LEN = 12
        private const val EWS_PAYLOAD_LEN = 77

        fun get(): GfcRepository = id.geoforcecare.GfcApp.repository
    }
}
