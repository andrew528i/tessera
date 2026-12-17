package dev.panzer.tessera.data

enum class ResetAuth {
    Confirm,
    Biometric,
    Password,
}

fun resetAuth(unlocked: Boolean, biometricSetUp: Boolean, biometricAvailable: Boolean): ResetAuth = when {
    unlocked -> ResetAuth.Confirm
    biometricSetUp && biometricAvailable -> ResetAuth.Biometric
    else -> ResetAuth.Password
}
