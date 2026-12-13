package id.geoforcecare.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.NotificationsNone
import androidx.compose.material.icons.filled.Sync
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.data.VerifiedAlert
import id.geoforcecare.sync.SyncScheduler
import id.geoforcecare.ui.KeyValue
import id.geoforcecare.ui.Note
import id.geoforcecare.ui.OfficialDisclaimer
import id.geoforcecare.ui.StatusBanner
import id.geoforcecare.ui.Tone
import id.geoforcecare.ui.formatAgo
import id.geoforcecare.ui.formatUnixTime
import org.json.JSONObject

/**
 * Only alerts whose Ed25519 signature verified on this device appear here. Level
 * and recommendation text are shown exactly as signed (verbatim from MAGMA), with
 * source, MAGMA publication time, time received on this phone, and a SIMULASI
 * label when the alert is not live (CLAUDE.md §2.2, §8).
 */
@Composable
fun AlertsScreen() {
    val context = LocalContext.current
    val repository = remember { GfcRepository.get() }
    val alerts by repository.alerts.collectAsStateWithLifecycle()
    val sync by repository.sync.collectAsStateWithLifecycle()
    val trip by repository.trip.collectAsStateWithLifecycle()

    Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Column(modifier = Modifier.weight(1f)) {
            Text("Sinkron terakhir: ${formatAgo(sync.lastSyncAt)}", style = MaterialTheme.typography.bodyMedium)
            Text(
                "Mode server: ${sync.mode ?: "—"}",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        FilledTonalButton(onClick = { SyncScheduler.syncNow(context) }) {
            Icon(Icons.Filled.Sync, contentDescription = null, modifier = Modifier.size(18.dp))
            Text("Sinkronkan", modifier = Modifier.padding(start = 6.dp))
        }
    }
    if (sync.error != null) {
        Text(
            "Sinkronisasi gagal: ${sync.error}",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.error,
        )
    }

    if (alerts.isEmpty()) {
        StatusBanner(
            tone = Tone.Info,
            icon = Icons.Filled.NotificationsNone,
            title = "Belum ada peringatan",
            body = "Aplikasi hanya menampilkan peringatan yang tanda tangannya sah. Daftar kosong berarti " +
                "server belum mengirim peringatan aktif untuk mode ini, atau ponsel belum sinkron.",
        )
    } else {
        alerts.forEach { alert ->
            AlertCard(
                alert = alert,
                showAck = repository.isHiker && trip != null,
                acknowledged = trip?.alertAck == true,
                onAcknowledge = { repository.setAlertAck(true) },
            )
        }
    }

    OfficialDisclaimer()
}

@Composable
private fun AlertCard(
    alert: VerifiedAlert,
    showAck: Boolean,
    acknowledged: Boolean,
    onAcknowledge: () -> Unit,
) {
    val simulated = alert.mode.equals("SIMULASI", ignoreCase = true)
    val publishedAt = remember(alert.signedAlertJson) {
        runCatching { JSONObject(alert.signedAlertJson).optLong("magma_published_at") }.getOrDefault(0L)
    }

    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(16.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLowest),
        border = CardDefaults.outlinedCardBorder(),
    ) {
        if (simulated) {
            Surface(color = MaterialTheme.colorScheme.tertiaryContainer, modifier = Modifier.fillMaxWidth()) {
                Text(
                    "SIMULASI — latihan, bukan kejadian nyata",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onTertiaryContainer,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                )
            }
        }
        Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                "${alert.volcanoCode} · ${alert.mode}",
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            SelectionContainer {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        alert.levelText,
                        style = MaterialTheme.typography.titleLarge,
                        modifier = Modifier.semantics { heading() },
                    )
                    Text(
                        "Rekomendasi",
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.primary,
                    )
                    Text(alert.recommendationText, style = MaterialTheme.typography.bodyLarge)
                }
            }
            HorizontalDivider(modifier = Modifier.padding(vertical = 4.dp))
            KeyValue("Sumber", alert.source)
            KeyValue("Waktu terbit MAGMA", formatUnixTime(publishedAt))
            KeyValue("Diterima ponsel ini", formatUnixTime(alert.receivedAt))
            KeyValue("Berlaku sampai", formatUnixTime(alert.expiresAt))
            KeyValue("Diterima lewat", if (alert.viaEws) "Ponsel lain (mesh)" else "Server GeoForceCare")

            if (showAck) {
                if (acknowledged) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier.padding(top = 8.dp),
                    ) {
                        Icon(
                            Icons.Filled.CheckCircle,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.primary,
                        )
                        Text("Anda sudah mengonfirmasi peringatan", style = MaterialTheme.typography.bodyMedium)
                    }
                } else {
                    Button(onClick = onAcknowledge, modifier = Modifier.fillMaxWidth().padding(top = 8.dp)) {
                        Text("Saya sudah membaca peringatan ini")
                    }
                    Note("Konfirmasi ikut di beacon berikutnya, jadi posko tahu peringatan sudah sampai ke Anda.")
                }
            }
        }
    }
}
