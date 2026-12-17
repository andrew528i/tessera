package dev.panzer.tessera.data

import android.content.Context
import android.util.Log
import java.io.File
import java.time.Instant
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import uniffi.tessera.Journal
import uniffi.tessera.JournalRecord

object Diagnostics {
    private const val DRAIN_MILLIS = 500L
    private val writer = Executors.newSingleThreadExecutor { runnable -> Thread(runnable, "diagnostics").apply { isDaemon = true } }

    @Volatile
    private var journal: Journal? = null

    fun start(context: Context) {
        journal = Journal(File(context.getExternalFilesDir(null) ?: context.filesDir, "logs").path)
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, error ->
            writer.shutdown()
            writer.awaitTermination(DRAIN_MILLIS, TimeUnit.MILLISECONDS)
            write("crash", "${thread.name}: ${Log.getStackTraceString(error)}")
            previous?.uncaughtException(thread, error)
        }
        log("app", "started")
    }

    fun log(area: String, message: String, error: Throwable? = null) {
        val text = if (error == null) message else "$message: ${Log.getStackTraceString(error)}"
        Log.i("Tessera", "$area: $text")
        val _ = runCatching { writer.execute { write(area, text) } }
    }

    fun records(): List<JournalRecord> = journal?.records().orEmpty()

    fun export(folder: File): File =
        File(folder.apply { mkdirs() }, "tessera-log.txt").apply {
            writeText(records().asReversed().joinToString("") { "${Instant.ofEpochMilli(it.millis.toLong())} [${it.area}] ${it.message}\n" })
        }

    private fun write(area: String, message: String) {
        val _ = runCatching { journal?.write(area, message) }
    }
}
