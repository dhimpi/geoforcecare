package id.geoforcecare.ui.screens

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import id.geoforcecare.BuildConfig
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.mesh.DutyMode
import id.geoforcecare.ui.KeyValue
import id.geoforcecare.ui.Note
import id.geoforcecare.ui.SectionCard

@Composable
fun SettingsScreen() {
    val context = LocalContext.current
    val repository = remember { GfcRepository.get() }

    SectionCard(title = "Izin", subtitle = "Diperlukan agar mesh bekerja di latar belakang") {
        permissionRow(context, "Bluetooth scan", Manifest.permission.BLUETOOTH_SCAN)
        permissionRow(context, "Bluetooth advertise", Manifest.permission.BLUETOOTH_ADVERTISE)
        permissionRow(context, "Bluetooth connect", Manifest.permission.BLUETOOTH_CONNECT)
        permissionRow(context, "Lokasi presisi", Manifest.permission.ACCESS_FINE_LOCATION)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            permissionRow(context, "Notifikasi", Manifest.permission.POST_NOTIFICATIONS)
        }
        Note("Tanpa izin Bluetooth, beacon dan relay tidak berjalan; aplikasi tidak mencari akal-akalan izin.")
    }

    SectionCard(title = "Duty-cycle", subtitle = "Pilih mode manual") {
        DutyMode.entries.forEach { mode ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(
                    onClick = { id.geoforcecare.mesh.MeshService.setMode(context, mode) },
                ) { Text(mode.label) }
                Text(
                    "radio ${(mode.radioRatio * 100).toInt()}% · GPS tiap ${mode.gpsEveryMs / 1000}s",
                )
            }
        }
        Note(
            "Mode otomatis (Camp/Trek/Burst/Siaga/Cadangan) dipilih dari gerak, baterai, dan status peringatan. " +
                "Angka rasio radio bukan angka daya; konsumsi daya harus diukur.",
        )
    }

    SectionCard(title = "Perangkat", subtitle = "Identitas dan kunci") {
        val publicKey = remember { repository.deviceKeys.ensureKey() }
        KeyValue("Device id", publicKey?.encoded?.take(8)?.joinToString("") { "%02x".format(it) } ?: "—")
        KeyValue("Kunci perjalanan", if (repository.tripKeys.hasKey()) "Tersimpan (terbungkus)" else "Belum ada")
        KeyValue("Versi", BuildConfig.VERSION_NAME)
        KeyValue("Build", if (BuildConfig.DEBUG) "debug" else "release")
    }

    SectionCard(title = "Batasan yang diketahui") {
        Note(
            "iOS di luar cakupan. Satelit/LoRa/tag hanya bearer opsional di roadmap, tidak didemokan sebagai " +
                "fitur jadi. Status gunung api tidak dihitung di perangkat; server yang mengambil dari MAGMA.",
        )
        Note(
            "GeoForceCare — infrastruktur kehadiran. Bukan kanal peringatan resmi PVMBG.",
        )
    }
}

@Composable
private fun permissionRow(context: android.content.Context, label: String, permission: String) {
    val granted = ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED
    KeyValue(label, if (granted) "Diberikan" else "Belum")
}
