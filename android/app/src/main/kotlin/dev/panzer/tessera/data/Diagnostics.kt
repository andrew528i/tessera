package dev.panzer.tessera.data

import android.content.Context
import android.util.Log
import java.io.File
import java.time.Instant
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import uniffi.tessera.ActivityInfo
import uniffi.tessera.Journal
import uniffi.tessera.JournalRecord

object Diagnostics {
    const val SHARED = "shared"
    private const val DRAIN_MILLIS = 500L
    private val writer = Executors.newSingleThreadExecutor { runnable -> Thread(runnable, "diagnostics").apply { isDaemon = true } }

    @Volatile
    private var journal: Journal? = null

    @Volatile
    var hiddenOpen = false

    fun start(context: Context) {
        journal = Journal(File(context.getExternalFilesDir(null) ?: context.filesDir, "logs").path)
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, error ->
            writer.shutdown()
            writer.awaitTermination(DRAIN_MILLIS, TimeUnit.MILLISECONDS)
            if (!hiddenOpen) write("crash", "${thread.name}: ${Log.getStackTraceString(error)}")
            previous?.uncaughtException(thread, error)
        }
        val cleaning = runCatching { journal?.forgetScreens() }.exceptionOrNull()
        if (cleaning != null) log("app", "could not clean the older records", cleaning)
        log("app", "started")
    }

    fun log(area: String, message: String, error: Throwable? = null) {
        if (!hiddenOpen) logAnySpace(area, message, error)
    }

    fun logAnySpace(area: String, message: String, error: Throwable? = null) {
        val text = if (error == null) message else "$message: ${error.javaClass.simpleName}"
        Log.i("Tessera", "$area: $text")
        val _ = runCatching { writer.execute { write(area, text) } }
    }

    fun records(): List<JournalRecord> = journal?.records().orEmpty()

    fun export(folder: File, actions: List<ActivityInfo> = emptyList()): File =
        File(folder.apply { mkdirs() }, "tessera-log.txt").apply {
            val lines = records().asReversed().map { record ->
                "${Instant.ofEpochMilli(record.millis.toLong())} [${record.area}] ${record.message}" to record.millis
            } + actions.map { action ->
                val detail = listOfNotNull(action.device, action.format, action.outcome, action.placement.takeIf { it.isNotEmpty() }?.let { "placement=$it" })
                    .filter { it.isNotEmpty() }
                    .joinToString(" | ")
                "${Instant.ofEpochMilli(action.time.toLong())} [${action.action}] $detail" to action.time
            }
            writeText(lines.sortedBy { it.second }.joinToString("") { "${it.first}\n" })
        }

    private fun write(area: String, message: String) {
        val _ = runCatching { journal?.write(area, message) }
    }
}
