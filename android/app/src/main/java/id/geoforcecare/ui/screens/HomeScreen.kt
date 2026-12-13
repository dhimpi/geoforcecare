package id.geoforcecare.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Block
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Sos
import androidx.compose.material.icons.filled.Sync
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material.icons.filled.WifiTethering
import androidx.compose.material.icons.filled.WifiTetheringOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.mesh.MeshController
import id.geoforcecare.mesh.MeshService
import id.geoforcecare.sync.SyncScheduler
import id.geoforcecare.ui.OfficialDisclaimer
import id.geoforcecare.ui.StatTile
import id.geoforcecare.ui.StatusBanner
import id.geoforcecare.ui.Tone
import id.geoforcecare.ui.formatAgo

/**
 * The first thing a person sees: is my presence being recorded, is there an
 * official alert, and (hikers) how do I ask for help. Technical detail lives in
 * Pengaturan → Detail teknis. MAGMA status is never fetched by the phone.
 */
@Composable
fun HomeScreen(onOpenAlerts: () -> Unit) {
    val context = LocalContext.current
    val repository = remember { GfcRepository.get() }
    val mesh by MeshController.status.collectAsStateWithLifecycle()
    val trip by repository.trip.collectAsStateWithLifecycle()
    val trust by repository.trust.collectAsStateWithLifecycle()
    val sync by repository.sync.collectAsStateWithLifecycle()
    val alerts by repository.alerts.collectAsStateWithLifecycle()
    val bundles by repository.bundleSummary.collectAsStateWithLifecycle()
    val hiker = repository.isHiker

    LaunchedEffect(Unit) { repository.refreshBundles() }

    if (trust.revoked) {
        StatusBanner(
            tone = Tone.Danger,
            icon = Icons.Filled.Block,
            title = "Perangkat ini dicabut",
            body = "Server mencabut sertifikat perangkat ini, jadi pemancar dan relay dimatikan. " +
                "Data yang sudah tersimpan tetap ada. Hubungi petugas pos untuk aktivasi ulang.",
        )
    }

    if (alerts.isNotEmpty()) {
        val first = alerts.first()
        val simulated = first.mode.equals("SIMULASI", ignoreCase = true)
        StatusBanner(
            tone = if (simulated) Tone.Warning else Tone.Danger,
            icon = Icons.Filled.Warning,
            title = (if (simulated) "SIMULASI · " else "") + first.levelText,
            body = if (alerts.size == 1) {
                "Ada peringatan terverifikasi untuk ${first.volcanoCode}. Baca rekomendasi lengkapnya."
            } else {
                "Ada ${alerts.size} peringatan terverifikasi. Baca rekomendasi lengkapnya."
            },
            actions = { Button(onClick = onOpenAlerts) { Text("Baca peringatan") } },
        )
    }

    if (hiker && trip?.sos == true) {
        StatusBanner(
            tone = Tone.Danger,
            icon = Icons.Filled.Sos,
            title = "SOS sedang dipancarkan",
            body = "Setiap beacon membawa tanda SOS sampai Anda membatalkannya. Tanda ini sampai ke posko " +
                "lewat ponsel lain di sekitar atau saat ponsel Anda mendapat internet. " +
                "Ini bukan panggilan telepon darurat.",
            actions = { OutlinedButton(onClick = { repository.setSos(false) }) { Text("Batalkan SOS") } },
        )
    }

    PresenceCard(hiker = hiker, revoked = trust.revoked, onStart = { MeshService.start(context) }, onStop = { MeshService.stop(context) })

    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (hiker) {
            StatTile(mesh.beaconsAdvertised.toString(), "Beacon terkirim", Modifier.weight(1f))
        }
        StatTile(mesh.peersSeen.toString(), "Ponsel terdeteksi", Modifier.weight(1f))
        if (!hiker) {
            StatTile(mesh.bundlesReceived.toString(), "Data diterima", Modifier.weight(1f))
        }
        StatTile(bundles.pending.toString(), "Menunggu unggah", Modifier.weight(1f))
    }

    if (hiker && trip != null && trip?.sos != true && !trust.revoked) {
        SosButton(onConfirm = {
            repository.setSos(true)
            if (!mesh.running) MeshService.start(context)
        })
    }

    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            "Sinkron terakhir: ${formatAgo(sync.lastSyncAt)}",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.weight(1f),
        )
        TextButton(onClick = { SyncScheduler.syncNow(context) }) {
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

    OfficialDisclaimer()
}

@Composable
private fun PresenceCard(hiker: Boolean, revoked: Boolean, onStart: () -> Unit, onStop: () -> Unit) {
    val repository = remember { GfcRepository.get() }
    val mesh by MeshController.status.collectAsStateWithLifecycle()
    val encoderReady = !hiker || repository.isEncoderReady()

    when {
        revoked -> Unit
        !mesh.running -> StatusBanner(
            tone = Tone.Warning,
            icon = Icons.Filled.WifiTetheringOff,
            title = if (hiker) "Pemancar mati" else "Relay mati",
            body = if (hiker) {
                "Nyalakan agar ponsel memancarkan kehadiran Anda dan posko bisa menghitung Anda saat terjadi bahaya."
            } else {
                "Nyalakan agar ponsel ini menerima peringatan dan membawa data pendaki ke server saat ada internet."
            },
            actions = { Button(onClick = onStart) { Text("Nyalakan") } },
        )
        !encoderReady -> StatusBanner(
            tone = Tone.Warning,
            icon = Icons.Filled.Warning,
            title = "Pemancar menyala, beacon belum terkirim",
            body = mesh.lastError ?: repository.encoderReason().ifEmpty { "Kunci perjalanan belum ada." },
            actions = { TextButton(onClick = onStop) { Text("Matikan") } },
        )
        else -> StatusBanner(
            tone = Tone.Good,
            icon = if (hiker) Icons.Filled.WifiTethering else Icons.Filled.CheckCircle,
            title = if (hiker) "Kehadiran Anda terpancar" else "Relay aktif",
            body = if (hiker) {
                "Ponsel memancarkan beacon terenkripsi dan menitipkannya ke ponsel lain di dekat Anda. " +
                    "Data sampai ke posko saat salah satu ponsel mendapat internet. Mode daya: ${mesh.mode.label}."
            } else {
                "Ponsel ini menerima peringatan bertanda tangan dan membawa data pendaki ke server saat ada " +
                    "internet. Mode daya: ${mesh.mode.label}."
            },
            actions = { TextButton(onClick = onStop) { Text("Matikan") } },
        )
    }
}

@Composable
private fun SosButton(onConfirm: () -> Unit) {
    var confirming by rememberSaveable { mutableStateOf(false) }
    Button(
        onClick = { confirming = true },
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 64.dp),
        colors = ButtonDefaults.buttonColors(
            containerColor = MaterialTheme.colorScheme.error,
            contentColor = MaterialTheme.colorScheme.onError,
        ),
    ) {
        Icon(Icons.Filled.Sos, contentDescription = null, modifier = Modifier.size(28.dp))
        Text("Kirim SOS", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(start = 12.dp))
    }
    if (confirming) {
        AlertDialog(
            onDismissRequest = { confirming = false },
            icon = { Icon(Icons.Filled.Sos, contentDescription = null) },
            title = { Text("Kirim tanda SOS?") },
            text = {
                Text(
                    "Tanda SOS ikut di setiap beacon sampai Anda membatalkannya, dan posko akan memprioritaskan Anda. " +
                        "Gunakan hanya bila Anda dalam bahaya atau butuh pertolongan. " +
                        "Bila ada sinyal telepon, hubungi juga 112.",
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        confirming = false
                        onConfirm()
                    },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = MaterialTheme.colorScheme.error,
                        contentColor = MaterialTheme.colorScheme.onError,
                    ),
                ) { Text("Kirim SOS") }
            },
            dismissButton = { TextButton(onClick = { confirming = false }) { Text("Batal") } },
        )
    }
}
