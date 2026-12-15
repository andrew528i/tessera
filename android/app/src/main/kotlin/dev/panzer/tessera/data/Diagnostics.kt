package dev.panzer.tessera.data

import android.content.Context
import android.util.Log
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

object Diagnostics {
    private const val LIMIT = 512 * 1024L
    private const val CURRENT = "tessera.log"
    private const val PREVIOUS = "tessera.1.log"
    private const val DRAIN_MILLIS = 500L
    private val writer = Executors.newSingleThreadExecutor { runnable -> Thread(runnable, "diagnostics").apply { isDaemon = true } }
    private val format = SimpleDateFormat("yyyy-MM-dd HH:mm:ss.SSS", Locale.ROOT)

    @Volatile
    private var directory: File? = null

    fun start(context: Context) {
        directory = File(context.getExternalFilesDir(null) ?: context.filesDir, "logs").apply { mkdirs() }
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, error ->
            writer.shutdown()
            writer.awaitTermination(DRAIN_MILLIS, TimeUnit.MILLISECONDS)
            append(line("crash", "${thread.name}: ${Log.getStackTraceString(error)}"))
            previous?.uncaughtException(thread, error)
        }
        log("app", "started")
    }

    fun log(area: String, message: String, error: Throwable? = null) {
        val text = if (error == null) message else "$message: ${Log.getStackTraceString(error)}"
        Log.i("Tessera", "$area: $text")
        val entry = line(area, text)
        val _ = runCatching { writer.execute { append(entry) } }
    }

    private fun line(area: String, message: String): String = synchronized(format) { "${format.format(Date())} [$area] $message\n" }

    @Synchronized
    private fun append(entry: String) {
        val folder = directory ?: return
        val _ = runCatching {
            val current = File(folder, CURRENT)
            if (current.length() + entry.length > LIMIT) current.renameTo(File(folder, PREVIOUS))
            current.appendText(entry)
        }
    }
}
