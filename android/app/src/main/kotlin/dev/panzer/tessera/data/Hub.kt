package dev.panzer.tessera.data

import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

object Hub {
    suspend fun resolve(host: String, port: Int): String = withContext(Dispatchers.IO) {
        val addresses = runCatching { InetAddress.getAllByName(host).toList() }.getOrElse {
            throw HubUnreachable(host)
        }
        val chosen = addresses.firstOrNull { it is Inet4Address } ?: addresses.firstOrNull() ?: throw HubUnreachable(host)
        val text = chosen.hostAddress ?: throw HubUnreachable(host)
        if (chosen is Inet6Address) "[${text.substringBefore('%')}]:$port" else "$text:$port"
    }

    fun inviteHost(link: String): Pair<String, Int>? {
        val text = link.trim()
        val query = text.removePrefix(PREFIX).takeIf { text.startsWith(PREFIX) } ?: return null
        val parameters = query.split('&').mapNotNull { pair -> pair.split('=', limit = 2).takeIf { it.size == 2 }?.let { it[0] to it[1] } }.toMap()
        val host = parameters["host"]?.takeIf { it.isNotBlank() } ?: return null
        val port = parameters["port"]?.toIntOrNull()?.takeIf { it in 1..65535 } ?: return null
        return host to port
    }

    private const val PREFIX = "tessera://pair?"
}

class HubUnreachable(val host: String) : Exception("$host is not reachable")
