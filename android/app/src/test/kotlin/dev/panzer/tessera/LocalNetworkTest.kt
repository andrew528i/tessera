package dev.panzer.tessera

import dev.panzer.tessera.data.LocalNetwork
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LocalNetworkTest {
    @Test
    fun aHotspotCountsAsALocalNetworkButMobileDataAndTunnelsDoNot() {
        for (name in listOf("wlan0", "wlan1", "ap0", "swlan0", "eth0", "rndis0", "bt-pan")) assertTrue(name, LocalNetwork.isShared(name))
        for (name in listOf("rmnet_data0", "ccmni1", "v4-rmnet_data0", "clat4", "tun0", "ppp0", "wg0", "lo", "dummy0")) assertFalse(name, LocalNetwork.isShared(name))
    }
}
