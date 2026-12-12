package id.geoforcecare.dtn

import java.util.concurrent.TimeUnit

/** Snapshot for the "Bundel" screen. */
data class BundleSummary(
    val total: Int = 0,
    val pending: Int = 0,
    val storedBytes: Long = 0,
    val oldestExpiry: Long? = null,
    val byPriority: Map<BundlePriority, Int> = emptyMap(),
)

/**
 * Bundle store with the retention rules from CLAUDE.md §8: 48 h TTL and a size
 * cap. Nothing here deletes a bundle that the server has not acknowledged.
 */
class BundleStore(private val dao: BundleDao) {
    suspend fun add(kind: String, payload: ByteArray, now: Long = System.currentTimeMillis()): Boolean {
        if (payload.isEmpty() || payload.size > MAX_BUNDLE_BYTES) return false
        val id = deterministicId(payload)
        val entity = BundleEntity(
            id = id,
            kind = kind,
            priority = BundlePriority.of(kind).value,
            payload = payload,
            createdAt = now,
            expiresAt = now + TTL_MS,
            copiesLeft = SprayAndWait.initialCopies,
        )
        return dao.insert(entity) != -1L
    }

    suspend fun purgeExpired(now: Long = System.currentTimeMillis()): Int {
        val expired = dao.expired(now).map { it.id }
        if (expired.isNotEmpty()) dao.deleteByIds(expired)
        return expired.size
    }

    suspend fun pending(limit: Int = 50): List<BundleEntity> = dao.pendingUpload(limit)

    suspend fun markUploaded(ids: List<String>, receiptId: String) {
        if (ids.isNotEmpty()) dao.markUploaded(ids, receiptId)
    }

    suspend fun summary(): BundleSummary {
        val counts = dao.countsByPriority().associate { row ->
            (BundlePriority.entries.firstOrNull { it.value == row.priority } ?: BundlePriority.OTHER) to row.total
        }
        return BundleSummary(
            total = dao.count(),
            pending = dao.pendingCount(),
            storedBytes = dao.storedBytes(),
            oldestExpiry = dao.oldestExpiry(),
            byPriority = counts,
        )
    }

    /** Summary vector exchanged when two nodes meet. */
    suspend fun summaryVector(): ByteArray {
        val filter = BloomFilter()
        dao.allIds().forEach(filter::add)
        return filter.toByteArray()
    }

    companion object {
        val TTL_MS: Long = TimeUnit.HOURS.toMillis(48)
        const val MAX_BUNDLE_BYTES: Int = 64 * 1024

        /**
         * Same derivation as the server's `observation_id`: SHA-256 over the
         * payload. Duplicates collapse instead of multiplying across the mesh.
         */
        fun deterministicId(payload: ByteArray): String {
            val digest = java.security.MessageDigest.getInstance("SHA-256").digest(payload)
            return digest.take(16).joinToString("") { "%02x".format(it) }
        }
    }
}
