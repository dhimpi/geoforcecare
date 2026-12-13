package id.geoforcecare.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Hiking
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.SwapHoriz
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.geoforcecare.R
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.ui.screens.ActivationScreen
import id.geoforcecare.ui.screens.AlertsScreen
import id.geoforcecare.ui.screens.HomeScreen
import id.geoforcecare.ui.screens.RelayScreen
import id.geoforcecare.ui.screens.SettingsScreen
import id.geoforcecare.ui.screens.TripScreen

private enum class Tab(val labelRes: Int, val icon: ImageVector) {
    Home(R.string.tab_home, Icons.Filled.Home),
    Alerts(R.string.tab_alerts, Icons.Filled.Notifications),
    Trip(R.string.tab_trip, Icons.Filled.Hiking),
    Relay(R.string.tab_relay, Icons.Filled.SwapHoriz),
    Settings(R.string.tab_settings, Icons.Filled.Settings),
}

/**
 * Four tabs per APK. The hiker app gets "Perjalanan" (its own trip); the KRB app
 * gets "Relay", because carrying hikers' data is that variant's main job. The
 * hiker's own upload queue lives under Pengaturan instead.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GfcRoot() {
    val repository = remember { GfcRepository.get() }
    var activated by remember { mutableStateOf(repository.isActivated) }
    var tab by rememberSaveable { mutableStateOf(Tab.Home) }
    val alerts by repository.alerts.collectAsStateWithLifecycle()

    if (!activated) {
        ActivationScreen(onActivated = {
            activated = true
            tab = Tab.Home
        })
        return
    }

    val tabs = if (repository.isHiker) {
        listOf(Tab.Home, Tab.Alerts, Tab.Trip, Tab.Settings)
    } else {
        listOf(Tab.Home, Tab.Alerts, Tab.Relay, Tab.Settings)
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text(stringResource(tab.labelRes), style = MaterialTheme.typography.titleLarge)
                        Text(
                            stringResource(R.string.app_name),
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
            )
        },
        bottomBar = {
            NavigationBar {
                tabs.forEach { entry ->
                    NavigationBarItem(
                        selected = tab == entry,
                        onClick = { tab = entry },
                        icon = {
                            if (entry == Tab.Alerts && alerts.isNotEmpty()) {
                                BadgedBox(badge = { Badge { Text(alerts.size.toString()) } }) {
                                    Icon(entry.icon, contentDescription = null)
                                }
                            } else {
                                Icon(entry.icon, contentDescription = null)
                            }
                        },
                        label = { Text(stringResource(entry.labelRes)) },
                    )
                }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            when (tab) {
                Tab.Home -> HomeScreen(onOpenAlerts = { tab = Tab.Alerts })
                Tab.Alerts -> AlertsScreen()
                Tab.Trip -> TripScreen()
                Tab.Relay -> RelayScreen()
                Tab.Settings -> SettingsScreen(onDeactivated = {
                    activated = false
                    tab = Tab.Home
                })
            }
        }
    }
}
