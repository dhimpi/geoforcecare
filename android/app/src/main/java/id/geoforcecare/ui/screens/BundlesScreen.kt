package id.geoforcecare.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.dtn.BundlePriority
import id.geoforcecare.dtn.BundleStore
import id.geoforcecare.sync.SyncScheduler
import id.geoforcecare.ui.KeyValue
import id.geoforcecare.ui.Note
import id.geoforcecare.ui.SectionCard
import id.geoforcecare.ui.formatBytes
import java.text.DateFormat
import java.util.Date

@Composable
fun BundlesScreen() {
    val context = LocalContext.current
    val repository = remember { GfcRepository.get() }
    val summary by repository.bundleSummary.collectAsStateWithLifecycle()

    LaunchedEffect(Unit) { repository.refreshBundles() }

    SectionCard(
        title = "Bundel DTN",
        subtitle = "Tersimpan sampai server memberi tanda terima",
        trailing = {
            Button(onClick = { SyncScheduler.uploadNow(context) }) { Text("Unggah") }
        },
    ) {
        KeyValue("Total bundel", summary.total.toString())
        KeyValue("Belum terunggah", summary.pending.toString())
        KeyValue("Ukuran tersimpan", formatBytes(summary.storedBytes))
        KeyValue("TTL", "${BundleStore.TTL_MS / 3_600_000} jam")
        KeyValue(
            "Kedaluwarsa terdekat",
            summary.oldestExpiry?.let { DateFormat.getDateTimeInstance().format(Date(it)) } ?: "—",
        )

        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            BundlePriority.entries.forEach { priority ->
                Text("${priority.name}: ${summary.byPriority[priority] ?: 0}")
            }
        }

        Note(
            "Unggahan bersyarat jaringan (WorkManager). Bundel baru dihapus setelah server mengembalikan " +
                "tanda terima; kegagalan jaringan hanya menunda, tidak membuang data.",
        )
    }

    SectionCard(title = "Pertukaran antar ponsel", subtitle = "Spray-and-wait + summary vector") {
        KeyValue("Salinan awal", "${id.geoforcecare.dtn.SprayAndWait.initialCopies} per bundel")
        KeyValue("Batas ukuran bundel", formatBytes(BundleStore.MAX_BUNDLE_BYTES.toLong()))
        Note(
            "Saat dua node bertemu, ringkasan Bloom dipertukarkan lewat GATT, lalu bundel yang belum dimiliki " +
                "peer dikirim satu per satu. Bundel SOS selalu diprioritaskan.",
        )
    }
}
