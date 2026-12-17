package dev.bluetether.poc

import java.security.MessageDigest
import java.security.SecureRandom

object ServerPolicy {
    private const val SYMBOLS = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ"
    fun newToken(random: SecureRandom) = buildString {
        repeat(20) { append(SYMBOLS[random.nextInt(SYMBOLS.length)]) }
    }
    fun auth(expected: String, presented: String?): Boolean =
        expected.length == 20 && presented != null &&
            MessageDigest.isEqual(expected.toByteArray(),presented.toByteArray())
    fun pinAllowed(vpn: Boolean, validated: Boolean, allowed: Boolean, live: Boolean) =
        !vpn && validated && allowed && live
}
