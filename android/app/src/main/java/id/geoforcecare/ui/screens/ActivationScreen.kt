package id.geoforcecare.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.text.KeyboardOptions
import androidx.activity.compose.rememberLauncherForActivityResult
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import id.geoforcecare.BuildConfig
import id.geoforcecare.activation.ActivationPayload
import id.geoforcecare.activation.ActivationPayloadParser
import id.geoforcecare.data.AppVariant
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.ui.Note
import id.geoforcecare.ui.SectionCard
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
    val scope = rememberCoroutineScope()

    var error by remember { mutableStateOf<String?>(null) }
    var activationError by remember { mutableStateOf<String?>(null) }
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
        error = null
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
        error = null
        activationError = null
        scope.launch {
            repository.activate(payload, bookingToken, deviceKey, operatorToken).fold(
                onSuccess = { onActivated() },
                onFailure = { activationError = it.message ?: "Aktivasi gagal" },
            )
            busy = false
        }
    }

    val scanner = rememberLauncherForActivityResult(ScanContract()) { result ->
        val raw = result.contents ?: return@rememberLauncherForActivityResult
        val payload = ActivationPayloadParser.parse(raw)
        if (payload == null) {
            error = "QR bukan payload aktivasi GeoForceCare v1."
            return@rememberLauncherForActivityResult
        }
        if (payload.kind != variant.kind) {
            val other = AppVariant.entries.firstOrNull { it.kind == payload.kind }?.label ?: payload.kind
            error = "QR Code ini untuk ${other}, bukan ${variant.label}. Proses dihentikan."
            return@rememberLauncherForActivityResult
        }
        apply(payload)
    }

    val missing = when (variant) {
        AppVariant.Hiker -> buildList {
            if (tripId.isBlank()) add("trip_id")
            if (bookingToken.isBlank()) add("booking_token")
            if (deviceKey.isBlank()) add("device_key")
        }
        AppVariant.Krb -> if (operatorToken.isBlank()) listOf("token operator") else emptyList()
    }

    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("GeoForceCare", style = MaterialTheme.typography.headlineSmall)
            Text(
                variant.label,
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.primary,
            )
            Text(
                when (variant) {
                    AppVariant.Hiker ->
                        "Pindai QR aktivasi perjalanan dari petugas. Aplikasi ini memancarkan beacon dan menerima peringatan dini."
                    AppVariant.Krb ->
                        "Pindai QR aktivasi warga KRB dari petugas. Aplikasi ini menerima peringatan dini dan menjadi relay data, tanpa beacon perjalanan."
                },
                style = MaterialTheme.typography.bodySmall,
            )

            Button(
                modifier = Modifier.fillMaxWidth(),
                onClick = {
                    scanner.launch(
                        ScanOptions()
                            .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                            .setPrompt("Pindai QR aktivasi")
                            .setBeepEnabled(false)
                            .setOrientationLocked(true),
                    )
                },
            ) { Text("Pindai QR Aktivasi") }

            if (error != null) {
                SectionCard(title = "QR ditolak") {
                    Text(
                        error ?: "",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }

            if (scanned != null) {
                SectionCard(
                    title = "QR terbaca",
                    subtitle = scanned?.volcanoCode ?: variant.label,
                ) {
                    Text(
                        "kind = ${scanned?.kind}",
                        style = MaterialTheme.typography.bodySmall,
                    )
                    Text(
                        "api = ${scanned?.apiBaseUrl ?: apiBase}",
                        style = MaterialTheme.typography.bodySmall,
                    )
                    if (variant == AppVariant.Hiker) {
                        Note("booking_token dan device_key dari petugas masih diperlukan backend; isi di bawah bila QR tidak memuatnya.")
                    } else {
                        Note("Aktivasi KRB hanya lewat operator; masukkan token operator di bawah.")
                    }
                }
            }

            SectionCard(title = "Data aktivasi", subtitle = "Dapat diisi manual bila kamera tidak tersedia") {
                OutlinedTextField(
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("API base URL") },
                    onValueChange = { apiBase = it },
                    singleLine = true,
                    value = apiBase,
                )
                if (variant == AppVariant.Hiker) {
                    OutlinedTextField(
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("trip_id (32 hex)") },
                        onValueChange = { tripId = it },
                        singleLine = true,
                        value = tripId,
                    )
                }
                OutlinedTextField(
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("volcano_code") },
                    onValueChange = { volcano = it },
                    singleLine = true,
                    value = volcano,
                )
                if (variant == AppVariant.Hiker) {
                    OutlinedTextField(
                        modifier = Modifier.fillMaxWidth(),
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        label = { Text("epoch_start") },
                        onValueChange = { epochStart = it },
                        singleLine = true,
                        value = epochStart,
                    )
                    OutlinedTextField(
                        modifier = Modifier.fillMaxWidth(),
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        label = { Text("epoch_end") },
                        onValueChange = { epochEnd = it },
                        singleLine = true,
                        value = epochEnd,
                    )
                    OutlinedTextField(
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("booking_token (dari petugas)") },
                        onValueChange = { bookingToken = it },
                        singleLine = true,
                        value = bookingToken,
                    )
                    OutlinedTextField(
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("device_key (32 hex, dari petugas)") },
                        onValueChange = { deviceKey = it },
                        singleLine = true,
                        value = deviceKey,
                    )
                }
                OutlinedTextField(
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("token operator (untuk KRB)") },
                    onValueChange = { operatorToken = it },
                    singleLine = true,
                    value = operatorToken,
                    visualTransformation = PasswordVisualTransformation(),
                )
                Note("Kunci ECDSA P-256 dibuat di Android Keystore saat aktivasi; token operator tidak disimpan.")
            }

            Button(
                enabled = !busy && missing.isEmpty(),
                modifier = Modifier.fillMaxWidth(),
                onClick = { activate() },
            ) { Text(if (busy) "Mengaktifkan…" else "Aktifkan Perangkat") }

            if (missing.isNotEmpty()) {
                Note("Lengkapi ${missing.joinToString(", ")} sebelum aktivasi.")
            }

            if (activationError != null) {
                SectionCard(title = "Aktivasi gagal") {
                    Text(
                        activationError ?: "",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                    Note("Periksa API base URL dan pastikan ponsel bisa menjangkau server (mis. adb reverse tcp:8001 tcp:8001).")
                }
            }

            OutlinedButton(
                modifier = Modifier.fillMaxWidth(),
                onClick = { repository.deactivate() },
            ) { Text("Hapus data aktivasi") }
        }
    }
}
