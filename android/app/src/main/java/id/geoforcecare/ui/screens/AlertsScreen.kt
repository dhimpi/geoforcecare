package id.geoforcecare.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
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
import java.text.DateFormat
import java.util.Date

/**
 * Only alerts whose Ed25519 signature verified on this device appear here. The
 * list comes from `/api/v1/gfc/sync`; an unverified alert is never rendered.
 */
@Composable
fun AlertsScreen() {
    val context = LocalContext.current
    val repository = remember { GfcRepository.get() }
    val alerts by repository.alerts.collectAsStateWithLifecycle()
    val sync by repository.sync.collectAsStateWithLifecycle()

    SectionCard(
        title = "Peringatan resmi",
        subtitle = if (alerts.isEmpty()) "Belum ada peringatan terverifikasi" else "${alerts.size} peringatan",
        trailing = {
            Button(onClick = { SyncScheduler.syncNow(context) }) { Text("Sinkronkan") }
        },
    ) {
        KeyValue("Mode server", sync.mode ?: "—")
        KeyValue("Status perangkat", sync.deviceStatus)
        KeyValue(
            "Sinkron terakhir",
            sync.lastSyncAt.takeIf { it > 0 }
                ?.let { DateFormat.getDateTimeInstance().format(Date(it * 1000)) }
                ?: "Belum pernah",
        )
        if (sync.error != null) {
            Text(sync.error!!, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
        }

        if (alerts.isEmpty()) {
            Note(
                "Aplikasi hanya menampilkan peringatan yang tanda tangannya berhasil diverifikasi. " +
                    "Jika daftar kosong, server belum mengirim peringatan aktif untuk mode ini.",
            )
        } else {
            alerts.forEach { alert ->
                Column(modifier = Modifier.fillMaxWidth()) {
                    Text(alert.levelText, style = MaterialTheme.typography.titleSmall)
                    Text(alert.recommendationText, style = MaterialTheme.typography.bodySmall)
                    Note(
                        "Sumber ${alert.source} · ${alert.volcanoCode} · ${alert.mode} · " +
                            "berlaku sampai ${DateFormat.getDateTimeInstance().format(Date(alert.expiresAt * 1000))}",
                    )
                }
            }
        }
    }

    SectionCard(title = "Batas peran", subtitle = "Bukan kanal peringatan resmi PVMBG") {
        Note(
            "GFC tidak menerbitkan status gunung api dan tidak memerintahkan evakuasi. Informasi resmi " +
                "berasal dari MAGMA Indonesia, PVMBG; perintah evakuasi adalah wewenang BPBD/pemda.",
        )
    }
}
