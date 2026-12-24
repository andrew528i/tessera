package dev.panzer.tessera.data

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import android.os.ext.SdkExtensions
import androidx.annotation.RequiresExtension
import java.net.InetAddress
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.firstOrNull
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.withTimeoutOrNull

class Nearby(private val context: Context) {
    private val manager = context.getSystemService(NsdManager::class.java)
    private var announced: NsdManager.RegistrationListener? = null
    private var hosting: NsdManager.RegistrationListener? = null

    @Synchronized
    fun announce(fingerprint: String, port: Int) {
        withdraw()
        announced = register(NAME + fingerprint.take(NAME_LENGTH), TYPE, FINGERPRINT to fingerprint, port)
    }

    @Synchronized
    fun withdraw() {
        announced?.let(::unregister)
        announced = null
    }

    @Synchronized
    fun host(tag: String, port: Int) {
        unhost()
        hosting = register(HOST_NAME + tag, HOST_TYPE, TAG to tag, port)
    }

    @Synchronized
    fun unhost() {
        hosting?.let(::unregister)
        hosting = null
    }

    private fun unregister(listener: NsdManager.RegistrationListener) {
        val _ = runCatching { manager.unregisterService(listener) }
    }

    private fun register(name: String, type: String, attribute: Pair<String, String>, port: Int): NsdManager.RegistrationListener? {
        if (!allowed()) return null
        val info = NsdServiceInfo().apply {
            serviceName = name
            serviceType = type
            setPort(port)
            setAttribute(attribute.first, attribute.second)
        }
        val listener = object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(info: NsdServiceInfo) = Unit

            override fun onRegistrationFailed(info: NsdServiceInfo, error: Int) {
                Diagnostics.logAnySpace("nearby", "could not announce this phone, error $error")
            }

            override fun onServiceUnregistered(info: NsdServiceInfo) = Unit

            override fun onUnregistrationFailed(info: NsdServiceInfo, error: Int) = Unit
        }
        return runCatching { manager.registerService(info, NsdManager.PROTOCOL_DNS_SD, listener) }
            .onFailure { Diagnostics.logAnySpace("nearby", "could not announce this phone", it) }
            .map { listener }
            .getOrNull()
    }

    fun devices(): Flow<Map<String, String>> = look(TYPE, FINGERPRINT)

    fun hosts(): Flow<Map<String, String>> = look(HOST_TYPE, TAG)

    @SuppressLint("InlinedApi")
    private fun allowed(): Boolean = Permissions.missing(context, Manifest.permission.ACCESS_LOCAL_NETWORK).isEmpty()

    private fun look(type: String, attribute: String): Flow<Map<String, String>> = if (allowed()) search(type, attribute) else flowOf(emptyMap())

    private fun search(type: String, attribute: String): Flow<Map<String, String>> = callbackFlow {
        val addresses = ConcurrentHashMap<String, String>()
        val owners = ConcurrentHashMap<String, String>()
        val watched = ConcurrentHashMap<String, Watch>()
        fun found(name: String, resolved: NsdServiceInfo, hosts: List<InetAddress>) {
            if (!watched.containsKey(name)) return
            val fingerprint = resolved.attributes[attribute]?.decodeToString() ?: return
            val address = Addresses.format(hosts, resolved.port) ?: return
            owners[name] = fingerprint
            addresses[fingerprint] = address
            trySend(addresses.toMap())
        }
        fun forget(name: String) {
            watched.remove(name)?.stop()
            owners.remove(name)?.let { fingerprint ->
                addresses.remove(fingerprint)
                trySend(addresses.toMap())
            }
        }
        val resolver = if (SdkExtensions.getExtensionVersion(Build.VERSION_CODES.TIRAMISU) >= SERVICE_INFO_EXTENSION) {
            Updating(manager, ::found, ::forget)
        } else {
            Queued(manager, ::found)
        }
        val discovery = object : NsdManager.DiscoveryListener {
            override fun onServiceFound(info: NsdServiceInfo) {
                val name = info.serviceName
                if (watched.putIfAbsent(name, Watch {}) != null) return
                val watch = resolver.watch(info)
                if (watch == null) watched.remove(name) else if (watched.replace(name, watch) == null) watch.stop()
            }

            override fun onServiceLost(info: NsdServiceInfo) = forget(info.serviceName)

            override fun onDiscoveryStarted(type: String) = Unit

            override fun onDiscoveryStopped(type: String) = Unit

            override fun onStartDiscoveryFailed(type: String, error: Int) {
                Diagnostics.logAnySpace("nearby", "could not look for devices, error $error")
                close()
            }

            override fun onStopDiscoveryFailed(type: String, error: Int) = Unit
        }
        manager.discoverServices(type, NsdManager.PROTOCOL_DNS_SD, discovery)
        awaitClose {
            val _ = runCatching { manager.stopServiceDiscovery(discovery) }
            watched.values.forEach(Watch::stop)
            watched.clear()
        }
    }

    suspend fun find(wanted: Set<String>, millis: Long = FIND_MILLIS): Map<String, String> {
        var latest = emptyMap<String, String>()
        withTimeoutOrNull(millis) { devices().onEach { latest = it }.firstOrNull { found -> wanted.all(found::containsKey) } }
        return latest.filterKeys { it in wanted }
    }

    private fun interface Watch {
        fun stop()
    }

    private interface Resolver {
        fun watch(info: NsdServiceInfo): Watch?
    }

    @RequiresExtension(extension = Build.VERSION_CODES.TIRAMISU, version = SERVICE_INFO_EXTENSION)
    private class Updating(
        private val manager: NsdManager,
        private val found: (String, NsdServiceInfo, List<InetAddress>) -> Unit,
        private val lost: (String) -> Unit,
    ) : Resolver {
        override fun watch(info: NsdServiceInfo): Watch? {
            val name = info.serviceName
            val callback = object : NsdManager.ServiceInfoCallback {
                override fun onServiceUpdated(resolved: NsdServiceInfo) = found(name, resolved, resolved.hostAddresses)

                override fun onServiceLost() = lost(name)

                override fun onServiceInfoCallbackRegistrationFailed(error: Int) = lost(name)

                override fun onServiceInfoCallbackUnregistered() = Unit
            }
            return runCatching { manager.registerServiceInfoCallback(info, { it.run() }, callback) }
                .map { Watch { val _ = runCatching { manager.unregisterServiceInfoCallback(callback) } } }
                .getOrNull()
        }
    }

    private class Queued(
        private val manager: NsdManager,
        private val found: (String, NsdServiceInfo, List<InetAddress>) -> Unit,
    ) : Resolver {
        private val waiting = ArrayDeque<NsdServiceInfo>()
        private var busy = false

        override fun watch(info: NsdServiceInfo): Watch {
            synchronized(this) { waiting.addLast(info) }
            next()
            return Watch { synchronized(this) { waiting.removeAll { it.serviceName == info.serviceName } } }
        }

        private fun next() {
            val info = synchronized(this) {
                if (busy) return
                waiting.removeFirstOrNull()?.also { busy = true } ?: return
            }
            val listener = object : NsdManager.ResolveListener {
                override fun onServiceResolved(resolved: NsdServiceInfo) {
                    @Suppress("DEPRECATION")
                    found(info.serviceName, resolved, listOfNotNull(resolved.host))
                    done()
                }

                override fun onResolveFailed(failed: NsdServiceInfo, error: Int) = done()
            }
            @Suppress("DEPRECATION")
            runCatching { manager.resolveService(info, listener) }.onFailure { done() }
        }

        private fun done() {
            synchronized(this) { busy = false }
            next()
        }
    }

    private companion object {
        const val TYPE = "_tessera._tcp"
        const val HOST_TYPE = "_tessera-join._tcp"
        const val NAME = "tessera-"
        const val HOST_NAME = "join-"
        const val TAG = "tag"
        const val NAME_LENGTH = 16
        const val FINGERPRINT = "fp"
        const val FIND_MILLIS = 3_000L
        const val SERVICE_INFO_EXTENSION = 7
    }
}
