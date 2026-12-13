package id.geoforcecare.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Hiking
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.ui.ExpandableSection
import id.geoforcecare.ui.KeyValue
import id.geoforcecare.ui.Note
import id.geoforcecare.ui.SectionCard
import id.geoforcecare.ui.StatTile
import id.geoforcecare.ui.StatusBanner
import id.geoforcecare.ui.Tone

/** Hiker app only: what this phone currently reports about the trip. */
@Composable
fun TripScreen() {
    val repository = remember { GfcRepository.get() }
    val trip by repository.trip.collectAsStateWithLifecycle()
    val sync by repository.sync.collectAsStateWithLifecycle()
    val current = trip

    if (current == null) {
        StatusBanner(
            tone = Tone.Info,
            icon = Icons.Filled.Hiking,
            title = "Belum ada perjalanan aktif",
            body = "Perjalanan diaktifkan dengan QR dari petugas pos. Untuk perjalanan baru, buka " +
                "Pengaturan → Aktivasi ulang.",
        )
        return
    }

    SectionCard(title = current.mountainName, subtitle = "Perjalanan aktif · token booking tersimpan") {
        KeyValue("Status di server", deviceStatusLabel(sync.deviceStatus))
        KeyValue("Mode server", sync.mode ?: "—")
        KeyValue("Peringatan terverifikasi", sync.alerts.toString())
    }

    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        StatTile("${current.batteryPercent}%", "Baterai dilaporkan", Modifier.weight(1f))
        StatTile(if (current.moving) "Bergerak" else "Diam", "Gerak", Modifier.weight(1f))
        StatTile(if (current.offTrail) "Ya" else "Tidak", "Keluar jalur", Modifier.weight(1f))
    }

    SectionCard(title = "Yang ikut di beacon", subtitle = "Dikirim terenkripsi, ID berganti tiap 15 menit") {
        KeyValue("Segmen jalur", "${current.segNo} (posisi ${current.offset}/63)")
        KeyValue("SOS", if (current.sos) "Aktif" else "Tidak")
        KeyValue("Konfirmasi peringatan", if (current.alertAck) "Sudah" else "Belum")
        Note("Nama, NIK, dan nomor telepon tidak pernah ikut di beacon.")
    }

    ExpandableSection(title = "Kontrol demo", subtitle = "Posisi jalur diisi manual") {
        Note("GPS belum dipetakan ke graf jalur, jadi segmen digeser manual untuk demo.")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
            OutlinedButton(
                onClick = { repository.setSegment(current.segNo, 0, current.offTrail, true) },
                modifier = Modifier.weight(1f),
            ) { Text("Ulang segmen") }
            OutlinedButton(
                onClick = {
                    repository.setSegment((current.segNo + 1).coerceAtMost(1023), 0, current.offTrail, true)
                },
                modifier = Modifier.weight(1f),
            ) { Text("Segmen berikutnya") }
        }
    }
}

internal fun deviceStatusLabel(status: String): String = when (status.lowercase()) {
    "active", "valid", "ok" -> "Aktif"
    "revoked" -> "Dicabut"
    "unknown", "" -> "Belum diketahui"
    else -> status
}
