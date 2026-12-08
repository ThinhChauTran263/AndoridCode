package dev.androidcode.app.domain.security

/**
 * Linear-time O(n) secret redactor avoiding catastrophic regex backtracking.
 * Masks API keys, Bearer/Basic auth headers, JWTs, private key blocks, and env-var secrets
 * before rendering logs, tool outputs, or diagnostics to the UI.
 */
object SecretMasker {
    const val REDACTED: String = "[REDACTED]"

    private val tokenPrefixes: List<String> = listOf(
        "sk-ant-",
        "sk-proj-",
        "sk-or-",
        "sk-",
        "pk-live-",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "github_pat_",
        "glpat-",
        "AIza",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "AKIA",
        "ASIA",
    )

    private val sensitiveKeys: Set<String> = setOf(
        "api_key",
        "apikey",
        "api-key",
        "x-api-key",
        "openai_api_key",
        "anthropic_api_key",
        "gemini_api_key",
        "zhipu_api_key",
        "authorization",
        "access_token",
        "refresh_token",
        "secret_key",
        "client_secret",
        "private_key",
        "password",
        "passwd",
        "token",
    )

    private const val PEM_BEGIN = "-----BEGIN "
    private const val PEM_PRIVATE_MARKER = "PRIVATE KEY-----"
    private const val PEM_END_PREFIX = "-----END "

    fun mask(input: String): String {
        if (input.isEmpty()) return input

        val out = StringBuilder(input.length)
        val n = input.length
        var i = 0

        while (i < n) {
            // 1. PEM Private Key block
            if (input.startsWith(PEM_BEGIN, i)) {
                val lineEnd = input.indexOf('\n', i).let { if (it < 0) n else it }
                val header = input.substring(i, lineEnd)
                if (header.contains(PEM_PRIVATE_MARKER)) {
                    val endIdx = input.indexOf(PEM_END_PREFIX, lineEnd)
                    i = if (endIdx >= 0) {
                        val afterEnd = input.indexOf("-----", endIdx + PEM_END_PREFIX.length)
                        if (afterEnd >= 0) afterEnd + 5 else n
                    } else {
                        n
                    }
                    out.append(REDACTED)
                    continue
                }
            }

            // 2. Authorization Bearer / Basic schemes (case-insensitive, word boundary)
            if (isWordBoundary(input, i)) {
                val schemeLen = matchAuthScheme(input, i)
                if (schemeLen > 0) {
                    val afterScheme = i + schemeLen
                    var wsEnd = afterScheme
                    while (wsEnd < n && (input[wsEnd] == ' ' || input[wsEnd] == '\t')) {
                        wsEnd++
                    }
                    if (wsEnd > afterScheme && wsEnd < n) {
                        val tokenEnd = scanTokenValueEnd(input, wsEnd)
                        if (tokenEnd - wsEnd >= MIN_AUTH_TOKEN_LEN) {
                            out.append(input, i, wsEnd)
                            out.append(REDACTED)
                            i = tokenEnd
                            continue
                        }
                    }
                }
            }

            // 3. JWT (eyJ... . eyJ... . signature)
            if (isWordBoundary(input, i) && input.startsWith("eyJ", i)) {
                val jwtEnd = scanJwtEnd(input, i)
                if (jwtEnd > i) {
                    out.append(REDACTED)
                    i = jwtEnd
                    continue
                }
            }

            // 4. Known secret token prefixes (sk-..., ghp_..., AIza..., etc.)
            if (isTokenBoundary(input, i)) {
                val matchedPrefix = findMatchingPrefix(input, i)
                if (matchedPrefix != null) {
                    val tokenEnd = scanTokenValueEnd(input, i)
                    val totalLen = tokenEnd - i
                    val minLen = if (matchedPrefix == "AKIA" || matchedPrefix == "ASIA") 16 else MIN_PREFIXED_TOKEN_LEN
                    if (totalLen >= minLen && tokenEnd - (i + matchedPrefix.length) >= 8) {
                        out.append(REDACTED)
                        i = tokenEnd
                        continue
                    }
                }
            }

            // 5. Key=Value or Key: Value pairs for sensitive identifiers
            if (isKeyStart(input, i)) {
                val keyEnd = scanKeyEnd(input, i)
                if (keyEnd > i) {
                    val keyLower = input.substring(i, keyEnd).lowercase()
                    if (keyLower in sensitiveKeys) {
                        var sep = keyEnd
                        while (sep < n && (input[sep] == ' ' || input[sep] == '\t' || input[sep] == '"' || input[sep] == '\'')) {
                            sep++
                        }
                        if (sep < n && (input[sep] == '=' || input[sep] == ':')) {
                            sep++
                            while (sep < n && (input[sep] == ' ' || input[sep] == '\t')) {
                                sep++
                            }
                            val quoteChar = if (sep < n && (input[sep] == '"' || input[sep] == '\'')) {
                                input[sep++]
                            } else {
                                '\u0000'
                            }
                            val valueEnd = if (quoteChar != '\u0000') {
                                scanQuotedValueEnd(input, sep, quoteChar)
                            } else {
                                scanTokenValueEnd(input, sep)
                            }
                            val valueLen = valueEnd - sep
                            if (valueLen >= MIN_KV_SECRET_LEN && !isPlaceholderValue(input, sep, valueEnd)) {
                                out.append(input, i, sep)
                                out.append(REDACTED)
                                i = valueEnd
                                continue
                            }
                        }
                    }
                }
            }

            out.append(input[i])
            i++
        }

        return out.toString()
    }

    private fun isWordBoundary(s: String, idx: Int): Boolean {
        if (idx == 0) return true
        val prev = s[idx - 1]
        return !prev.isLetterOrDigit() && prev != '_'
    }

    private fun isTokenBoundary(s: String, idx: Int): Boolean {
        if (idx == 0) return true
        val prev = s[idx - 1]
        return !prev.isLetterOrDigit() && prev != '_' && prev != '-'
    }

    private fun isKeyStart(s: String, idx: Int): Boolean {
        val ch = s[idx]
        if (!ch.isLetter()) return false
        if (idx == 0) return true
        val prev = s[idx - 1]
        return !prev.isLetterOrDigit() && prev != '_' && prev != '-'
    }

    private fun matchAuthScheme(s: String, idx: Int): Int {
        return when {
            s.regionMatches(idx, "Bearer", 0, 6, ignoreCase = true) -> 6
            s.regionMatches(idx, "Basic", 0, 5, ignoreCase = true) -> 5
            else -> 0
        }
    }

    private fun findMatchingPrefix(s: String, idx: Int): String? {
        for (prefix in tokenPrefixes) {
            if (s.startsWith(prefix, idx)) return prefix
        }
        return null
    }

    private fun scanKeyEnd(s: String, start: Int): Int {
        var idx = start
        val limit = minOf(s.length, start + 32)
        while (idx < limit) {
            val c = s[idx]
            if (c.isLetterOrDigit() || c == '_' || c == '-') idx++ else break
        }
        return idx
    }

    private fun scanTokenValueEnd(s: String, start: Int): Int {
        var idx = start
        val n = s.length
        while (idx < n) {
            val c = s[idx]
            if (c.isLetterOrDigit() || c == '-' || c == '_' || c == '.' || c == '+' || c == '/' || c == '=') {
                idx++
            } else {
                break
            }
        }
        return idx
    }

    private fun scanQuotedValueEnd(s: String, start: Int, quote: Char): Int {
        var idx = start
        val n = s.length
        while (idx < n && s[idx] != quote && s[idx] != '\n' && s[idx] != '\r') {
            idx++
        }
        return idx
    }

    private fun scanJwtEnd(s: String, start: Int): Int {
        var idx = start
        val n = s.length
        var dots = 0
        var segLen = 0
        while (idx < n) {
            val c = s[idx]
            when {
                c == '.' -> {
                    if (segLen < 4) return start
                    dots++
                    segLen = 0
                }
                c.isLetterOrDigit() || c == '-' || c == '_' -> segLen++
                else -> break
            }
            idx++
        }
        return if (dots == 2 && segLen >= 8) idx else start
    }

    private fun isPlaceholderValue(s: String, start: Int, end: Int): Boolean {
        val candidate = s.substring(start, end)
        return candidate == REDACTED ||
            candidate.equals("null", ignoreCase = true) ||
            candidate.equals("none", ignoreCase = true) ||
            candidate.equals("true", ignoreCase = true) ||
            candidate.equals("false", ignoreCase = true)
    }

    private const val MIN_PREFIXED_TOKEN_LEN: Int = 14
    private const val MIN_AUTH_TOKEN_LEN: Int = 10
    private const val MIN_KV_SECRET_LEN: Int = 8
}
