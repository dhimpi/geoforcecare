package id.geoforcecare.ui.screens

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import id.geoforcecare.BuildConfig
import id.geoforcecare.R
import id.geoforcecare.activation.ActivationPayload
import id.geoforcecare.activation.ActivationPayloadParser
import id.geoforcecare.data.AppVariant
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.sync.ApiException
import id.geoforcecare.ui.ExpandableSection
import id.geoforcecare.ui.Note
import id.geoforcecare.ui.SectionCard
import id.geoforcecare.ui.StatusBanner
import id.geoforcecare.ui.Tone
import kotlinx.coroutines.launch

/**
 * First-run screen: scan the operator QR (or type the same fields) and activate
 * this phone. The QR kind must match the APK variant; the Keystore keypair is
 * created locally and never leaves the device.
 */
@Composable
fun ActivationScreen(onActivated: () -> Unit) {
    val repository = remember { GfcRepository.get() }
    val variant = repository.variant
    val hiker = variant == AppVariant.Hiker
    val scope = rememberCoroutineScope()

    var qrError by remember { mutableStateOf<String?>(null) }
    var activationError by remember { mutableStateOf<String?>(null) }
    var unreachable by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var scanned by remember { mutableStateOf<ActivationPayload?>(null) }

    var apiBase by remember { mutableStateOf(BuildConfig.GFC_API_BASE_URL) }
    var tripId by remember { mutableStateOf("") }
    var volcano by remember { mutableStateOf("MAR") }
    var epochStart by remember { mutableStateOf((System.currentTimeMillis() / 900_000).toString()) }
    var epochEnd by remember { mutableStateOf((System.currentTimeMillis() / 900_000 + 96).toString()) }
    var bookingToken by remember { mutableStateOf("") }
    var deviceKey by remember { mutableStateOf("") }
    var operatorToken by remember { mutableStateOf("") }

    fun apply(payload: ActivationPayload) {
        scanned = payload
        apiBase = payload.apiBaseUrl ?: apiBase
        tripId = payload.tripIdHex ?: tripId
        volcano = payload.volcanoCode ?: volcano
        epochStart = payload.epochStart?.toString() ?: epochStart
        epochEnd = payload.epochEnd?.toString() ?: epochEnd
        bookingToken = payload.bookingToken ?: bookingToken
        deviceKey = payload.deviceKeyHex ?: deviceKey
        qrError = null
        activationError = null
    }

    fun activate() {
        val payload = ActivationPayload(
            version = 1,
            kind = variant.kind,
            apiBaseUrl = apiBase.trim().ifEmpty { null },
            tripIdHex = tripId.trim().ifEmpty { null },
            volcanoCode = volcano.trim().ifEmpty { null },
            epochStart = epochStart.trim().toLongOrNull(),
            epochEnd = epochEnd.trim().toLongOrNull(),
            bookingToken = bookingToken.trim().ifEmpty { null },
            deviceKeyHex = deviceKey.trim().ifEmpty { null },
        )
        busy = true
        qrError = null
        activationError = null
        unreachable = false
        scope.launch {
            repository.activate(payload, bookingToken, deviceKey, operatorToken).fold(
                onSuccess = { onActivated() },
                onFailure = {
                    activationError = it.message ?: "Aktivasi gagal."
                    unreachable = it is ApiException && it.status == null
                },
            )
            busy = false
        }
    }

    val scanner = rememberLauncherForActivityResult(ScanContract()) { result ->
        val raw = result.contents ?: return@rememberLauncherForActivityResult
        val payload = ActivationPayloadParser.parse(raw)
        if (payload == null) {
            qrError = "QR ini bukan QR aktivasi GeoForceCare. Minta QR aktivasi ke petugas pos."
            return@rememberLauncherForActivityResult
        }
        if (payload.kind != variant.kind) {
            val other = AppVariant.entries.firstOrNull { it.kind == payload.kind }?.label ?: payload.kind
            qrError = "QR ini untuk $other, bukan ${variant.label}. Pasang aplikasi yang sesuai atau minta QR lain."
            return@rememberLauncherForActivityResult
        }
        apply(payload)
    }

    val missing = buildList {
        if (hiker) {
            if (tripId.isBlank()) add("ID perjalanan")
            if (bookingToken.isBlank()) add("token booking")
            if (deviceKey.isBlank()) add("kunci perangkat")
        } else if (operatorToken.isBlank()) {
            add("token operator")
        }
    }

    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Surface(
                    shape = RoundedCornerShape(16.dp),
                    color = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(64.dp),
                ) {
                    Image(
                        painter = painterResource(R.drawable.ic_launcher_foreground),
                        contentDescription = null,
                        modifier = Modifier.fillMaxSize(),
                    )
                }
                Column {
                    Text("GeoForceCare", style = MaterialTheme.typography.headlineSmall)
                    Text(variant.label, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary)
                }
            }

            Text(
                if (hiker) {
                    "Ponsel ini akan memancarkan kehadiran Anda selama pendakian dan menerima peringatan " +
                        "bertanda tangan, juga di jalur tanpa sinyal."
                } else {
                    "Ponsel ini akan menerima peringatan bertanda tangan dan membantu membawa data pendaki " +
                        "ke server. Tidak ada beacon perjalanan dari ponsel warga."
                },
                style = MaterialTheme.typography.bodyLarge,
            )

            SectionCard(title = "Cara aktivasi") {
                Step(1, "Minta QR aktivasi ke petugas pos${if (hiker) " saat mendaftar naik" else ""}.")
                Step(2, "Ketuk \"Pindai QR\" dan arahkan kamera ke QR.")
                Step(3, if (hiker) "Ketuk \"Aktifkan\". Selesai." else "Petugas mengisi token operator, lalu ketuk \"Aktifkan\".")
            }

            Button(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 56.dp),
                onClick = {
                    scanner.launch(
                        ScanOptions()
                            .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                            .setPrompt("Arahkan kamera ke QR aktivasi")
                            .setBeepEnabled(false)
                            .setOrientationLocked(true),
                    )
                },
            ) {
                Icon(Icons.Filled.QrCodeScanner, contentDescription = null)
                Text("Pindai QR", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(start = 12.dp))
            }

            qrError?.let { message ->
                StatusBanner(tone = Tone.Danger, icon = Icons.Filled.ErrorOutline, title = "QR ditolak", body = message)
            }

            scanned?.let { payload ->
                StatusBanner(
                    tone = if (missing.isEmpty()) Tone.Good else Tone.Info,
                    icon = Icons.Filled.CheckCircle,
                    title = "QR terbaca${payload.volcanoCode?.let { " · $it" } ?: ""}",
                    body = if (missing.isEmpty()) {
                        "Data aktivasi lengkap. Ketuk \"Aktifkan\"."
                    } else {
                        "Masih perlu: ${missing.joinToString(", ")}."
                    },
                )
            }

            if (!hiker) {
                OutlinedTextField(
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("Token operator") },
                    supportingText = { Text("Diisi petugas. Tidak disimpan di ponsel.") },
                    onValueChange = { operatorToken = it },
                    singleLine = true,
                    value = operatorToken,
                    visualTransformation = PasswordVisualTransformation(),
                )
            }

            ExpandableSection(title = "Isi manual", subtitle = "Bila kamera tidak tersedia atau QR tidak lengkap") {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Field("Alamat server", apiBase, { apiBase = it }, "Contoh: https://gfc.example.id")
                    if (hiker) {
                        Field("ID perjalanan", tripId, { tripId = it }, "32 karakter heksadesimal dari petugas")
                    }
                    Field("Kode gunung", volcano, { volcano = it }, "Contoh: MAR")
                    if (hiker) {
                        Field("Token booking", bookingToken, { bookingToken = it }, "Dari petugas atau tiket")
                        Field("Kunci perangkat", deviceKey, { deviceKey = it }, "32 karakter heksadesimal dari petugas")
                        OutlinedTextField(
                            modifier = Modifier.fillMaxWidth(),
                            label = { Text("Token operator (opsional)") },
                            onValueChange = { operatorToken = it },
                            singleLine = true,
                            value = operatorToken,
                            visualTransformation = PasswordVisualTransformation(),
                        )
                        Field("Awal perjalanan (epoch 15 menit)", epochStart, { epochStart = it }, null, numeric = true)
                        Field("Akhir perjalanan (epoch 15 menit)", epochEnd, { epochEnd = it }, null, numeric = true)
                    }
                    Note("Kunci ECDSA P-256 dibuat di Android Keystore saat aktivasi dan tidak pernah keluar dari ponsel.")
                }
            }

            Button(
                enabled = !busy && missing.isEmpty(),
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 56.dp),
                onClick = { activate() },
            ) { Text(if (busy) "Mengaktifkan…" else "Aktifkan", style = MaterialTheme.typography.titleMedium) }

            if (missing.isNotEmpty() && scanned == null) {
                Note("Pindai QR terlebih dahulu, atau lengkapi ${missing.joinToString(", ")} lewat Isi manual.")
            }

            activationError?.let { message ->
                StatusBanner(
                    tone = Tone.Danger,
                    icon = Icons.Filled.ErrorOutline,
                    title = "Aktivasi gagal",
                    body = if (unreachable) {
                        "$message Bila memakai server lokal lewat USB, jalankan adb reverse tcp:8001 tcp:8001."
                    } else {
                        message
                    },
                )
            }

            TextButton(onClick = { repository.deactivate() }, modifier = Modifier.align(Alignment.CenterHorizontally)) {
                Text("Hapus sisa data aktivasi")
            }
        }
    }
}

@Composable
private fun Step(number: Int, text: String) {
    Row(modifier = Modifier.padding(vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Surface(shape = RoundedCornerShape(50), color = MaterialTheme.colorScheme.primaryContainer, modifier = Modifier.size(24.dp)) {
            Box(contentAlignment = Alignment.Center) {
                Text(
                    number.toString(),
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onPrimaryContainer,
                )
            }
        }
        Text(text, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
    }
}

@Composable
private fun Field(
    label: String,
    value: String,
    onChange: (String) -> Unit,
    hint: String?,
    numeric: Boolean = false,
) {
    OutlinedTextField(
        modifier = Modifier.fillMaxWidth(),
        label = { Text(label) },
        supportingText = if (hint != null) { { Text(hint) } } else null,
        onValueChange = onChange,
        singleLine = true,
        value = value,
        keyboardOptions = if (numeric) KeyboardOptions(keyboardType = KeyboardType.Number) else KeyboardOptions.Default,
    )
}
