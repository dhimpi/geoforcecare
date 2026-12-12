package id.geoforcecare.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.sync.SyncScheduler
import id.geoforcecare.ui.KeyValue
import id.geoforcecare.ui.Note
import id.geoforcecare.ui.SectionCard

@Composable
fun TripScreen() {
    val repository = remember { GfcRepository.get() }
    val trip by repository.trip.collectAsStateWithLifecycle()

    if (trip == null) {
        SectionCard(title = "Perjalanan", subtitle = "Belum ada perjalanan aktif") {
            Note("Aktivasi dilakukan lewat QR dari petugas. Buka ulang aplikasi atau hapus data aktivasi di layar awal untuk memindai QR baru.")
        }
    } else {
        ActiveTripCard()
    }

    SectionCard(title = "Kunci perangkat", subtitle = "ECDSA P-256 di Android Keystore") {
        val publicKey = remember { repository.deviceKeys.ensureKey() }
        if (publicKey == null) {
            Text("Keystore tidak tersedia di perangkat ini; unggahan bertanda tangan tidak akan berjalan.")
        } else {
            KeyValue("Algoritma", publicKey.algorithm)
            KeyValue("Panjang kunci", "${publicKey.params.curve.field.fieldSize} bit")
            KeyValue("Device id", repository.deviceIdHex())
            Note("Kunci privat tidak keluar dari Keystore. Public key didaftarkan ke server saat aktivasi.")
        }
    }
}

@Composable
private fun ActiveTripCard() {
    val context = LocalContext.current
    val repository = remember { GfcRepository.get() }
    val trip by repository.trip.collectAsStateWithLifecycle()
    val sync by repository.sync.collectAsStateWithLifecycle()
    val current = trip ?: return

    SectionCard(
        title = current.mountainName,
        subtitle = "Token ${current.bookingToken.take(8)}…",
    ) {
        KeyValue("Device id", repository.deviceIdHex())
        KeyValue("Sertifikat", if (repository.certificateJson() != null) "Terdaftar" else "Belum ada")
        KeyValue("Status server", sync.deviceStatus)
        KeyValue("Mode server", sync.mode ?: "—")
        KeyValue("Peringatan terverifikasi", sync.alerts.toString())

        KeyValue("Segmen", "${current.segNo}")
        KeyValue("Offset", "${current.offset}")
        KeyValue("Baterai", "${current.batteryPercent}%")

        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text("SOS")
            Switch(checked = current.sos, onCheckedChange = { repository.setSos(it) })
        }
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text("Peringatan diterima (alert_ack)")
            Switch(checked = current.alertAck, onCheckedChange = { repository.setAlertAck(it) })
        }

        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { repository.setSegment(current.segNo, 0, false, true) }) {
                Text("Segmen +0")
            }
            OutlinedButton(
                onClick = {
                    repository.setSegment(
                        (current.segNo + 1).coerceAtMost(1023),
                        0,
                        current.offTrail,
                        true,
                    )
                },
            ) { Text("Segmen +1") }
        }

        Button(onClick = { SyncScheduler.syncNow(context) }, modifier = Modifier.fillMaxWidth()) {
            Text("Sinkronkan peringatan")
        }
        if (sync.error != null) {
            Text(sync.error!!, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
        }

        Note("Segmen masih diisi manual; integrasi GPS ke graf jalur belum aktif.")
    }
}
