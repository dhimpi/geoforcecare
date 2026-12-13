package id.geoforcecare.sync

import android.util.Log
import id.geoforcecare.BuildConfig
import org.json.JSONArray
import org.json.JSONObject
import java.io.OutputStreamWriter
import java.net.HttpURLConnection
import java.net.URL

/**
 * Thin client for the backend contract in `docs/contracts/api.md`.
 *
 * - `POST /api/v1/gfc/devices/activate` (QR payload; hiker may use booking_token)
 * - `GET  /api/v1/gfc/sync` (device signature, ±300 s skew)
 * - `POST /api/v1/gfc/bundles` (relay certificate + signed 27-byte records)
 *
 * Every call runs off the main thread (WorkManager or a repository coroutine).
 */
class GfcApi(baseUrl: String = BuildConfig.GFC_API_BASE_URL) {
    var baseUrl: String = baseUrl

    data class Activation(val certJson: String, val regionId: String, val kind: String)

    data class FragmentBundle(val alertId: String, val fragmentsHex: List<String>)

    data class SyncResult(
        val serverTime: Long,
        val mode: String,
        val rootPublicKey: ByteArray?,
        val regionCertJson: String?,
        val signerPublicKey: ByteArray?,
        val signedAlertsJson: List<String>,
        val fragments: List<FragmentBundle>,
        val hazardZonesJson: String?,
        val revocationListJson: String?,
        val deviceStatus: String,
        val revocationSeq: Long?,
    )

    /** The raw `receipt` object; the caller verifies it before deleting bundles. */
    data class UploadResult(val receiptJson: String)

    fun activate(
        apiBaseUrl: String,
        kind: String,
        tripId: ByteArray?,
        deviceId: ByteArray,
        publicKey: ByteArray,
        bookingToken: String?,
        operatorToken: String?,
    ): Result<Activation> {
        baseUrl = apiBaseUrl.trimEnd('/')
        val body = JSONObject().apply {
            put("device_id", deviceId.toJsonArray())
            put("p256_public_key", publicKey.toJsonArray())
            put("kind", kind)
            if (tripId != null) {
                put("trip_id", tripId.toJsonArray())
            } else {
                put("trip_id", JSONObject.NULL)
            }
            if (!bookingToken.isNullOrBlank()) put("booking_token", bookingToken)
        }
        val headers = if (!operatorToken.isNullOrBlank()) {
            mapOf("Authorization" to "Bearer ${operatorToken.trim()}")
        } else {
            emptyMap()
        }
        val response = request("POST", "/api/v1/gfc/devices/activate", body.toString(), headers)
            .getOrElse { return Result.failure(it) }
        return runCatching {
            val cert = response.optJSONObject("cert")
                ?: error(response.optString("error", "Respons aktivasi tanpa sertifikat"))
            Activation(
                certJson = cert.toString(),
                regionId = response.optString("region_id"),
                kind = response.optString("kind", kind),
            )
        }
    }

    fun sync(deviceId: ByteArray, signatureDer: ByteArray): Result<SyncResult> {
        val headers = mapOf(
            "X-GFC-Device-Id" to Hex.encode(deviceId),
            "X-GFC-Timestamp" to (System.currentTimeMillis() / 1000).toString(),
            "X-GFC-Signature" to Hex.encode(signatureDer),
        )
        val response = request("GET", "/api/v1/gfc/sync", null, headers)
            .getOrElse { return Result.failure(it) }
        return runCatching {
            val regions = response.optJSONArray("regions")
            val region = regions?.optJSONObject(0)
            val rootHex = region?.optString("root_public_key_hex").orEmpty()
            val regionCert = region?.optJSONObject("region_cert")

            val alerts = response.optJSONArray("active_alerts") ?: JSONArray()
            val alertJson = buildList {
                for (index in 0 until alerts.length()) {
                    val alert = alerts.optJSONObject(index) ?: continue
                    // `/sync` serves the SignedAlert itself; `/alerts/active`
                    // wraps it in `signed_alert_json`. Accept both shapes.
                    val raw = alert.optString("signed_alert_json").ifBlank { alert.toString() }
                    if (raw.isNotBlank()) add(raw)
                }
            }

            val fragments = buildList {
                val rows = response.optJSONArray("ews_fragments") ?: JSONArray()
                for (index in 0 until rows.length()) {
                    val row = rows.optJSONObject(index) ?: continue
                    val alertId = row.optString("alert_id")
                    val hexes = row.optJSONArray("fragments") ?: continue
                    val list = buildList {
                        for (item in 0 until hexes.length()) add(hexes.optString(item))
                    }
                    if (alertId.isNotBlank() && list.isNotEmpty()) add(FragmentBundle(alertId, list))
                }
            }

            val revocation = response.optJSONObject("revocation")
            val revocationList = revocation?.optJSONObject("list")
            SyncResult(
                serverTime = response.optLong("server_time"),
                mode = response.optString("mode", "SIMULASI"),
                rootPublicKey = Hex.decode(rootHex),
                regionCertJson = regionCert?.toString(),
                signerPublicKey = Hex.decode(response.optString("signer_public_key_hex")),
                signedAlertsJson = alertJson,
                fragments = fragments,
                hazardZonesJson = response.optJSONArray("hazard_zones")?.toString(),
                revocationListJson = revocationList?.toString(),
                deviceStatus = revocation?.optString("device_status") ?: "unknown",
                revocationSeq = revocation?.takeIf { it.has("seq_no") && !it.isNull("seq_no") }?.optLong("seq_no"),
            )
        }
    }

    fun uploadBundle(
        relayCertJson: String,
        batchSeq: Long,
        records: ByteArray,
        signatureDer: ByteArray,
    ): Result<UploadResult> {
        val body = JSONObject().apply {
            put("relay_cert_json", relayCertJson)
            put("batch_seq", batchSeq)
            put("raw_records", records.toJsonArray())
            put("relay_signature", signatureDer.toJsonArray())
        }
        val response = request("POST", "/api/v1/gfc/bundles", body.toString(), emptyMap())
            .getOrElse { return Result.failure(it) }
        return runCatching {
            val receipt = response.optJSONObject("receipt")
                ?: error("Server tidak mengembalikan tanda terima; bundel tidak dihapus")
            UploadResult(receiptJson = receipt.toString())
        }
    }

    private fun request(
        method: String,
        path: String,
        body: String?,
        headers: Map<String, String>,
    ): Result<JSONObject> {
        val connection = (URL("$baseUrl$path").openConnection() as HttpURLConnection)
        return try {
            connection.requestMethod = method
            connection.connectTimeout = 15_000
            connection.readTimeout = 20_000
            connection.setRequestProperty("Accept", "application/json")
            headers.forEach { (key, value) -> connection.setRequestProperty(key, value) }
            if (body != null) {
                connection.doOutput = true
                connection.setRequestProperty("Content-Type", "application/json")
                OutputStreamWriter(connection.outputStream, Charsets.UTF_8).use { it.write(body) }
            }
            val status = connection.responseCode
            val stream = if (status in 200..299) connection.inputStream else connection.errorStream
            val text = stream?.bufferedReader()?.use { it.readText() }.orEmpty()
            val json = runCatching { JSONObject(text) }.getOrElse { JSONObject() }
            if (status !in 200..299) {
                val reason = json.optString("error").ifBlank { json.optString("message") }
                Log.w(TAG, "HTTP $status $path: $reason")
                Result.failure(ApiException(status, serverMessage(status, reason)))
            } else {
                Result.success(json)
            }
        } catch (error: Exception) {
            Log.w(TAG, "Gagal $method $path: ${error.javaClass.simpleName}")
            Result.failure(ApiException(null, "Server tidak dapat dihubungi. Periksa koneksi dan alamat server."))
        } finally {
            connection.disconnect()
        }
    }

    private fun ByteArray.toJsonArray(): JSONArray {
        val array = JSONArray()
        for (byte in this) array.put(byte.toInt() and 0xFF)
        return array
    }

    companion object {
        private const val TAG = "GfcApi"

        /** Turns an HTTP status and the server's own `error` text into a message for people. */
        fun serverMessage(status: Int, reason: String): String {
            val hint = when (status) {
                401 -> "Token booking atau token operator tidak valid."
                403 -> "Server menolak akses untuk perangkat atau token ini."
                404 -> "Perjalanan atau data yang diminta tidak ditemukan di server."
                409 -> "Data ini sudah terdaftar dengan isi yang berbeda."
                413 -> "Data terlalu besar untuk diterima server."
                422, 400 -> "Data yang dikirim ditolak server."
                429 -> "Terlalu banyak permintaan. Coba lagi sebentar lagi."
                in 500..599 -> "Server sedang bermasalah. Coba lagi nanti."
                else -> "Permintaan ditolak server."
            }
            return if (reason.isBlank()) "$hint (HTTP $status)" else "$hint (HTTP $status: $reason)"
        }
    }
}

/** A failed API call: [status] is null when the server could not be reached at all. */
class ApiException(val status: Int?, message: String) : Exception(message)
