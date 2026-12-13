package id.geoforcecare.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.mesh.DutyMode
import id.geoforcecare.mesh.MeshController
import id.geoforcecare.mesh.MeshService
import id.geoforcecare.ui.KeyValue
import id.geoforcecare.ui.Note
import id.geoforcecare.ui.SectionCard

/**
 * Live view of the local node. Status data from MAGMA is intentionally absent:
 * the phone has no MAGMA credential and must never talk to PVMBG directly.
 */
@Composable
fun StatusScreen() {
    val context = LocalContext.current
    val repository = remember { GfcRepository.get() }
    val mesh by MeshController.status.collectAsStateWithLifecycle()
    val trip by repository.trip.collectAsStateWithLifecycle()
    val trust by repository.trust.collectAsStateWithLifecycle()
    val sync by repository.sync.collectAsStateWithLifecycle()

    if (trust.revoked) {
        SectionCard(title = "Sertifikat dicabut", subtitle = "Fitur pemancar dan relay dimatikan") {
            Text(
                "Server menyatakan perangkat ini dicabut. Hubungi petugas untuk aktivasi ulang; data lokal tetap tersimpan.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
            )
        }
    }

    SectionCard(
        title = if (repository.isHiker) "Node mesh pendaki" else "Node relay masyarakat KRB",
        subtitle = if (mesh.running) "Aktif · ${mesh.mode.label}" else "Tidak aktif",
        trailing = {
            if (mesh.running) {
                OutlinedButton(onClick = { MeshService.stop(context) }) { Text("Hentikan") }
            } else {
                Button(onClick = { MeshService.start(context) }) { Text("Jalankan") }
            }
        },
    ) {
        if (repository.isHiker) {
            KeyValue("Beacon terkirim", mesh.beaconsAdvertised.toString())
        }
        KeyValue("Peer terdeteksi", mesh.peersSeen.toString())
        KeyValue("Bundel diterima", mesh.bundlesReceived.toString())
        if (repository.isHiker) {
            KeyValue("Codec beacon", if (repository.isEncoderReady()) "Siap" else "Belum aktif")
        }
        KeyValue("Rasio radio", "%.0f%%".format(mesh.mode.radioRatio * 100))

        if (repository.isHiker && !repository.isEncoderReady() && !trust.revoked) {
            Note(mesh.lastError ?: repository.encoderReason().ifEmpty { "Kunci perjalanan belum ada." })
        }
        if (!repository.isHiker) {
            Note("Varian ini tidak memancarkan beacon perjalanan. Ia menerima EWS 77 byte dan menyimpan rekaman 27 byte dari ponsel pendaki untuk diunggah saat ada internet.")
        }
    }

    SectionCard(title = "Kepercayaan perangkat", subtitle = repository.variant.label) {
        KeyValue("Akar kepercayaan", if (trust.rootLoaded) "Tersimpan" else "Belum dimuat")
        KeyValue("Rantai sertifikat", if (trust.chainValid) "Valid" else "Belum valid")
        KeyValue("Wilayah", trust.regionId ?: "—")
        KeyValue("Seq revokasi", trust.revocationSeq?.toString() ?: "—")
        KeyValue("Sertifikat", if (trust.revoked) "Dicabut" else "Aktif")
        KeyValue("Sinkron terakhir", sync.lastSyncAt.takeIf { it > 0 }?.let { "$it (epoch)" } ?: "—")
        if (sync.error != null) {
            Note("Sinkronisasi: ${sync.error}")
        }
    }

    if (repository.isHiker) {
        SectionCard(title = "Perjalanan", subtitle = trip?.mountainName ?: "Belum diaktivasi") {
            val current = trip
            if (current == null) {
                Note("Aktivasi perangkat diperlukan sebelum beacon bisa dipancarkan.")
            } else {
                KeyValue("Segmen", "${current.segNo} · offset ${current.offset}")
                KeyValue("Bergerak", if (current.moving) "Ya" else "Tidak")
                KeyValue("Baterai", "${current.batteryPercent}%")
                KeyValue("SOS", if (current.sos) "Aktif" else "Tidak")
            }
        }
    } else {
        SectionCard(title = "Relay data", subtitle = "Data mule untuk rekaman pendaki") {
            Note("Rekaman 27 byte dari ponsel pendaki disimpan di antrean lokal dan diunggah ke /api/v1/gfc/bundles saat koneksi tersedia. Bundel hanya dihapus setelah menerima receipt.")
        }
    }

    SectionCard(title = "Status gunung api", subtitle = "Bukan kanal peringatan resmi PVMBG") {
        Note(
            "Status dan rekomendasi resmi hanya diambil server GFC dari MAGMA Indonesia, PVMBG, " +
                "lalu dikirim bertanda tangan ke perangkat. Aplikasi ini tidak pernah memanggil MAGMA " +
                "langsung dan tidak menampilkan status contoh.",
        )
    }

    SectionCard(title = "Mode duty-cycle", subtitle = "Sementara dipilih manual") {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
            DutyMode.entries.take(3).forEach { mode ->
                OutlinedButton(onClick = { MeshService.setMode(context, mode) }) { Text(mode.label) }
            }
        }
        Column {
            DutyMode.entries.drop(3).forEach { mode ->
                Text(
                    "${mode.label}: advertise ${mode.advertiseWindowMs / 1000}s, scan ${mode.scanWindowMs / 1000}s, jeda ${mode.pauseMs / 1000}s",
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        Note("Target desain ≤3%/jam pada mode Trek masih harus diukur di ponsel nyata, bukan diasumsikan.")
    }
}
