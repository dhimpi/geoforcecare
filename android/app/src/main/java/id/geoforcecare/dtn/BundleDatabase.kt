package id.geoforcecare.dtn

import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import android.content.Context

/**
 * One store-and-forward bundle. `id` is the deterministic bundle id, so the same
 * bundle received twice collapses into one row (idempotent, CLAUDE.md §6.3).
 */
@Entity(tableName = "bundles")
data class BundleEntity(
    @PrimaryKey val id: String,
    val kind: String,
    /** Lower value = more urgent; see [BundlePriority]. */
    val priority: Int,
    val payload: ByteArray,
    val createdAt: Long,
    val expiresAt: Long,
    /** Spray-and-wait budget left; 0 means this node keeps it but stops spraying. */
    val copiesLeft: Int,
    val uploaded: Boolean = false,
    val receiptId: String? = null,
)

@Dao
interface BundleDao {
    @Insert(onConflict = OnConflictStrategy.IGNORE)
    suspend fun insert(bundle: BundleEntity): Long

    @Query("SELECT * FROM bundles WHERE uploaded = 0 ORDER BY priority ASC, createdAt ASC LIMIT :limit")
    suspend fun pendingUpload(limit: Int): List<BundleEntity>

    @Query("SELECT * FROM bundles WHERE expiresAt <= :now")
    suspend fun expired(now: Long): List<BundleEntity>

    @Query("DELETE FROM bundles WHERE id IN (:ids)")
    suspend fun deleteByIds(ids: List<String>)

    @Query("UPDATE bundles SET uploaded = 1, receiptId = :receipt WHERE id IN (:ids)")
    suspend fun markUploaded(ids: List<String>, receipt: String)

    @Query("SELECT COUNT(*) FROM bundles")
    suspend fun count(): Int

    @Query("SELECT COUNT(*) FROM bundles WHERE uploaded = 0")
    suspend fun pendingCount(): Int

    @Query("SELECT COALESCE(SUM(LENGTH(payload)), 0) FROM bundles")
    suspend fun storedBytes(): Long

    @Query("SELECT MIN(expiresAt) FROM bundles")
    suspend fun oldestExpiry(): Long?

    @Query("SELECT id FROM bundles ORDER BY priority ASC, createdAt ASC")
    suspend fun allIds(): List<String>

    @Query("SELECT priority, COUNT(*) AS total FROM bundles GROUP BY priority")
    suspend fun countsByPriority(): List<PriorityCount>
}

data class PriorityCount(val priority: Int, val total: Int)

@Database(entities = [BundleEntity::class], version = 1, exportSchema = false)
abstract class BundleDatabase : RoomDatabase() {
    abstract fun bundles(): BundleDao

    companion object {
        @Volatile
        private var instance: BundleDatabase? = null

        fun get(context: Context): BundleDatabase =
            instance ?: synchronized(this) {
                instance ?: Room.databaseBuilder(
                    context.applicationContext,
                    BundleDatabase::class.java,
                    "gfc-bundles.db",
                ).fallbackToDestructiveMigration().build().also { instance = it }
            }
    }
}

/** Priority order mandated by CLAUDE.md §8: SOS > alert_ack > newest position > rest. */
enum class BundlePriority(val value: Int) {
    SOS(0),
    ALERT_ACK(1),
    POSITION(2),
    OTHER(3),
    ;

    companion object {
        fun of(kind: String): BundlePriority = when (kind) {
            "SOS" -> SOS
            "ALERT_ACK" -> ALERT_ACK
            "POSITION" -> POSITION
            else -> OTHER
        }
    }
}
