package dev.panzer.tessera.quick

import android.app.PendingIntent
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService

class QuickTile : TileService() {
    override fun onStartListening() {
        qsTile?.apply {
            state = Tile.STATE_INACTIVE
            subtitle = "Search"
            updateTile()
        }
    }

    override fun onClick() {
        val open = PendingIntent.getActivity(this, 0, QuickActivity.intent(this), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        if (isLocked) unlockAndRun { startActivityAndCollapse(open) } else startActivityAndCollapse(open)
    }
}
