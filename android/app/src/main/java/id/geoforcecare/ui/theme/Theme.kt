package id.geoforcecare.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight

// Brand palette from docs/brand/README.md. Orange ("Sinyal") is for graphics and
// accents only, never small text (contrast is below 4.5:1 on light surfaces).
private val Rimba = Color(0xFF0B5D4B)
private val Tinta = Color(0xFF10201B)
private val Kertas = Color(0xFFF6F4EE)
private val Malam = Color(0xFF0C1714)
private val Mint = Color(0xFF6FD9B8)
private val Salju = Color(0xFFEEF3F0)
private val Sinyal = Color(0xFFF2A23C)
private val SinyalTua = Color(0xFFB4620E)

private val LightColors = lightColorScheme(
    primary = Rimba,
    onPrimary = Color.White,
    primaryContainer = Color(0xFFD4EFE5),
    onPrimaryContainer = Color(0xFF04342A),
    secondary = Color(0xFF3F6158),
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFDCE8E3),
    onSecondaryContainer = Color(0xFF14302A),
    tertiary = SinyalTua,
    onTertiary = Color.White,
    tertiaryContainer = Color(0xFFFFE3C4),
    onTertiaryContainer = Color(0xFF3D2000),
    background = Kertas,
    onBackground = Tinta,
    surface = Kertas,
    onSurface = Tinta,
    surfaceVariant = Color(0xFFE4E8E3),
    onSurfaceVariant = Color(0xFF3F4945),
    surfaceContainerLowest = Color.White,
    surfaceContainerLow = Color(0xFFFBFAF6),
    surfaceContainer = Color(0xFFF0EEE7),
    surfaceContainerHigh = Color(0xFFEAE8E1),
    outline = Color(0xFF6F7975),
    outlineVariant = Color(0xFFC3CBC6),
    error = Color(0xFFB3261E),
    onError = Color.White,
    errorContainer = Color(0xFFFADCD9),
    onErrorContainer = Color(0xFF410E0B),
)

private val DarkColors = darkColorScheme(
    primary = Mint,
    onPrimary = Color(0xFF00382C),
    primaryContainer = Color(0xFF0F4A3C),
    onPrimaryContainer = Color(0xFFBDF3E0),
    secondary = Color(0xFFA7CCC1),
    onSecondary = Color(0xFF10342C),
    secondaryContainer = Color(0xFF274A42),
    onSecondaryContainer = Color(0xFFC3E8DC),
    tertiary = Sinyal,
    onTertiary = Color(0xFF452400),
    tertiaryContainer = Color(0xFF5E3A08),
    onTertiaryContainer = Color(0xFFFFDDB8),
    background = Malam,
    onBackground = Salju,
    surface = Malam,
    onSurface = Salju,
    surfaceVariant = Color(0xFF2A3632),
    onSurfaceVariant = Color(0xFFBFC9C4),
    surfaceContainerLowest = Color(0xFF08110E),
    surfaceContainerLow = Color(0xFF111D19),
    surfaceContainer = Color(0xFF15221E),
    surfaceContainerHigh = Color(0xFF1C2A25),
    outline = Color(0xFF89938F),
    outlineVariant = Color(0xFF3F4945),
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
    errorContainer = Color(0xFF93000A),
    onErrorContainer = Color(0xFFFFDAD6),
)

private val GfcTypography = Typography().let { base ->
    base.copy(
        headlineSmall = base.headlineSmall.copy(fontWeight = FontWeight.SemiBold),
        titleLarge = base.titleLarge.copy(fontWeight = FontWeight.SemiBold),
        titleMedium = base.titleMedium.copy(fontWeight = FontWeight.SemiBold),
        titleSmall = base.titleSmall.copy(fontWeight = FontWeight.SemiBold),
    )
}

@Composable
fun GfcTheme(darkTheme: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = if (darkTheme) DarkColors else LightColors,
        typography = GfcTypography,
        content = content,
    )
}
