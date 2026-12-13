package id.geoforcecare.ui.screens

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.geoforcecare.BuildConfig
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.mesh.DutyMode
import id.geoforcecare.mesh.MeshController
import id.geoforcecare.mesh.MeshService
import id.geoforcecare.ui.ExpandableSection
import id.geoforcecare.ui.KeyValue
import id.geoforcecare.ui.Note
import id.geoforcecare.ui.SectionCard
import id.geoforcecare.ui.StateDot
import id.geoforcecare.ui.formatUnixTime

@Composable
fun SettingsScreen(onDeactivated: () -> Unit) {
    val context = LocalContext.current
    val repository = remember { GfcRepository.get() }
    val mesh by MeshController.status.collectAsStateWithLifecycle()
    val trust by repository.trust.collectAsStateWithLifecycle()
    val sync by repository.sync.collectAsStateWithLifecycle()

    PermissionsCard()

    SectionCard(title = "Mode daya", subtitle = "Biasanya berganti otomatis; pilih manual bila perlu") {
        Column(modifier = Modifier.selectableGroup()) {
            DutyMode.entries.forEach { mode ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 56.dp)
                        .selectable(
                            selected = mesh.mode == mode,
                            onClick = { MeshService.setMode(context, mode) },
                            role = Role.RadioButton,
                        ),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = mesh.mode == mode, onClick = null)
                    Column(modifier = Modifier.padding(start = 12.dp)) {
                        Text(mode.label, style = MaterialTheme.typography.bodyLarge)
                        Text(
                            modeDescription(mode),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
        Note("Konsumsi daya tiap mode belum diukur di ponsel nyata; angka target belum boleh dianggap hasil.")
    }

    if (repository.isHiker) {
        UploadQueueSection(
            title = "Antrean unggahan",
            subtitle = "Beacon Anda dan data pendaki lain yang dititipkan",
        )
    }

    ExpandableSection(title = "Detail teknis", subtitle = "Untuk petugas dan pengujian") {
        KeyValue("Varian aplikasi", repository.variant.label)
        KeyValue("Device id", repository.deviceIdHex())
        KeyValue("Kunci perjalanan", if (repository.tripKeys.hasKey()) "Tersimpan (terbungkus Keystore)" else "Belum ada")
        if (repository.isHiker) {
            KeyValue("Codec beacon", if (repository.isEncoderReady()) "Siap" else "Belum aktif")
        }
        KeyValue("Akar kepercayaan", if (trust.rootLoaded) "Tersimpan" else "Belum dimuat")
        KeyValue("Rantai sertifikat", if (trust.chainValid) "Valid" else "Belum valid")
        KeyValue("Wilayah", trust.regionId ?: "—")
        KeyValue("Nomor revokasi", trust.revocationSeq?.toString() ?: "—")
        KeyValue("Status di server", deviceStatusLabel(sync.deviceStatus))
        KeyValue("Sinkron terakhir", formatUnixTime(sync.lastSyncAt))
        KeyValue("Rasio radio (${mesh.mode.label})", "%.0f%%".format(mesh.mode.radioRatio * 100))
        KeyValue("Versi", "${BuildConfig.VERSION_NAME} (${if (BuildConfig.DEBUG) "debug" else "release"})")
        Note("Kunci privat ECDSA P-256 tidak pernah keluar dari Android Keystore.")
    }

    SectionCard(title = "Tentang", subtitle = "GeoForceCare — infrastruktur kehadiran") {
        Note(
            "GeoForceCare tidak menerbitkan status gunung api dan tidak memerintahkan evakuasi. Status dan " +
                "rekomendasi resmi berasal dari MAGMA Indonesia, PVMBG, lewat server GeoForceCare. " +
                "Bukan kanal peringatan resmi PVMBG.",
        )
        Note("iOS belum didukung. Satelit/LoRa hanya rencana lanjutan, bukan fitur aplikasi ini.")
    }

    ReactivateCard(onConfirmed = {
        MeshService.stop(context)
        repository.deactivate()
        onDeactivated()
    })
}

@Composable
private fun PermissionsCard() {
    val context = LocalContext.current
    val permissions = buildList {
        // Android 12+ split Bluetooth into runtime permissions; older versions grant
        // them at install time, so only location is a runtime question there.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            add("Bluetooth (pindai)" to Manifest.permission.BLUETOOTH_SCAN)
            add("Bluetooth (pancar)" to Manifest.permission.BLUETOOTH_ADVERTISE)
            add("Bluetooth (sambung)" to Manifest.permission.BLUETOOTH_CONNECT)
        }
        add("Lokasi presisi" to Manifest.permission.ACCESS_FINE_LOCATION)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            add("Notifikasi" to Manifest.permission.POST_NOTIFICATIONS)
        }
    }
    val missing = permissions.count { (_, permission) ->
        ContextCompat.checkSelfPermission(context, permission) != PackageManager.PERMISSION_GRANTED
    }

    SectionCard(
        title = "Izin",
        subtitle = if (missing == 0) "Semua izin sudah diberikan" else "$missing izin belum diberikan",
    ) {
        permissions.forEach { (label, permission) ->
            val granted = ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(label, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                StateDot(on = granted, label = if (granted) "Diberikan" else "Belum")
            }
        }
        if (missing > 0) {
            OutlinedButton(
                onClick = {
                    context.startActivity(
                        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
                            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                    )
                },
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 8.dp),
            ) { Text("Buka pengaturan izin") }
        }
        Note("Tanpa izin Bluetooth, beacon dan relay tidak berjalan. Lokasi dipakai untuk mencatat posisi relay.")
    }
}

@Composable
private fun ReactivateCard(onConfirmed: () -> Unit) {
    var confirming by rememberSaveable { mutableStateOf(false) }
    SectionCard(title = "Aktivasi ulang", subtitle = "Untuk perjalanan baru atau ganti petugas") {
        Note("Menghapus sertifikat, kunci perjalanan, dan data aktivasi dari ponsel ini. Anda perlu QR baru dari petugas.")
        OutlinedButton(
            onClick = { confirming = true },
            colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.error),
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 8.dp),
        ) { Text("Hapus aktivasi") }
    }
    if (confirming) {
        AlertDialog(
            onDismissRequest = { confirming = false },
            title = { Text("Hapus aktivasi?") },
            text = {
                Text(
                    "Pemancar akan dimatikan dan ponsel ini kembali ke layar aktivasi. " +
                        "Data yang belum terunggah tetap tersimpan dan diunggah setelah aktivasi berikutnya, selama belum kedaluwarsa.",
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        confirming = false
                        onConfirmed()
                    },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = MaterialTheme.colorScheme.error,
                        contentColor = MaterialTheme.colorScheme.onError,
                    ),
                ) { Text("Hapus") }
            },
            dismissButton = { TextButton(onClick = { confirming = false }) { Text("Batal") } },
        )
    }
}

private fun modeDescription(mode: DutyMode): String = when (mode) {
    DutyMode.CAMP -> "Diam lama atau berkemah: paling hemat, GPS mati"
    DutyMode.TREK -> "Sedang berjalan: beacon rutin"
    DutyMode.BURST -> "Bertemu ponsel lain: tukar data lebih cepat"
    DutyMode.STANDBY -> "Ada peringatan atau SOS: paling sering memancar"
    DutyMode.RESERVE -> "Baterai rendah: berhenti me-relay, beacon jarang"
    DutyMode.GATEWAY -> "Ponsel petugas pos: memindai terus dan langsung mengunggah"
}
