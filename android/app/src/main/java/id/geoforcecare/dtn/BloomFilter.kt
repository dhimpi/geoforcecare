package id.geoforcecare.dtn

import java.security.MessageDigest

/**
 * Compact set for the DTN *summary vector*: peers exchange it to learn which
 * bundle ids the other side already holds, without sending the ids themselves.
 *
 * Double hashing over SHA-256 (the standard Bloom construction). False positives
 * only cost a skipped transfer; the bundle stays in the store.
 */
class BloomFilter(val bitCount: Int = 2048, val hashCount: Int = 4) {
    init {
        require(bitCount > 0) { "bitCount harus > 0" }
        require(hashCount > 0) { "hashCount harus > 0" }
    }

    private val bits = ByteArray((bitCount + 7) / 8)

    fun add(id: String) {
        forEachIndex(id) { index -> bits[index / 8] = (bits[index / 8].toInt() or (1 shl (index % 8))).toByte() }
    }

    fun mightContain(id: String): Boolean {
        var present = true
        forEachIndex(id) { index ->
            if (bits[index / 8].toInt() and (1 shl (index % 8)) == 0) present = false
        }
        return present
    }

    fun toByteArray(): ByteArray = bits.copyOf()

    fun setBits(): Int = bits.sumOf { Integer.bitCount(it.toInt() and 0xFF) }

    private inline fun forEachIndex(id: String, action: (Int) -> Unit) {
        val digest = MessageDigest.getInstance("SHA-256").digest(id.toByteArray(Charsets.UTF_8))
        val h1 = readLong(digest, 0)
        val h2 = readLong(digest, 8)
        for (i in 0 until hashCount) {
            val combined = h1 + i.toLong() * h2
            action(Math.floorMod(combined, bitCount.toLong()).toInt())
        }
    }

    private fun readLong(bytes: ByteArray, offset: Int): Long {
        var value = 0L
        for (i in 0 until 8) {
            value = (value shl 8) or (bytes[offset + i].toLong() and 0xFF)
        }
        return value
    }

    companion object {
        fun fromBytes(bytes: ByteArray, hashCount: Int = 4): BloomFilter {
            val filter = BloomFilter(bytes.size * 8, hashCount)
            System.arraycopy(bytes, 0, filter.bits, 0, minOf(bytes.size, filter.bits.size))
            return filter
        }
    }
}
