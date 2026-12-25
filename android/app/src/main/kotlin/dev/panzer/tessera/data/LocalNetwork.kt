package dev.panzer.tessera.data

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.provider.Settings
import dev.panzer.tessera.TesseraApplication
import java.net.Inet4Address
import java.net.NetworkInterface
import uniffi.tessera.NetworkState

object LocalNetwork {
    class Place(val address: String, val network: Network?)

    private val elsewhere = listOf("rmnet", "ccmni", "v4-", "clat", "tun", "ppp", "ipsec", "wg", "dummy", "lo")

    @Suppress("DEPRECATION")
    private fun networks(manager: ConnectivityManager): List<Pair<Network, NetworkCapabilities>> =
        manager.allNetworks.mapNotNull { network -> manager.getNetworkCapabilities(network)?.let { network to it } }

    private fun NetworkCapabilities.isVpn() = hasTransport(NetworkCapabilities.TRANSPORT_VPN)

    private fun NetworkCapabilities.isLocal() =
        !isVpn() && (hasTransport(NetworkCapabilities.TRANSPORT_WIFI) || hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET))

    fun place(context: Context): Place? {
        val manager = context.getSystemService(ConnectivityManager::class.java) ?: return null
        networks(manager).filter { (_, capabilities) -> capabilities.isLocal() }.forEach { (network, _) ->
            manager.getLinkProperties(network)?.linkAddresses?.map { it.address }?.firstOrNull { it is Inet4Address && !it.isLoopbackAddress }?.hostAddress?.let { return Place(it, network) }
        }
        val known = networks(manager).mapNotNull { (network, _) -> manager.getLinkProperties(network)?.interfaceName }.toSet()
        return shared(known)?.let { Place(it, null) }
    }

    private fun shared(known: Set<String>): String? = runCatching {
        NetworkInterface.getNetworkInterfaces().asSequence()
            .filter { it.isUp && it.name !in known && isShared(it.name) }
            .flatMap { it.inetAddresses.asSequence() }
            .firstOrNull { it is Inet4Address && it.isSiteLocalAddress }
            ?.hostAddress
    }.getOrNull()

    internal fun isShared(name: String): Boolean = elsewhere.none(name::startsWith)

    @SuppressLint("InlinedApi")
    fun state(context: Context): NetworkState {
        val capabilities = context.getSystemService(ConnectivityManager::class.java)?.let(::networks).orEmpty().map { it.second }
        return NetworkState(
            local = place(context) != null,
            mobile = capabilities.any { it.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) && !it.isVpn() },
            vpn = capabilities.any { it.isVpn() },
            allowed = Permissions.missing(context, Manifest.permission.ACCESS_LOCAL_NETWORK).isEmpty(),
        )
    }

    fun hold(context: Context, place: Place?) {
        val manager = context.getSystemService(ConnectivityManager::class.java) ?: return
        val wanted = place?.network?.takeIf { it != manager.activeNetwork }
        if (manager.boundNetworkForProcess != wanted) {
            val _ = manager.bindProcessToNetwork(wanted)
        }
    }

    fun release(context: Context) {
        context.getSystemService(ConnectivityManager::class.java)?.let { val _ = it.bindProcessToNetwork(null) }
    }

    fun choose(context: Context) {
        TesseraApplication.of(context).expectingReturn = true
        runCatching { context.startActivity(Intent(Settings.Panel.ACTION_WIFI)) }
            .onFailure { context.startActivity(Intent(Settings.ACTION_WIFI_SETTINGS)) }
    }
}
