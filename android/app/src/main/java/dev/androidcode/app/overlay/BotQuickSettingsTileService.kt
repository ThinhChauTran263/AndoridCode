package dev.androidcode.app.overlay

import android.app.PendingIntent
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import dev.androidcode.app.MainActivity
import dev.androidcode.app.core.AgentNotificationCenter

/**
 * Android Quick Settings 1-tap tile to invoke AndroidCode Bots from any app or lockscreen-unlocked
 * shade — opens the Floating Mini Popup when overlay permission is granted, or deep-links into
 * AndroidCode Bots via `androidcode://bot/open`.
 */
class BotQuickSettingsTileService : TileService() {

    override fun onStartListening() {
        super.onStartListening()
        qsTile?.apply {
            state = if (AgentNotificationCenter.canDrawOverlays(this@BotQuickSettingsTileService)) {
                Tile.STATE_ACTIVE
            } else {
                Tile.STATE_INACTIVE
            }
            updateTile()
        }
    }

    override fun onClick() {
        super.onClick()
        if (AgentNotificationCenter.canDrawOverlays(this)) {
            val popupIntent = Intent(this, FloatingPopupService::class.java).apply {
                action = FloatingPopupService.ACTION_OPEN_POPUP
            }
            runCatching { startService(popupIntent) }
            // Collapse shade cleanly by launching a translucent bounce or activity fallback if needed
            val openBots = Intent(this, MainActivity::class.java).apply {
                action = Intent.ACTION_VIEW
                data = Uri.parse("androidcode://bot/open")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                // On API 34+, leave foreground app running underneath the Floating Popup!
                return
            }
            @Suppress("DEPRECATION")
            runCatching { startActivityAndCollapse(openBots) }
            return
        }

        val openIntent = Intent(this, MainActivity::class.java).apply {
            action = Intent.ACTION_VIEW
            data = Uri.parse("androidcode://bot/open")
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            val pi = PendingIntent.getActivity(
                this,
                9502,
                openIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            runCatching { startActivityAndCollapse(pi) }
        } else {
            @Suppress("DEPRECATION")
            runCatching { startActivityAndCollapse(openIntent) }
        }
    }
}
