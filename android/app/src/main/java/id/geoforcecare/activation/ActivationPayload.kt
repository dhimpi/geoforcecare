package id.geoforcecare.activation

import org.json.JSONObject

/**
 * Payload shown by the operator console as a QR code. The fields follow
 * `docs/contracts/api.md`; `booking_token` and `device_key` are optional extras
 * that the current backend still needs for a hiker activation and for deriving
 * `K_trip` on the phone. They are never the admin token or a private key.
 */
data class ActivationPayload(
    val version: Int,
    val kind: String,
    val apiBaseUrl: String?,
    val tripIdHex: String?,
    val volcanoCode: String?,
    val epochStart: Long?,
    val epochEnd: Long?,
    val bookingToken: String?,
    val deviceKeyHex: String?,
)

object ActivationPayloadParser {
    fun parse(raw: String): ActivationPayload? = runCatching {
        val json = JSONObject(raw)
        val version = json.optInt("v", -1)
        val kind = json.optString("kind").trim()
        if (version != 1 || (kind != "hiker" && kind != "krb_resident")) {
            return null
        }
        ActivationPayload(
            version = version,
            kind = kind,
            apiBaseUrl = json.optString("api_base_url").trim().takeIf { it.isNotEmpty() },
            tripIdHex = json.optString("trip_id").trim().takeIf { it.isNotEmpty() && it != "null" },
            volcanoCode = json.optString("volcano_code").trim().takeIf { it.isNotEmpty() },
            epochStart = json.optLongOrNull("epoch_start"),
            epochEnd = json.optLongOrNull("epoch_end"),
            bookingToken = json.optString("booking_token").trim().takeIf { it.isNotEmpty() },
            deviceKeyHex = json.optString("device_key").trim().takeIf { it.isNotEmpty() },
        )
    }.getOrNull()

    private fun JSONObject.optLongOrNull(name: String): Long? =
        if (has(name) && !isNull(name)) optLong(name) else null
}
