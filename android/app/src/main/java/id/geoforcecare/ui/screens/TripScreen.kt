package id.geoforcecare.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.sync.SyncScheduler
import id.geoforcecare.ui.KeyValue
import id.geoforcecare.ui.Note
import id.geoforcecare.ui.SectionCard
import kotlinx.coroutines.launch

@Composable
fun TripScreen() {
    val repository = GfcRepository.get()
    val trip by repository.trip.collectAsStateWithLifecycle()

    if (trip == null) {
        ActivationCard()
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
private fun ActivationCard() {
    val context = LocalContext.current
    val repository = GfcRepository.get()
    val scope = rememberCoroutineScope()
    var token by remember { mutableStateOf("") }
    var tripIdHex by remember { mutableStateOf("") }
    var deviceKeyHex by remember { mutableStateOf("") }
    var mountain by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    SectionCard(title = "Aktivasi perjalanan", subtitle = "Mendaftarkan perangkat ke backend GFC") {
        OutlinedTextField(
            value = token,
            onValueChange = { token = it },
            label = { Text("Booking token") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            value = tripIdHex,
            onValueChange = { tripIdHex = it.trim() },
            label = { Text("Trip id (32 hex)") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            value = deviceKeyHex,
            onValueChange = { deviceKeyHex = it.trim() },
            label = { Text("Device key (32 hex)") },
            supportingText = { Text("Diberikan operator saat registrasi; tidak dikirim ke server.") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            value = mountain,
            onValueChange = { mountain = it },
            label = { Text("Nama gunung") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )

        if (error != null) {
            Text(error!!, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
        }

        Button(
            modifier = Modifier.fillMaxWidth(),
            enabled = !busy,
            onClick = {
                error = null
                busy = true
                scope.launch {
                    repository.activate(token, tripIdHex, deviceKeyHex, mountain).fold(
                        onSuccess = {
                            busy = false
                            SyncScheduler.syncNow(context)
                        },
                        onFailure = {
                            busy = false
                            error = it.message ?: "Aktivasi gagal"
                        },
                    )
                }
            },
        ) {
            if (busy) {
                CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
            } else {
                Text("Aktifkan perangkat")
            }
        }

        Note(
            "Operator mendaftarkan trip lebih dulu (POST /api/v1/gfc/trips/register) dan memberi booking token, " +
                "trip id, serta device key. Aktivasi mendaftarkan public key perangkat dan menurunkan kunci " +
                "perjalanan secara lokal.",
        )
    }
}

@Composable
private fun ActiveTripCard() {
    val context = LocalContext.current
    val repository = GfcRepository.get()
    val trip by repository.trip.collectAsStateWithLifecycle()
    val sync by repository.sync.collectAsStateWithLifecycle()
    val current = trip ?: return

    SectionCard(
        title = current.mountainName,
        subtitle = "Token ${current.bookingToken.take(8)}…",
        trailing = {
            OutlinedButton(onClick = { repository.deactivateTrip() }) { Text("Tutup") }
        },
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
