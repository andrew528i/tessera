package dev.panzer.tessera.data

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

object Addresses {
    suspend fun resolve(address: String, local: Boolean = true): String? = withContext(Dispatchers.IO) {
        val (host, port) = split(address) ?: return@withContext null
        if (!local && host.lowercase().endsWith(".local")) return@withContext null
        val found = runCatching { InetAddress.getAllByName(host).toList() }.getOrNull().orEmpty()
        format(if (local) found else found.filterNot(::isLocal), port)
    }

    fun isLocal(address: InetAddress): Boolean =
        address.isSiteLocalAddress || address.isLinkLocalAddress || address.isLoopbackAddress ||
            (address is Inet6Address && address.address[0].toInt() and 0xfe == 0xfc)

    fun format(found: List<InetAddress>, port: Int): String? {
        val chosen = found.firstOrNull { it is Inet4Address } ?: found.firstOrNull() ?: return null
        val text = chosen.hostAddress ?: return null
        return if (chosen is Inet6Address) "[${text.substringBefore('%')}]:$port" else "$text:$port"
    }

    fun split(address: String): Pair<String, Int>? {
        val text = address.trim()
        val (host, port) = if (text.startsWith("[")) {
            text.substringAfter('[').substringBefore(']') to text.substringAfter("]:", "")
        } else {
            text.substringBeforeLast(':') to text.substringAfterLast(':', "")
        }
        val number = port.toIntOrNull()?.takeIf { it in 1..65535 } ?: return null
        return host.takeIf { it.isNotBlank() }?.let { it to number }
    }

    fun wifi(context: Context): String? {
        val manager = context.getSystemService(ConnectivityManager::class.java) ?: return null
        val network = manager.activeNetwork ?: return null
        val capabilities = manager.getNetworkCapabilities(network) ?: return null
        if (!capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) && !capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)) return null
        val properties = manager.getLinkProperties(network) ?: return null
        return properties.linkAddresses.map { it.address }.firstOrNull { it is Inet4Address && !it.isLoopbackAddress }?.hostAddress
    }
}

class NoPeers(val offline: List<String> = emptyList()) : Exception("No other device of the vault is reachable")
