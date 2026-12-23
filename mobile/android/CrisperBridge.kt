package app.crisper.fridge

import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import java.util.Calendar

/**
 * Native Android bridge companion for Crisper (Dioxus Native / zero-WebView).
 *
 * Responsibilities wired over JNI from `src/platform/mod.rs`:
 * 1. Schedule exact local expiration notifications via AlarmManager + NotificationChannel.
 * 2. Launch CameraX / ML Kit or pass YUV/JPEG frames directly into Crisper's pure-Rust
 *    `decode_barcode_from_image` / `recognize_product_image` entry points.
 * 3. Request runtime CAMERA and POST_NOTIFICATIONS permissions (API 33+).
 */
object CrisperBridge {
    private const val CHANNEL_ID = "crisper_expiration_alerts"

    fun ensureChannel(context: Context) {
        val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val channel = NotificationChannel(
            CHANNEL_ID,
            "Expiration Alerts",
            NotificationManager.IMPORTANCE_HIGH
        ).apply {
            description = "Reminds you before fridge items expire."
        }
        manager.createNotificationChannel(channel)
    }

    fun scheduleNotification(
        context: Context,
        requestCode: Int,
        title: String,
        body: String,
        year: Int,
        monthZeroIndexed: Int,
        day: Int,
        hour: Int
    ) {
        ensureChannel(context)
        val intent = Intent(context, CrisperNotificationReceiver::class.java).apply {
            putExtra("title", title)
            putExtra("body", body)
            putExtra("id", requestCode)
        }
        val pending = PendingIntent.getBroadcast(
            context,
            requestCode,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val cal = Calendar.getInstance().apply {
            set(year, monthZeroIndexed, day, hour, 0, 0)
        }
        val alarm = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        alarm.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, cal.timeInMillis, pending)
    }
}

class CrisperNotificationReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val title = intent.getStringExtra("title") ?: "Fridge alert"
        val body = intent.getStringExtra("body") ?: "An item in your fridge is expiring soon."
        val id = intent.getIntExtra("id", 1001)
        CrisperBridge.ensureChannel(context)
        val notification = NotificationCompat.Builder(context, "crisper_expiration_alerts")
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentTitle(title)
            .setContentText(body)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setAutoCancel(true)
            .build()
        val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        manager.notify(id, notification)
    }
}
