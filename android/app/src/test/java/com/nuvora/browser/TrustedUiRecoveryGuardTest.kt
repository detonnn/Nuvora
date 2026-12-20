package com.nuvora.browser

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TrustedUiRecoveryGuardTest {

    @Test
    fun boundsRecoveriesWithinWindowAndResetsAfterWindow() {
        val guard = TrustedUiRecoveryGuard(maxAttempts = 2, windowMs = 30_000L)
        assertTrue(guard.allow(1_000L))
        assertTrue(guard.allow(2_000L))
        assertFalse(guard.allow(3_000L))
        assertTrue(guard.allow(31_001L))
    }

    @Test
    fun handlesClockRollbackByStartingFreshWindow() {
        val guard = TrustedUiRecoveryGuard(maxAttempts = 1, windowMs = 30_000L)
        assertTrue(guard.allow(50_000L))
        assertFalse(guard.allow(60_000L))
        assertTrue(guard.allow(10_000L))
    }
}
