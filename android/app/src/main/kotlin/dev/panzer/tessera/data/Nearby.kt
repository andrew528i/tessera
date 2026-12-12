package dev.panzer.tessera.data

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executor
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.withTimeoutOrNull

class Nearby(context: Context) {
    private val manager = context.getSystemService(NsdManager::class.java)
    private var announced: NsdManager.RegistrationListener? = null

    @Synchronized
    fun announce(fingerprint: String, port: Int) {
        withdraw()
        val info = NsdServiceInfo().apply {
            serviceName = NAME + fingerprint.take(NAME_LENGTH)
            serviceType = TYPE
            setPort(port)
            setAttribute(FINGERPRINT, fingerprint)
        }
        val listener = object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(info: NsdServiceInfo) = Unit

            override fun onRegistrationFailed(info: NsdServiceInfo, error: Int) {
                Diagnostics.log("nearby", "could not announce this phone, error $error")
            }

            override fun onServiceUnregistered(info: NsdServiceInfo) = Unit

            override fun onUnregistrationFailed(info: NsdServiceInfo, error: Int) = Unit
        }
        runCatching { manager.registerService(info, NsdManager.PROTOCOL_DNS_SD, listener) }
            .onSuccess { announced = listener }
            .onFailure { Diagnostics.log("nearby", "could not announce this phone", it) }
    }

    @Synchronized
    fun withdraw() {
        announced?.let { listener -> runCatching { manager.unregisterService(listener) } }
        announced = null
    }

    fun devices(): Flow<Map<String, String>> = callbackFlow {
        val addresses = ConcurrentHashMap<String, String>()
        val owners = ConcurrentHashMap<String, String>()
        val watched = ConcurrentHashMap<String, NsdManager.ServiceInfoCallback>()
        val direct = Executor { it.run() }
        fun forget(name: String) {
            watched.remove(name)?.let { callback -> runCatching { manager.unregisterServiceInfoCallback(callback) } }
            owners.remove(name)?.let { fingerprint ->
                addresses.remove(fingerprint)
                trySend(addresses.toMap())
            }
        }
        val discovery = object : NsdManager.DiscoveryListener {
            override fun onServiceFound(info: NsdServiceInfo) {
                val name = info.serviceName
                if (watched.containsKey(name)) return
                val callback = object : NsdManager.ServiceInfoCallback {
                    override fun onServiceUpdated(resolved: NsdServiceInfo) {
                        val fingerprint = resolved.attributes[FINGERPRINT]?.decodeToString() ?: return
                        val address = Addresses.format(resolved.hostAddresses, resolved.port) ?: return
                        owners[name] = fingerprint
                        addresses[fingerprint] = address
                        trySend(addresses.toMap())
                    }

                    override fun onServiceLost() = forget(name)

                    override fun onServiceInfoCallbackRegistrationFailed(error: Int) {
                        watched.remove(name)
                    }

                    override fun onServiceInfoCallbackUnregistered() = Unit
                }
                watched[name] = callback
                runCatching { manager.registerServiceInfoCallback(info, direct, callback) }.onFailure { watched.remove(name) }
            }

            override fun onServiceLost(info: NsdServiceInfo) = forget(info.serviceName)

            override fun onDiscoveryStarted(type: String) = Unit

            override fun onDiscoveryStopped(type: String) = Unit

            override fun onStartDiscoveryFailed(type: String, error: Int) {
                Diagnostics.log("nearby", "could not look for devices, error $error")
                close()
            }

            override fun onStopDiscoveryFailed(type: String, error: Int) = Unit
        }
        manager.discoverServices(TYPE, NsdManager.PROTOCOL_DNS_SD, discovery)
        awaitClose {
            runCatching { manager.stopServiceDiscovery(discovery) }
            watched.values.forEach { callback -> runCatching { manager.unregisterServiceInfoCallback(callback) } }
        }
    }

    suspend fun find(wanted: Set<String>, millis: Long = FIND_MILLIS): Map<String, String> {
        var latest = emptyMap<String, String>()
        withTimeoutOrNull(millis) { devices().onEach { latest = it }.first { found -> wanted.all(found::containsKey) } }
        return latest.filterKeys { it in wanted }
    }

    private companion object {
        const val TYPE = "_tessera._tcp"
        const val NAME = "tessera-"
        const val NAME_LENGTH = 16
        const val FINGERPRINT = "fp"
        const val FIND_MILLIS = 3_000L
    }
}
