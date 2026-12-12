package id.geoforcecare.device

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import androidx.core.app.NotificationCompat
import id.geoforcecare.R

object Notifications {
    const val MESH_CHANNEL = "gfc_mesh"
    const val ALERT_CHANNEL = "gfc_alerts"
    const val MESH_NOTIFICATION_ID = 1001

    fun createChannels(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        manager.createNotificationChannel(
            NotificationChannel(MESH_CHANNEL, context.getString(R.string.mesh_notification_channel), NotificationManager.IMPORTANCE_LOW),
        )
        manager.createNotificationChannel(
            NotificationChannel(ALERT_CHANNEL, context.getString(R.string.alert_notification_channel), NotificationManager.IMPORTANCE_HIGH),
        )
    }

    fun meshNotification(context: Context, text: String): Notification =
        NotificationCompat.Builder(context, MESH_CHANNEL)
            .setSmallIcon(R.drawable.ic_launcher_foreground)
            .setContentTitle(context.getString(R.string.mesh_notification_title))
            .setContentText(text)
            .setOngoing(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setForegroundServiceBehavior(if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE else 0)
            .build()
}
