package id.geoforcecare.sync

/** Hex helpers shared by the API client and the signing code. */
object Hex {
    private const val DIGITS = "0123456789abcdef"

    fun encode(bytes: ByteArray): String {
        val out = StringBuilder(bytes.size * 2)
        for (byte in bytes) {
            val value = byte.toInt() and 0xFF
            out.append(DIGITS[value ushr 4]).append(DIGITS[value and 0x0F])
        }
        return out.toString()
    }

    fun decode(text: String): ByteArray? {
        val clean = text.trim().replace(" ", "")
        if (clean.length % 2 != 0) return null
        val out = ByteArray(clean.length / 2)
        for (index in out.indices) {
            val high = clean[index * 2].digitToIntOrNull(16) ?: return null
            val low = clean[index * 2 + 1].digitToIntOrNull(16) ?: return null
            out[index] = ((high shl 4) or low).toByte()
        }
        return out
    }

    fun u32be(value: Int): ByteArray =
        byteArrayOf(
            (value ushr 24).toByte(),
            (value ushr 16).toByte(),
            (value ushr 8).toByte(),
            value.toByte(),
        )

    fun u64be(value: Long): ByteArray =
        ByteArray(8) { index -> (value ushr (56 - index * 8)).toByte() }
}
