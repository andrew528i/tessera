package dev.panzer.tessera.data

import dev.panzer.tessera.autofill.Target as FillTarget
import uniffi.tessera.LockAfter
import uniffi.tessera.LockEvents
import uniffi.tessera.fillSameTarget
import uniffi.tessera.fillSessionDeadline
import uniffi.tessera.fillSessionEnds
import uniffi.tessera.lockDeadline
import uniffi.tessera.lockDue

enum class LockEnd { None, Idle, Session }

class VaultLock(var clock: () -> Long = { 0L }) {
    var lockAfter: LockAfter = DEFAULT_LOCK_AFTER
    var unlocked: Boolean = false
    var session: FillTarget? = null
    private var lastUsed: Long = 0L
    private var sessionStarted: Long = 0L
    private var sessionTouched: Long = 0L
    private var holds: Int = 0

    fun enter(now: Long = clock()) {
        session = null
        lastUsed = now
        unlocked = true
    }

    fun enterFill(target: FillTarget, now: Long = clock()) {
        sessionStarted = now
        sessionTouched = now
        lastUsed = now
        session = target
    }

    fun isUnlockedFor(target: FillTarget): Boolean {
        val now = clock()
        val end = checkLock(now)
        if (end != LockEnd.None) return false
        if (!unlocked && session == null) return false
        val open = session ?: return unlocked
        return sameTarget(open, target)
    }

    fun isUiUnlocked(): Boolean {
        checkLock(clock())
        return unlocked && session == null
    }

    fun inFillSession(): Boolean {
        checkLock(clock())
        return session != null
    }

    fun noteUse(now: Long = clock()) {
        if (!unlocked || session != null) return
        lastUsed = now
    }

    fun touchSession(target: FillTarget? = null, now: Long = clock()): LockEnd {
        lastUsed = now
        if (session == null) {
            return LockEnd.None
        }
        val open = session ?: return LockEnd.None
        if (target != null && !sameTarget(open, target)) {
            return LockEnd.None
        }
        sessionTouched = now
        return checkLock(now)
    }

    fun hold() {
        holds++
    }

    fun release(now: Long = clock()): LockEnd {
        if (holds > 0) holds--
        if (holds == 0) return checkLock(now)
        return LockEnd.None
    }

    fun isHeld(): Boolean = holds > 0

    fun checkLock(now: Long = clock()): LockEnd {
        if (holds > 0) return LockEnd.None
        if (!unlocked && session == null) return LockEnd.None
        val events = LockEvents(left = false, screenOff = false, manual = false, restart = false, opened = false)
        if (session != null) {
            if (fillSessionEnds(sessionStarted.toULong(), sessionTouched.toULong(), now.toULong(), events)) {
                lock()
                return LockEnd.Session
            }
            return LockEnd.None
        }
        if (lockDue(now.toULong(), lastUsed.toULong(), lockAfter, events)) {
            lock()
            return LockEnd.Idle
        }
        return LockEnd.None
    }

    fun event(left: Boolean = false, screenOff: Boolean = false, manual: Boolean = false, restart: Boolean = false, opened: Boolean = false, now: Long = clock()): LockEnd {
        if (!unlocked && session == null) return LockEnd.None
        val events = LockEvents(left = left, screenOff = screenOff, manual = manual, restart = restart, opened = opened)
        if (session != null) {
            if (fillSessionEnds(sessionStarted.toULong(), sessionTouched.toULong(), now.toULong(), events)) {
                lock()
                return LockEnd.Session
            }
            return LockEnd.None
        }
        if (lockDue(now.toULong(), lastUsed.toULong(), lockAfter, events)) {
            lock()
            return LockEnd.Idle
        }
        return LockEnd.None
    }

    fun deadline(now: Long = clock()): Long? = when {
        session != null -> fillSessionDeadline(sessionStarted.toULong(), sessionTouched.toULong()).toLong()
        unlocked -> lockDeadline(lastUsed.toULong(), lockAfter)?.toLong()
        else -> null
    }

    fun lock() {
        session = null
        lastUsed = 0
        sessionStarted = 0
        sessionTouched = 0
        unlocked = false
    }

    fun forget() {
        session = null
        lastUsed = 0
        sessionStarted = 0
        sessionTouched = 0
        unlocked = false
    }

    fun setLockAfter(mode: LockAfter, now: Long = clock()): LockEnd {
        lockAfter = mode
        return checkLock(now)
    }

    fun sameTarget(open: FillTarget, requested: FillTarget): Boolean =
        fillSameTarget(open.domain, open.packageName, requested.domain, requested.packageName)
}
