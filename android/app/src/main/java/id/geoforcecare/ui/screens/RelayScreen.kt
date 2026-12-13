package id.geoforcecare.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CloudUpload
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.dtn.BundlePriority
import id.geoforcecare.dtn.BundleStore
import id.geoforcecare.dtn.SprayAndWait
import id.geoforcecare.sync.SyncScheduler
import id.geoforcecare.ui.ExpandableSection
import id.geoforcecare.ui.KeyValue
import id.geoforcecare.ui.Note
import id.geoforcecare.ui.SectionCard
import id.geoforcecare.ui.StatTile
import id.geoforcecare.ui.formatBytes
import id.geoforcecare.ui.formatUnixTime

/** KRB app tab: this phone works as a data mule for hikers' records. */
@Composable
fun RelayScreen() {
    UploadQueueSection(
        title = "Data pendaki yang dibawa",
        subtitle = "Disimpan sampai server memberi tanda terima yang sah",
    )
    ExpandableSection(title = "Cara kerja relay", subtitle = "Spray-and-wait antar ponsel") {
        KeyValue("Salinan awal per data", "${SprayAndWait.initialCopies}")
        KeyValue("Batas ukuran per data", formatBytes(BundleStore.MAX_BUNDLE_BYTES.toLong()))
        Note(
            "Saat dua ponsel bertemu, keduanya bertukar ringkasan lewat Bluetooth, lalu mengirim data yang " +
                "belum dimiliki ponsel lain. Data SOS selalu didahulukan. Isinya terenkripsi; ponsel ini tidak " +
                "bisa membaca posisi pendaki.",
        )
    }
}

/**
 * Upload queue: the KRB Relay tab and the hiker's Pengaturan both use it. A
 * bundle leaves the phone only after the server's signed receipt verifies.
 */
@Composable
fun UploadQueueSection(title: String, subtitle: String) {
    val context = LocalContext.current
    val repository = remember { GfcRepository.get() }
    val summary by repository.bundleSummary.collectAsStateWithLifecycle()

    LaunchedEffect(Unit) { repository.refreshBundles() }

    SectionCard(
        title = title,
        subtitle = subtitle,
        trailing = {
            Button(onClick = { SyncScheduler.uploadNow(context) }) {
                Icon(Icons.Filled.CloudUpload, contentDescription = null, modifier = Modifier.size(18.dp))
                Text("Unggah", modifier = Modifier.padding(start = 6.dp))
            }
        },
    ) {
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            StatTile(summary.pending.toString(), "Menunggu unggah", Modifier.weight(1f))
            StatTile(summary.total.toString(), "Total tersimpan", Modifier.weight(1f))
            StatTile(formatBytes(summary.storedBytes), "Ukuran", Modifier.weight(1f))
        }
        KeyValue("SOS", (summary.byPriority[BundlePriority.SOS] ?: 0).toString())
        KeyValue("Konfirmasi peringatan", (summary.byPriority[BundlePriority.ALERT_ACK] ?: 0).toString())
        KeyValue("Posisi", (summary.byPriority[BundlePriority.POSITION] ?: 0).toString())
        KeyValue("Lainnya", (summary.byPriority[BundlePriority.OTHER] ?: 0).toString())
        KeyValue(
            "Kedaluwarsa terdekat",
            summary.oldestExpiry?.let { formatUnixTime(it / 1000) } ?: "—",
        )
        Note(
            "Unggahan berjalan otomatis saat ada internet. Gagal jaringan hanya menunda; data dihapus setelah " +
                "tanda terima server terverifikasi, atau setelah ${BundleStore.TTL_MS / 3_600_000} jam.",
        )
    }
}
