package id.geoforcecare.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CloudUpload
import androidx.compose.material.icons.filled.Explore
import androidx.compose.material.icons.filled.Hiking
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import id.geoforcecare.R
import id.geoforcecare.data.GfcRepository
import id.geoforcecare.ui.screens.ActivationScreen
import id.geoforcecare.ui.screens.AlertsScreen
import id.geoforcecare.ui.screens.BundlesScreen
import id.geoforcecare.ui.screens.SettingsScreen
import id.geoforcecare.ui.screens.StatusScreen
import id.geoforcecare.ui.screens.TripScreen

private enum class Tab(val labelRes: Int, val icon: ImageVector) {
    Status(R.string.tab_status, Icons.Filled.Explore),
    Trip(R.string.tab_trip, Icons.Filled.Hiking),
    Alerts(R.string.tab_alerts, Icons.Filled.Notifications),
    Bundles(R.string.tab_bundles, Icons.Filled.CloudUpload),
    Settings(R.string.tab_settings, Icons.Filled.Settings),
}

@Composable
fun GfcRoot() {
    val repository = remember { GfcRepository.get() }
    var activated by remember { mutableStateOf(repository.isActivated) }
    var tab by remember { mutableStateOf(Tab.Status) }

    if (!activated) {
        ActivationScreen(onActivated = {
            activated = true
            tab = Tab.Status
        })
        return
    }

    val tabs = remember(repository.isHiker) {
        Tab.entries.filter { it != Tab.Trip || repository.isHiker }
    }

    Scaffold(
        bottomBar = {
            NavigationBar {
                tabs.forEach { entry ->
                    NavigationBarItem(
                        selected = tab == entry,
                        onClick = { tab = entry },
                        icon = { Icon(entry.icon, contentDescription = null) },
                        label = { Text(stringResource(entry.labelRes)) },
                    )
                }
            }
        },
    ) { padding ->
        Box(modifier = Modifier.fillMaxSize().padding(padding)) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                when (tab) {
                    Tab.Status -> StatusScreen()
                    Tab.Trip -> TripScreen()
                    Tab.Alerts -> AlertsScreen()
                    Tab.Bundles -> BundlesScreen()
                    Tab.Settings -> SettingsScreen()
                }
            }
        }
    }
}
