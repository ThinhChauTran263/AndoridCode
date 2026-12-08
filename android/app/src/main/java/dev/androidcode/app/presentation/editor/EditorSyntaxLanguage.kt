package dev.androidcode.app.presentation.editor

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import io.github.rosemoe.sora.lang.EmptyLanguage
import io.github.rosemoe.sora.lang.analysis.AnalyzeManager
import io.github.rosemoe.sora.lang.analysis.SimpleAnalyzeManager
import io.github.rosemoe.sora.lang.styling.MappedSpans
import io.github.rosemoe.sora.lang.styling.Styles
import io.github.rosemoe.sora.lang.styling.TextStyle
import io.github.rosemoe.sora.text.ContentReference
import io.github.rosemoe.sora.widget.SymbolPairMatch
import io.github.rosemoe.sora.widget.schemes.EditorColorScheme

enum class SyntaxTokenType {
    PLAIN,
    KEYWORD,
    TYPE_NAME,
    FUNCTION_NAME,
    STRING,
    NUMBER,
    COMMENT,
    ANNOTATION,
    OPERATOR,
    PROPERTY,
}

data class SyntaxSpan(
    val startCol: Int,
    val endCol: Int,
    val type: SyntaxTokenType,
)

/**
 * High-speed, zero-crash multi-language syntax highlighter shared across:
 * 1. Sora Editor ([AdeSyntaxLanguage]) in Code Editor tab
 * 2. Markdown code fences ([highlightToAnnotatedString]) in Agent Chat
 */
object CodeSyntaxHighlighter {

    private val COMMON_C_STYLE_KEYWORDS = setOf(
        "if", "else", "for", "while", "do", "switch", "case", "default", "break", "continue",
        "return", "try", "catch", "finally", "throw", "new", "true", "false", "null", "void",
        "import", "export", "from", "as", "class", "interface", "enum", "extends", "implements",
        "public", "private", "protected", "static", "final", "abstract", "async", "await", "const",
        "let", "var", "function", "type", "namespace", "package", "this", "super", "in", "of",
        "typeof", "instanceof", "yield", "readonly", "declare", "override",
    )

    private val KOTLIN_KEYWORDS = COMMON_C_STYLE_KEYWORDS + setOf(
        "fun", "val", "object", "data", "sealed", "suspend", "inline", "reified", "companion",
        "when", "is", "by", "init", "constructor", "internal", "open", "lateinit", "vararg",
        "tailrec", "operator", "infix", "typealias", "annotation", "value", "it",
    )

    private val RUST_KEYWORDS = setOf(
        "fn", "let", "mut", "pub", "struct", "enum", "trait", "impl", "for", "in", "while",
        "loop", "if", "else", "match", "return", "break", "continue", "use", "mod", "crate",
        "super", "self", "Self", "as", "where", "type", "const", "static", "unsafe", "async",
        "await", "move", "ref", "dyn", "extern", "true", "false", "Some", "None", "Ok", "Err",
    )

    private val PYTHON_KEYWORDS = setOf(
        "def", "class", "if", "elif", "else", "for", "while", "break", "continue", "return",
        "yield", "import", "from", "as", "pass", "try", "except", "finally", "raise", "with",
        "lambda", "and", "or", "not", "in", "is", "None", "True", "False", "async", "await",
        "global", "nonlocal", "assert", "del", "match", "case", "self",
    )

    private val GO_KEYWORDS = setOf(
        "package", "import", "func", "var", "const", "type", "struct", "interface", "map",
        "chan", "go", "defer", "select", "case", "default", "if", "else", "for", "range",
        "switch", "break", "continue", "return", "fallthrough", "nil", "true", "false", "iota",
    )

    private val SHELL_KEYWORDS = setOf(
        "if", "then", "else", "elif", "fi", "for", "in", "do", "done", "while", "until",
        "case", "esac", "function", "local", "export", "readonly", "return", "exit", "set",
        "unset", "shift", "trap", "source", "echo", "cd", "pwd", "true", "false",
    )

    private val SQL_KEYWORDS = setOf(
        "SELECT", "FROM", "WHERE", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE",
        "CREATE", "TABLE", "INDEX", "VIEW", "DROP", "ALTER", "ADD", "JOIN", "LEFT", "RIGHT",
        "INNER", "OUTER", "ON", "AS", "AND", "OR", "NOT", "NULL", "PRIMARY", "KEY", "FOREIGN",
        "REFERENCES", "ORDER", "BY", "GROUP", "HAVING", "LIMIT", "OFFSET", "DISTINCT", "CASE",
        "WHEN", "THEN", "ELSE", "END", "BEGIN", "COMMIT", "ROLLBACK", "PRAGMA", "EXISTS", "IF",
    )

    private val PROTO_KEYWORDS = setOf(
        "syntax", "package", "import", "option", "message", "enum", "service", "rpc", "returns",
        "repeated", "optional", "oneof", "map", "reserved", "stream", "true", "false",
    )

    fun detectLanguage(hintOrPath: String): String {
        val raw = hintOrPath.trim().lowercase()
        val ext = raw.substringAfterLast('/', raw).substringAfterLast('.', raw)
        return when (ext) {
            "kt", "kts", "kotlin" -> "kotlin"
            "java" -> "java"
            "ts", "tsx", "typescript" -> "ts"
            "js", "jsx", "mjs", "cjs", "javascript" -> "js"
            "py", "python" -> "python"
            "rs", "rust" -> "rust"
            "go", "golang" -> "go"
            "c", "h", "cc", "cpp", "cxx", "hpp", "c++" -> "cpp"
            "dart" -> "dart"
            "json", "jsonc" -> "json"
            "xml", "html", "htm", "svg" -> "xml"
            "css", "scss" -> "css"
            "yaml", "yml" -> "yaml"
            "toml" -> "toml"
            "sh", "bash", "zsh", "shell" -> "shell"
            "sql" -> "sql"
            "md", "markdown" -> "markdown"
            "proto", "protobuf" -> "proto"
            else -> "plain"
        }
    }

    private fun keywordsFor(lang: String): Set<String> = when (lang) {
        "kotlin" -> KOTLIN_KEYWORDS
        "rust" -> RUST_KEYWORDS
        "python" -> PYTHON_KEYWORDS
        "go" -> GO_KEYWORDS
        "shell" -> SHELL_KEYWORDS
        "sql" -> SQL_KEYWORDS
        "proto" -> PROTO_KEYWORDS
        "java", "ts", "js", "cpp", "dart" -> COMMON_C_STYLE_KEYWORDS
        else -> emptySet()
    }

    fun tokenizeLine(
        line: String,
        lang: String,
        inBlockCommentStart: Boolean = false,
    ): Pair<List<SyntaxSpan>, Boolean> {
        val n = line.length
        if (n == 0) return emptyList<SyntaxSpan>() to inBlockCommentStart

        val spans = mutableListOf<SyntaxSpan>()
        var inBlock = inBlockCommentStart
        var i = 0

        if (lang == "markdown") {
            val trimmed = line.trimStart()
            when {
                trimmed.startsWith("#") -> {
                    spans.add(SyntaxSpan(0, n, SyntaxTokenType.KEYWORD))
                    return spans to false
                }
                trimmed.startsWith("```") -> {
                    spans.add(SyntaxSpan(0, n, SyntaxTokenType.ANNOTATION))
                    return spans to false
                }
                trimmed.startsWith("> ") -> {
                    spans.add(SyntaxSpan(0, n, SyntaxTokenType.COMMENT))
                    return spans to false
                }
            }
        }

        val usesHashComments = lang in setOf("python", "shell", "yaml", "toml")
        val usesSlashComments = lang in setOf("kotlin", "java", "ts", "js", "rust", "go", "cpp", "dart", "css", "proto", "json")
        val usesDashComments = lang == "sql"
        val keywords = keywordsFor(lang)

        while (i < n) {
            // Continue multi-line /* ... */ comment
            if (inBlock) {
                val endIdx = line.indexOf("*/", i)
                if (endIdx < 0) {
                    spans.add(SyntaxSpan(i, n, SyntaxTokenType.COMMENT))
                    return spans to true
                } else {
                    spans.add(SyntaxSpan(i, endIdx + 2, SyntaxTokenType.COMMENT))
                    i = endIdx + 2
                    inBlock = false
                    continue
                }
            }

            val ch = line[i]
            if (ch.isWhitespace()) {
                i++
                continue
            }

            // XML/HTML comments & tags
            if (lang == "xml") {
                if (line.startsWith("<!--", i)) {
                    val end = line.indexOf("-->", i + 4)
                    if (end < 0) {
                        spans.add(SyntaxSpan(i, n, SyntaxTokenType.COMMENT))
                        return spans to false
                    }
                    spans.add(SyntaxSpan(i, end + 3, SyntaxTokenType.COMMENT))
                    i = end + 3
                    continue
                }
                if (ch == '<') {
                    var j = i + 1
                    if (j < n && (line[j] == '/' || line[j] == '?' || line[j] == '!')) j++
                    while (j < n && (line[j].isLetterOrDigit() || line[j] in "-_:")) j++
                    spans.add(SyntaxSpan(i, j, SyntaxTokenType.KEYWORD))
                    i = j
                    continue
                }
            }

            // Single-line comments
            if (usesSlashComments && ch == '/' && i + 1 < n && line[i + 1] == '/') {
                spans.add(SyntaxSpan(i, n, SyntaxTokenType.COMMENT))
                return spans to false
            }
            if (usesSlashComments && ch == '/' && i + 1 < n && line[i + 1] == '*') {
                val endIdx = line.indexOf("*/", i + 2)
                if (endIdx < 0) {
                    spans.add(SyntaxSpan(i, n, SyntaxTokenType.COMMENT))
                    return spans to true
                }
                spans.add(SyntaxSpan(i, endIdx + 2, SyntaxTokenType.COMMENT))
                i = endIdx + 2
                continue
            }
            if (usesHashComments && ch == '#') {
                spans.add(SyntaxSpan(i, n, SyntaxTokenType.COMMENT))
                return spans to false
            }
            if (usesDashComments && ch == '-' && i + 1 < n && line[i + 1] == '-') {
                spans.add(SyntaxSpan(i, n, SyntaxTokenType.COMMENT))
                return spans to false
            }

            // Rust attributes #[...] / #![...] or Kotlin/Java/Python/TS annotations @Foo
            if (lang == "rust" && ch == '#' && i + 1 < n && (line[i + 1] == '[' || line[i + 1] == '!')) {
                val end = line.indexOf(']', i + 1)
                val to = if (end >= 0) end + 1 else n
                spans.add(SyntaxSpan(i, to, SyntaxTokenType.ANNOTATION))
                i = to
                continue
            }
            if (ch == '@' && i + 1 < n && (line[i + 1].isLetter() || line[i + 1] == '_')) {
                var j = i + 1
                while (j < n && (line[j].isLetterOrDigit() || line[j] == '_' || line[j] == '.')) j++
                spans.add(SyntaxSpan(i, j, SyntaxTokenType.ANNOTATION))
                i = j
                continue
            }

            // Strings ("...", '...', `...`)
            if (ch == '"' || ch == '\'' || (ch == '`' && lang in setOf("ts", "js", "go", "shell", "markdown"))) {
                // Skip Rust lifetime tokens like `'a` or `'static`
                if (lang == "rust" && ch == '\'' && i + 1 < n && line[i + 1].isLetter() &&
                    (i + 2 >= n || line[i + 2] != '\'')
                ) {
                    var j = i + 1
                    while (j < n && (line[j].isLetterOrDigit() || line[j] == '_')) j++
                    spans.add(SyntaxSpan(i, j, SyntaxTokenType.ANNOTATION))
                    i = j
                    continue
                }
                var j = i + 1
                while (j < n) {
                    if (line[j] == '\\' && j + 1 < n) {
                        j += 2
                        continue
                    }
                    if (line[j] == ch) {
                        j++
                        break
                    }
                    j++
                }
                // JSON object key highlighting (`"key":`)
                val afterWs = skipSpaces(line, j)
                val tokenType = if (lang == "json" && ch == '"' && afterWs < n && line[afterWs] == ':') {
                    SyntaxTokenType.PROPERTY
                } else {
                    SyntaxTokenType.STRING
                }
                spans.add(SyntaxSpan(i, j, tokenType))
                i = j
                continue
            }

            // Numbers (decimal, hex, float, underscores)
            if (ch.isDigit() || (ch == '.' && i + 1 < n && line[i + 1].isDigit())) {
                var j = i + 1
                while (j < n && (line[j].isLetterOrDigit() || line[j] == '_' || line[j] == '.')) j++
                spans.add(SyntaxSpan(i, j, SyntaxTokenType.NUMBER))
                i = j
                continue
            }

            // Identifiers, Keywords, Types, Functions, YAML/TOML/CSS keys
            if (ch.isLetter() || ch == '_' || (ch == '$' && lang in setOf("ts", "js", "shell"))) {
                var j = i + 1
                while (j < n && (line[j].isLetterOrDigit() || line[j] == '_' || (line[j] == '-' && lang in setOf("yaml", "toml", "css", "xml")))) {
                    j++
                }
                val word = line.substring(i, j)
                val nextNonWs = skipSpaces(line, j)
                val tokenType = when {
                    lang == "sql" && word.uppercase() in keywords -> SyntaxTokenType.KEYWORD
                    word in keywords -> SyntaxTokenType.KEYWORD
                    lang == "json" && (word == "true" || word == "false" || word == "null") -> SyntaxTokenType.KEYWORD
                    lang in setOf("yaml", "toml", "css") && nextNonWs < n && (line[nextNonWs] == ':' || line[nextNonWs] == '=') -> SyntaxTokenType.PROPERTY
                    lang == "xml" && nextNonWs < n && line[nextNonWs] == '=' -> SyntaxTokenType.PROPERTY
                    nextNonWs < n && line[nextNonWs] == '(' -> SyntaxTokenType.FUNCTION_NAME
                    word[0].isUpperCase() && word.any { it.isLowerCase() } -> SyntaxTokenType.TYPE_NAME
                    else -> SyntaxTokenType.PLAIN
                }
                if (tokenType != SyntaxTokenType.PLAIN) {
                    spans.add(SyntaxSpan(i, j, tokenType))
                }
                i = j
                continue
            }

            // Operators / punctuation
            if (ch in "=+-*/%&|^!<>?:~") {
                var j = i + 1
                while (j < n && line[j] in "=+-*/%&|^!<>?:~") j++
                spans.add(SyntaxSpan(i, j, SyntaxTokenType.OPERATOR))
                i = j
                continue
            }

            i++
        }

        return spans to inBlock
    }

    private fun skipSpaces(s: String, from: Int): Int {
        var idx = from
        while (idx < s.length && (s[idx] == ' ' || s[idx] == '\t')) idx++
        return idx
    }

    /**
     * Renders syntax-highlighted [AnnotatedString] for Compose Markdown code fences.
     */
    fun highlightToAnnotatedString(
        code: String,
        languageHint: String,
        isDark: Boolean,
    ): AnnotatedString {
        val lang = detectLanguage(languageHint)
        val palette = if (isDark) DarkSyntaxPalette else LightSyntaxPalette
        return buildAnnotatedString {
            append(code)
            if (lang == "plain") return@buildAnnotatedString
            var offset = 0
            var inBlock = false
            val lines = code.split('\n')
            for (lineIndex in lines.indices) {
                val line = lines[lineIndex]
                val (spans, nextInBlock) = tokenizeLine(line, lang, inBlock)
                inBlock = nextInBlock
                for (span in spans) {
                    val style = palette.spanStyle(span.type) ?: continue
                    val start = (offset + span.startCol).coerceAtMost(code.length)
                    val end = (offset + span.endCol).coerceAtMost(code.length)
                    if (end > start) {
                        addStyle(style, start, end)
                    }
                }
                offset += line.length + 1
            }
        }
    }

    data class SyntaxColorSet(
        val keyword: Color,
        val typeName: Color,
        val functionName: Color,
        val stringLiteral: Color,
        val numberLiteral: Color,
        val comment: Color,
        val annotation: Color,
        val operator: Color,
        val property: Color,
    ) {
        fun spanStyle(type: SyntaxTokenType): SpanStyle? = when (type) {
            SyntaxTokenType.KEYWORD -> SpanStyle(color = keyword, fontWeight = FontWeight.SemiBold)
            SyntaxTokenType.TYPE_NAME -> SpanStyle(color = typeName)
            SyntaxTokenType.FUNCTION_NAME -> SpanStyle(color = functionName)
            SyntaxTokenType.STRING -> SpanStyle(color = stringLiteral)
            SyntaxTokenType.NUMBER -> SpanStyle(color = numberLiteral)
            SyntaxTokenType.COMMENT -> SpanStyle(color = comment, fontStyle = FontStyle.Italic)
            SyntaxTokenType.ANNOTATION -> SpanStyle(color = annotation)
            SyntaxTokenType.OPERATOR -> SpanStyle(color = operator)
            SyntaxTokenType.PROPERTY -> SpanStyle(color = property)
            SyntaxTokenType.PLAIN -> null
        }
    }

    val DarkSyntaxPalette = SyntaxColorSet(
        keyword = Color(0xFFC678DD),
        typeName = Color(0xFFE5C07B),
        functionName = Color(0xFF61AFEF),
        stringLiteral = Color(0xFF98C379),
        numberLiteral = Color(0xFFD19A66),
        comment = Color(0xFF7A8599),
        annotation = Color(0xFFE06C75),
        operator = Color(0xFF56B6C2),
        property = Color(0xFF79C0FF),
    )

    val LightSyntaxPalette = SyntaxColorSet(
        keyword = Color(0xFF8E24AA),
        typeName = Color(0xFFB45309),
        functionName = Color(0xFF1D4ED8),
        stringLiteral = Color(0xFF15803D),
        numberLiteral = Color(0xFFC2410C),
        comment = Color(0xFF64748B),
        annotation = Color(0xFFBE123C),
        operator = Color(0xFF0E7490),
        property = Color(0xFF0369A1),
    )
}

/**
 * Sora Editor [io.github.rosemoe.sora.lang.Language] adapter providing instant multi-language
 * syntax highlighting, smart auto-indent, and bracket/quote auto-pairing with zero external assets.
 */
class AdeSyntaxLanguage(
    filePath: String,
) : EmptyLanguage() {

    private val lang: String = CodeSyntaxHighlighter.detectLanguage(filePath)
    private val analyzer: AnalyzeManager = AdeSimpleAnalyzeManager(lang)
    private val pairs: SymbolPairMatch = SymbolPairMatch.DefaultSymbolPairs()

    override fun getAnalyzeManager(): AnalyzeManager = analyzer

    override fun getSymbolPairs(): SymbolPairMatch = pairs

    override fun useTab(): Boolean = false

    override fun getIndentAdvance(content: ContentReference, line: Int, column: Int): Int {
        val text = content.getLine(line).substring(0, column.coerceAtMost(content.getColumnCount(line))).trimEnd()
        return if (text.endsWith("{") || text.endsWith(":") || text.endsWith("(")) 2 else 0
    }

    private class AdeSimpleAnalyzeManager(
        private val lang: String,
    ) : SimpleAnalyzeManager<Unit>() {

        override fun analyze(
            text: StringBuilder,
            delegate: Delegate<Unit>,
        ): Styles {
            val styles = Styles()
            val spans = MappedSpans.Builder()
            val content = text.toString()
            val lines = content.split('\n')

            var inBlock = false
            for (lineIdx in lines.indices) {
                if (delegate.isCancelled) break
                val line = lines[lineIdx]
                val (tokens, nextBlock) = CodeSyntaxHighlighter.tokenizeLine(line, lang, inBlock)
                inBlock = nextBlock

                var cursor = 0
                for (tok in tokens) {
                    if (tok.startCol > cursor) {
                        spans.addIfNeeded(lineIdx, cursor, TextStyle.makeStyle(EditorColorScheme.TEXT_NORMAL))
                    }
                    val style = soraStyleFor(tok.type)
                    spans.addIfNeeded(lineIdx, tok.startCol, style)
                    cursor = tok.endCol
                }
                if (cursor < line.length || tokens.isEmpty()) {
                    spans.addIfNeeded(lineIdx, cursor, TextStyle.makeStyle(EditorColorScheme.TEXT_NORMAL))
                }
            }
            spans.determine(lines.size)
            styles.spans = spans.build()
            return styles
        }

        private fun soraStyleFor(type: SyntaxTokenType): Long = when (type) {
            SyntaxTokenType.KEYWORD -> TextStyle.makeStyle(EditorColorScheme.KEYWORD, 0, true, false, false)
            SyntaxTokenType.TYPE_NAME -> TextStyle.makeStyle(EditorColorScheme.IDENTIFIER_VAR)
            SyntaxTokenType.FUNCTION_NAME -> TextStyle.makeStyle(EditorColorScheme.FUNCTION_NAME)
            SyntaxTokenType.STRING -> TextStyle.makeStyle(EditorColorScheme.LITERAL)
            SyntaxTokenType.NUMBER -> TextStyle.makeStyle(EditorColorScheme.HTML_TAG)
            SyntaxTokenType.COMMENT -> TextStyle.makeStyle(EditorColorScheme.COMMENT, 0, false, true, false)
            SyntaxTokenType.ANNOTATION -> TextStyle.makeStyle(EditorColorScheme.ANNOTATION)
            SyntaxTokenType.OPERATOR -> TextStyle.makeStyle(EditorColorScheme.OPERATOR)
            SyntaxTokenType.PROPERTY -> TextStyle.makeStyle(EditorColorScheme.ATTRIBUTE_NAME)
            SyntaxTokenType.PLAIN -> TextStyle.makeStyle(EditorColorScheme.TEXT_NORMAL)
        }
    }
}
