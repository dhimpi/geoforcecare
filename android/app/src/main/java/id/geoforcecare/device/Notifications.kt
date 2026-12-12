package id.geoforcecare.device

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import id.geoforcecare.MainActivity
import id.geoforcecare.R

object Notifications {
    const val MESH_CHANNEL = "gfc_mesh"
    const val ALERT_CHANNEL = "gfc_alerts"
    const val MESH_NOTIFICATION_ID = 1001
    const val ALERT_NOTIFICATION_ID = 1002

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
            .setSmallIcon(R.drawable.ic_stat_gfc)
            .setContentTitle(context.getString(R.string.mesh_notification_title))
            .setContentText(text)
            .setOngoing(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setForegroundServiceBehavior(if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE else 0)
            .build()

    /** Emergency alert: heads-up plus a full-screen intent when the OS allows it. */
    fun notifyAlert(context: Context, title: String, text: String) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        val intent = Intent(context, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val pending = PendingIntent.getActivity(
            context,
            0,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = NotificationCompat.Builder(context, ALERT_CHANNEL)
            .setSmallIcon(R.drawable.ic_stat_gfc)
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(text))
            .setPriority(NotificationCompat.PRIORITY_MAX)
            .setCategory(NotificationCompat.CATEGORY_ALARM)
            .setAutoCancel(true)
            .setContentIntent(pending)
            .setFullScreenIntent(pending, true)
            .build()
        manager.notify(ALERT_NOTIFICATION_ID, notification)
    }
}
