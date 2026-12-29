package com.pais.handy.mobile

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class StopGuardTest {
  private var time = 1_000_000L
  private val guard = StopGuard { time }

  @Test
  fun aPressBeforeAnyStopCounts() {
    assertFalse(guard.ignoresPress())
  }

  @Test
  fun theSecondTapOfADoubleTapIsIgnored() {
    guard.stopped()
    time += 120
    assertTrue(guard.ignoresPress())
    // And a third: the window runs from the stop, not from the last tap.
    time += 120
    assertTrue(guard.ignoresPress())
  }

  @Test
  fun aLaterPressCountsAgain() {
    guard.stopped()
    time += StopGuard.WINDOW_MS
    assertFalse(guard.ignoresPress())
  }

  @Test
  fun everyStopIsGuarded() {
    guard.stopped()
    time += 10_000
    guard.stopped()
    time += 200
    assertTrue(guard.ignoresPress())
  }
}
