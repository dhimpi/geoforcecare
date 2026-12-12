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
 * the phone has no MAGMA credential and must never talk to PVMBG directly, so the
 * card says so instead of showing a placeholder level.
 */
@Composable
fun StatusScreen() {
    val context = LocalContext.current
    val mesh by MeshController.status.collectAsStateWithLifecycle()
    val trip by GfcRepository.get().trip.collectAsStateWithLifecycle()
    val repository = remember { GfcRepository.get() }

    SectionCard(
        title = "Node mesh",
        subtitle = if (mesh.running) "Aktif · ${mesh.mode.label}" else "Tidak aktif",
        trailing = {
            if (mesh.running) {
                OutlinedButton(onClick = { MeshService.stop(context) }) { Text("Hentikan") }
            } else {
                Button(onClick = { MeshService.start(context) }) { Text("Jalankan") }
            }
        },
    ) {
        KeyValue("Beacon terkirim", mesh.beaconsAdvertised.toString())
        KeyValue("Peer terdeteksi", mesh.peersSeen.toString())
        KeyValue("Bundel diterima", mesh.bundlesReceived.toString())
        KeyValue("Codec beacon", if (mesh.encoderReady) "Siap" else "Belum aktif")
        KeyValue("Rasio radio", "%.0f%%".format(mesh.mode.radioRatio * 100))

        if (!mesh.encoderReady) {
            Note(mesh.lastError ?: repository.encoderReason().ifEmpty { "Kunci perjalanan belum ada." })
        }
    }

    SectionCard(title = "Perjalanan", subtitle = trip?.mountainName ?: "Belum diaktivasi") {
        val current = trip
        if (current == null) {
            Note("Aktivasi perangkat diperlukan sebelum beacon bisa dipancarkan. Buka tab Perjalanan.")
        } else {
            KeyValue("Segmen", "${current.segNo} · offset ${current.offset}")
            KeyValue("Bergerak", if (current.moving) "Ya" else "Tidak")
            KeyValue("Baterai", "${current.batteryPercent}%")
            KeyValue("SOS", if (current.sos) "Aktif" else "Tidak")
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
