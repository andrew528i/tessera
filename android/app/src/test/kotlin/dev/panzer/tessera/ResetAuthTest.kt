package dev.panzer.tessera

import dev.panzer.tessera.data.ResetAuth
import dev.panzer.tessera.data.resetAuth
import org.junit.Assert.assertEquals
import org.junit.Test

class ResetAuthTest {
    @Test
    fun unlockedVaultResetsOnTheConfirmationAlone() {
        assertEquals(ResetAuth.Confirm, resetAuth(unlocked = true, biometricSetUp = false, biometricAvailable = false))
        assertEquals(ResetAuth.Confirm, resetAuth(unlocked = true, biometricSetUp = true, biometricAvailable = true))
    }

    @Test
    fun lockedVaultUsesBiometricsWhenTheyAreSetUp() {
        assertEquals(ResetAuth.Biometric, resetAuth(unlocked = false, biometricSetUp = true, biometricAvailable = true))
    }

    @Test
    fun lockedVaultWithoutBiometricsFallsBackToTheMasterPassword() {
        assertEquals(ResetAuth.Password, resetAuth(unlocked = false, biometricSetUp = false, biometricAvailable = false))
        assertEquals(ResetAuth.Password, resetAuth(unlocked = false, biometricSetUp = true, biometricAvailable = false))
    }
}
