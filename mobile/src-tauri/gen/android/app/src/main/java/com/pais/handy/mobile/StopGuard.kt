package com.pais.handy.mobile

import android.os.SystemClock

/**
 * Tells an accidental double tap on stop from a tap that means something:
 * whatever is pressed right after a dictation was stopped belongs to that
 * stop. Taken for a new press, it would cancel what was just said, or start
 * another dictation if a short one is already back.
 */
class StopGuard(private val now: () -> Long = SystemClock::uptimeMillis) {
  private var stoppedAt: Long? = null

  /** The user stopped a dictation. */
  fun stopped() {
    stoppedAt = now()
  }

  /** Whether a press that begins now is to be ignored. */
  fun ignoresPress(): Boolean = stoppedAt?.let { now() - it < WINDOW_MS } ?: false

  companion object {
    /** Longer than Android's own double tap: a surprised finger is slow. */
    const val WINDOW_MS = 600L
  }
}
