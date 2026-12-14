package dev.androidcode.app.domain.document

import android.util.Xml
import org.w3c.dom.Element
import org.w3c.dom.Node
import org.xmlpull.v1.XmlPullParser
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.util.zip.ZipInputStream
import javax.xml.parsers.DocumentBuilderFactory

data class SpreadsheetTableData(
    val sheetName: String,
    val headers: List<String>,
    val rows: List<List<String>>,
    val truncated: Boolean = false,
) {
    val columnCount: Int
        get() = maxOf(headers.size, rows.maxOfOrNull { it.size } ?: 0)
}

data class SlideCardData(
    val slideNumber: Int,
    val title: String,
    val bullets: List<String>,
)

data class DocxDocumentData(
    val markdown: String,
    val paragraphCount: Int,
)

/**
 * Pure-Kotlin + Android SDK parsers for CSV, TSV, XLSX, DOCX, and PPTX documents.
 * Uses streaming [XmlPullParser] on Android devices and falls back seamlessly to
 * JDK DOM parsing under host JVM unit tests, with strict entry-size caps against zip bombs.
 */
object DocumentParsers {

    private const val MAX_ZIP_ENTRY_BYTES: Int = 8 * 1024 * 1024
    private const val MAX_SPREADSHEET_COLS: Int = 128

    fun parseCsv(
        text: String,
        delimiter: Char = ',',
        sheetName: String = "Sheet1",
        maxRows: Int = 500,
    ): SpreadsheetTableData {
        if (text.isBlank()) {
            return SpreadsheetTableData(sheetName = sheetName, headers = emptyList(), rows = emptyList())
        }
        val parsedRows = mutableListOf<List<String>>()
        val currentRow = mutableListOf<String>()
        val cell = StringBuilder()
        var inQuotes = false
        var truncated = false
        var i = 0
        val n = text.length

        fun finishRow() {
            currentRow.add(cell.toString())
            cell.setLength(0)
            if (currentRow.any { it.isNotEmpty() } || parsedRows.isNotEmpty()) {
                if (parsedRows.size < maxRows + 1) {
                    parsedRows.add(currentRow.take(MAX_SPREADSHEET_COLS))
                } else {
                    truncated = true
                }
            }
            currentRow.clear()
        }

        while (i < n) {
            val ch = text[i]
            if (inQuotes) {
                if (ch == '"') {
                    if (i + 1 < n && text[i + 1] == '"') {
                        cell.append('"')
                        i += 2
                        continue
                    } else {
                        inQuotes = false
                    }
                } else {
                    cell.append(ch)
                }
            } else {
                when (ch) {
                    '"' -> {
                        if (cell.isEmpty()) {
                            inQuotes = true
                        } else {
                            cell.append(ch)
                        }
                    }
                    delimiter -> {
                        currentRow.add(cell.toString())
                        cell.setLength(0)
                    }
                    '\r' -> {
                        if (i + 1 < n && text[i + 1] == '\n') i++
                        finishRow()
                        if (truncated) break
                    }
                    '\n' -> {
                        finishRow()
                        if (truncated) break
                    }
                    else -> cell.append(ch)
                }
            }
            i++
        }
        if (!truncated && (cell.isNotEmpty() || currentRow.isNotEmpty())) {
            finishRow()
        }

        if (parsedRows.isEmpty()) {
            return SpreadsheetTableData(sheetName = sheetName, headers = emptyList(), rows = emptyList())
        }

        val colCount = parsedRows.maxOf { it.size }.coerceAtLeast(1)
        val headers = padRow(parsedRows.first(), colCount)
        val dataRows = parsedRows.drop(1).map { padRow(it, colCount) }
        return SpreadsheetTableData(
            sheetName = sheetName,
            headers = headers,
            rows = dataRows,
            truncated = truncated,
        )
    }

    fun parseTsv(text: String, sheetName: String = "Sheet1", maxRows: Int = 500): SpreadsheetTableData =
        parseCsv(text = text, delimiter = '\t', sheetName = sheetName, maxRows = maxRows)

    fun parseXlsx(input: InputStream, maxRows: Int = 500): SpreadsheetTableData {
        var sharedStringsBytes: ByteArray? = null
        var sheetBytes: ByteArray? = null
        var sheetName = "Sheet1"

        ZipInputStream(input).use { zis ->
            var entry = zis.nextEntry
            while (entry != null) {
                val entryName = entry.name.replace('\\', '/')
                if (!entry.isDirectory) {
                    when {
                        entryName.equals("xl/sharedStrings.xml", ignoreCase = true) -> {
                            sharedStringsBytes = readEntryBounded(zis)
                        }
                        entryName.equals("xl/worksheets/sheet1.xml", ignoreCase = true) -> {
                            sheetBytes = readEntryBounded(zis)
                        }
                        sheetBytes == null &&
                            entryName.startsWith("xl/worksheets/sheet", ignoreCase = true) &&
                            entryName.endsWith(".xml", ignoreCase = true) -> {
                            sheetBytes = readEntryBounded(zis)
                        }
                        entryName.equals("xl/workbook.xml", ignoreCase = true) -> {
                            val wbBytes = readEntryBounded(zis)
                            parseFirstWorkbookSheetName(wbBytes)?.let { sheetName = it }
                        }
                    }
                }
                zis.closeEntry()
                entry = zis.nextEntry
            }
        }

        val sharedStrings = sharedStringsBytes?.let { parseXlsxSharedStrings(it) }.orEmpty()
        val worksheet = sheetBytes ?: return SpreadsheetTableData(sheetName, emptyList(), emptyList())
        val (allRows, truncated) = parseXlsxWorksheetRows(worksheet, sharedStrings, maxRows)
        if (allRows.isEmpty()) {
            return SpreadsheetTableData(sheetName, emptyList(), emptyList())
        }

        val colCount = allRows.maxOf { it.size }.coerceAtLeast(1)
        val headers = padRow(allRows.first(), colCount)
        val bodyRows = allRows.drop(1).map { padRow(it, colCount) }
        return SpreadsheetTableData(
            sheetName = sheetName,
            headers = headers,
            rows = bodyRows,
            truncated = truncated,
        )
    }

    fun parseDocx(input: InputStream): DocxDocumentData {
        var docXmlBytes: ByteArray? = null
        ZipInputStream(input).use { zis ->
            var entry = zis.nextEntry
            while (entry != null) {
                val entryName = entry.name.replace('\\', '/')
                if (!entry.isDirectory && entryName.equals("word/document.xml", ignoreCase = true)) {
                    docXmlBytes = readEntryBounded(zis)
                    break
                }
                zis.closeEntry()
                entry = zis.nextEntry
            }
        }
        val xmlBytes = docXmlBytes ?: return DocxDocumentData(markdown = "", paragraphCount = 0)
        return parseDocxDocumentXml(xmlBytes)
    }

    fun parsePptx(input: InputStream, maxSlides: Int = 100): List<SlideCardData> {
        val slideRegex = Regex("^ppt/slides/slide(\\d+)\\.xml$", RegexOption.IGNORE_CASE)
        val slideEntries = mutableListOf<Pair<Int, ByteArray>>()

        ZipInputStream(input).use { zis ->
            var entry = zis.nextEntry
            while (entry != null) {
                val entryName = entry.name.replace('\\', '/')
                if (!entry.isDirectory) {
                    val match = slideRegex.matchEntire(entryName)
                    if (match != null && slideEntries.size < maxSlides) {
                        val slideNum = match.groupValues[1].toIntOrNull() ?: (slideEntries.size + 1)
                        slideEntries.add(slideNum to readEntryBounded(zis))
                    }
                }
                zis.closeEntry()
                entry = zis.nextEntry
            }
        }

        return slideEntries
            .sortedBy { it.first }
            .mapIndexed { idx, (_, bytes) ->
                val paragraphs = parsePptxSlideParagraphs(bytes)
                val title = paragraphs.firstOrNull().orEmpty().ifBlank { "Slide ${idx + 1}" }
                val bullets = if (paragraphs.size > 1) paragraphs.drop(1) else emptyList()
                SlideCardData(
                    slideNumber = idx + 1,
                    title = title,
                    bullets = bullets,
                )
            }
    }

    fun excelColRefToIndex(cellRef: String): Int {
        var col = 0
        var sawLetter = false
        for (ch in cellRef) {
            val upper = ch.uppercaseChar()
            if (upper in 'A'..'Z') {
                sawLetter = true
                col = col * 26 + (upper - 'A' + 1)
            } else {
                break
            }
        }
        return if (sawLetter) (col - 1).coerceIn(0, MAX_SPREADSHEET_COLS - 1) else -1
    }

    fun buildSvgHtmlWrapper(svgSource: String, isDark: Boolean): String {
        val bg = if (isDark) "#0F1219" else "#FFFFFF"
        val fg = if (isDark) "#F4F6FA" else "#111827"
        return """
            <!DOCTYPE html>
            <html>
            <head>
              <meta charset="utf-8" />
              <meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=5.0, user-scalable=yes" />
              <style>
                html, body {
                  margin: 0;
                  padding: 16px;
                  background: $bg;
                  color: $fg;
                  min-height: 100vh;
                  box-sizing: border-box;
                  display: flex;
                  align-items: center;
                  justify-content: center;
                  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
                }
                svg {
                  max-width: 100%;
                  height: auto;
                }
              </style>
            </head>
            <body>
              $svgSource
            </body>
            </html>
        """.trimIndent()
    }

    // =========================================================================
    // Internal Streaming XmlPullParser (Android) + Safe DOM Fallback (JVM Tests)
    // =========================================================================

    private fun tryAndroidPullParser(xmlBytes: ByteArray): XmlPullParser? {
        val parser = runCatching { Xml.newPullParser() }.getOrNull() ?: return null
        return runCatching {
            parser.setFeature(XmlPullParser.FEATURE_PROCESS_NAMESPACES, true)
            parser.setInput(ByteArrayInputStream(xmlBytes), "UTF-8")
            parser
        }.getOrNull()
    }

    private fun parseDomSafe(xmlBytes: ByteArray): Element? = runCatching {
        val factory = DocumentBuilderFactory.newInstance().apply {
            isNamespaceAware = true
            isExpandEntityReferences = false
            runCatching { setFeature("http://apache.org/xml/features/disallow-doctype-decl", true) }
            runCatching { setFeature("http://xml.org/sax/features/external-general-entities", false) }
            runCatching { setFeature("http://xml.org/sax/features/external-parameter-entities", false) }
        }
        factory.newDocumentBuilder().parse(ByteArrayInputStream(xmlBytes)).documentElement
    }.getOrNull()

    private fun parseFirstWorkbookSheetName(xmlBytes: ByteArray): String? {
        val pull = tryAndroidPullParser(xmlBytes)
        if (pull != null) {
            var event = pull.eventType
            while (event != XmlPullParser.END_DOCUMENT) {
                if (event == XmlPullParser.START_TAG && localName(pull.name) == "sheet") {
                    val name = pull.getAttributeValue(null, "name")
                    if (!name.isNullOrBlank()) return name
                }
                event = pull.next()
            }
            return null
        }
        val root = parseDomSafe(xmlBytes) ?: return null
        val sheets = root.getElementsByTagName("*")
        for (i in 0 until sheets.length) {
            val el = sheets.item(i) as? Element ?: continue
            if (localName(el.tagName) == "sheet") {
                val name = el.getAttribute("name")
                if (name.isNotBlank()) return name
            }
        }
        return null
    }

    private fun parseXlsxSharedStrings(xmlBytes: ByteArray): List<String> {
        val pull = tryAndroidPullParser(xmlBytes)
        if (pull != null) {
            val result = mutableListOf<String>()
            var inSi = false
            var inT = false
            val buf = StringBuilder()
            var event = pull.eventType
            while (event != XmlPullParser.END_DOCUMENT) {
                when (event) {
                    XmlPullParser.START_TAG -> {
                        when (localName(pull.name)) {
                            "si" -> {
                                inSi = true
                                buf.setLength(0)
                            }
                            "t" -> if (inSi) inT = true
                        }
                    }
                    XmlPullParser.TEXT -> {
                        if (inSi && inT) buf.append(pull.text.orEmpty())
                    }
                    XmlPullParser.END_TAG -> {
                        when (localName(pull.name)) {
                            "t" -> inT = false
                            "si" -> {
                                result.add(buf.toString())
                                inSi = false
                            }
                        }
                    }
                }
                event = pull.next()
            }
            return result
        }

        val root = parseDomSafe(xmlBytes) ?: return emptyList()
        val result = mutableListOf<String>()
        val children = root.childNodes
        for (i in 0 until children.length) {
            val node = children.item(i)
            if (node is Element && localName(node.tagName) == "si") {
                val sb = StringBuilder()
                collectTagText(node, "t", sb)
                result.add(sb.toString())
            }
        }
        return result
    }

    private fun parseXlsxWorksheetRows(
        xmlBytes: ByteArray,
        sharedStrings: List<String>,
        maxRows: Int,
    ): Pair<List<List<String>>, Boolean> {
        val pull = tryAndroidPullParser(xmlBytes)
        if (pull != null) {
            val rows = mutableListOf<List<String>>()
            var truncated = false
            var inRow = false
            var currentCells = mutableMapOf<Int, String>()
            var nextAutoCol = 0
            var cellType = ""
            var cellColIdx = -1
            var inValue = false
            var inInlineText = false
            val valueBuf = StringBuilder()

            var event = pull.eventType
            while (event != XmlPullParser.END_DOCUMENT) {
                when (event) {
                    XmlPullParser.START_TAG -> {
                        when (localName(pull.name)) {
                            "row" -> {
                                if (rows.size >= maxRows + 1) {
                                    truncated = true
                                    break
                                }
                                inRow = true
                                currentCells = mutableMapOf()
                                nextAutoCol = 0
                            }
                            "c" -> if (inRow) {
                                cellType = pull.getAttributeValue(null, "t").orEmpty()
                                val ref = pull.getAttributeValue(null, "r").orEmpty()
                                val parsedIdx = excelColRefToIndex(ref)
                                cellColIdx = if (parsedIdx >= 0) parsedIdx else nextAutoCol
                                nextAutoCol = cellColIdx + 1
                                valueBuf.setLength(0)
                            }
                            "v" -> if (inRow) inValue = true
                            "t" -> if (inRow && cellType == "inlineStr") inInlineText = true
                        }
                    }
                    XmlPullParser.TEXT -> {
                        if (inRow && (inValue || inInlineText)) {
                            valueBuf.append(pull.text.orEmpty())
                        }
                    }
                    XmlPullParser.END_TAG -> {
                        when (localName(pull.name)) {
                            "v" -> inValue = false
                            "t" -> inInlineText = false
                            "c" -> if (inRow && cellColIdx in 0 until MAX_SPREADSHEET_COLS) {
                                val resolved = resolveXlsxCellValue(cellType, valueBuf.toString(), sharedStrings)
                                currentCells[cellColIdx] = resolved
                            }
                            "row" -> if (inRow) {
                                inRow = false
                                if (currentCells.isNotEmpty()) {
                                    val maxCol = currentCells.keys.max()
                                    val list = List(maxCol + 1) { idx -> currentCells[idx].orEmpty() }
                                    rows.add(list)
                                }
                            }
                        }
                    }
                }
                event = pull.next()
            }
            return rows to truncated
        }

        val root = parseDomSafe(xmlBytes) ?: return emptyList<List<String>>() to false
        val rows = mutableListOf<List<String>>()
        var truncated = false
        val allNodes = root.getElementsByTagName("*")
        for (i in 0 until allNodes.length) {
            val rowEl = allNodes.item(i) as? Element ?: continue
            if (localName(rowEl.tagName) != "row") continue
            if (rows.size >= maxRows + 1) {
                truncated = true
                break
            }
            val currentCells = mutableMapOf<Int, String>()
            var nextCol = 0
            val cellNodes = rowEl.childNodes
            for (j in 0 until cellNodes.length) {
                val cellEl = cellNodes.item(j) as? Element ?: continue
                if (localName(cellEl.tagName) != "c") continue
                val cellType = cellEl.getAttribute("t")
                val ref = cellEl.getAttribute("r")
                val idx = excelColRefToIndex(ref).let { if (it >= 0) it else nextCol }
                nextCol = idx + 1
                val raw = StringBuilder()
                if (cellType == "inlineStr") {
                    collectTagText(cellEl, "t", raw)
                } else {
                    collectTagText(cellEl, "v", raw)
                }
                if (idx in 0 until MAX_SPREADSHEET_COLS) {
                    currentCells[idx] = resolveXlsxCellValue(cellType, raw.toString(), sharedStrings)
                }
            }
            if (currentCells.isNotEmpty()) {
                val maxCol = currentCells.keys.max()
                rows.add(List(maxCol + 1) { col -> currentCells[col].orEmpty() })
            }
        }
        return rows to truncated
    }

    private fun resolveXlsxCellValue(
        cellType: String,
        rawValue: String,
        sharedStrings: List<String>,
    ): String = when (cellType) {
        "s" -> rawValue.trim().toIntOrNull()?.let { sharedStrings.getOrNull(it) }.orEmpty()
        "b" -> if (rawValue.trim() == "1") "TRUE" else "FALSE"
        else -> rawValue
    }

    private fun parseDocxDocumentXml(xmlBytes: ByteArray): DocxDocumentData {
        val pull = tryAndroidPullParser(xmlBytes)
        if (pull != null) {
            val blocks = mutableListOf<String>()
            var inParagraph = false
            var inText = false
            var inTableRow = false
            var inTableCell = false
            var currentStyle = ""
            val pBuf = StringBuilder()
            val rowCells = mutableListOf<String>()
            val cellBuf = StringBuilder()

            var event = pull.eventType
            while (event != XmlPullParser.END_DOCUMENT) {
                when (event) {
                    XmlPullParser.START_TAG -> {
                        when (localName(pull.name)) {
                            "tr" -> {
                                inTableRow = true
                                rowCells.clear()
                            }
                            "tc" -> if (inTableRow) {
                                inTableCell = true
                                cellBuf.setLength(0)
                            }
                            "p" -> {
                                inParagraph = true
                                currentStyle = ""
                                pBuf.setLength(0)
                            }
                            "pStyle" -> if (inParagraph) {
                                val styleVal = pull.getAttributeValue(null, "val")
                                    ?: (0 until pull.attributeCount).firstNotNullOfOrNull { idx ->
                                        if (localName(pull.getAttributeName(idx)) == "val") pull.getAttributeValue(idx) else null
                                    }
                                if (!styleVal.isNullOrBlank()) currentStyle = styleVal
                            }
                            "t" -> if (inParagraph) inText = true
                            "tab" -> if (inParagraph) pBuf.append("    ")
                            "br", "cr" -> if (inParagraph) pBuf.append('\n')
                        }
                    }
                    XmlPullParser.TEXT -> {
                        if (inParagraph && inText) {
                            pBuf.append(pull.text.orEmpty())
                        }
                    }
                    XmlPullParser.END_TAG -> {
                        when (localName(pull.name)) {
                            "t" -> inText = false
                            "p" -> {
                                val text = pBuf.toString().trim()
                                if (inTableCell) {
                                    if (text.isNotEmpty()) {
                                        if (cellBuf.isNotEmpty()) cellBuf.append(' ')
                                        cellBuf.append(text)
                                    }
                                } else if (text.isNotEmpty()) {
                                    blocks.add(formatDocxParagraph(currentStyle, text))
                                }
                                inParagraph = false
                            }
                            "tc" -> if (inTableRow) {
                                rowCells.add(cellBuf.toString().trim())
                                inTableCell = false
                            }
                            "tr" -> if (inTableRow) {
                                if (rowCells.any { it.isNotEmpty() }) {
                                    blocks.add(rowCells.joinToString(" | "))
                                }
                                inTableRow = false
                            }
                        }
                    }
                }
                event = pull.next()
            }
            return DocxDocumentData(
                markdown = blocks.joinToString("\n\n"),
                paragraphCount = blocks.size,
            )
        }

        val root = parseDomSafe(xmlBytes) ?: return DocxDocumentData("", 0)
        val blocks = mutableListOf<String>()
        val body = findFirstElementByLocalName(root, "body") ?: root
        val children = body.childNodes
        for (i in 0 until children.length) {
            val child = children.item(i) as? Element ?: continue
            when (localName(child.tagName)) {
                "p" -> {
                    val style = extractDocxParagraphStyle(child)
                    val text = extractDocxParagraphText(child).trim()
                    if (text.isNotEmpty()) blocks.add(formatDocxParagraph(style, text))
                }
                "tbl" -> {
                    val trs = child.getElementsByTagName("*")
                    for (r in 0 until trs.length) {
                        val tr = trs.item(r) as? Element ?: continue
                        if (localName(tr.tagName) != "tr") continue
                        val cells = mutableListOf<String>()
                        val tcNodes = tr.childNodes
                        for (c in 0 until tcNodes.length) {
                            val tc = tcNodes.item(c) as? Element ?: continue
                            if (localName(tc.tagName) != "tc") continue
                            val sb = StringBuilder()
                            collectTagText(tc, "t", sb)
                            cells.add(sb.toString().trim())
                        }
                        if (cells.any { it.isNotEmpty() }) {
                            blocks.add(cells.joinToString(" | "))
                        }
                    }
                }
            }
        }
        return DocxDocumentData(
            markdown = blocks.joinToString("\n\n"),
            paragraphCount = blocks.size,
        )
    }

    private fun formatDocxParagraph(style: String, text: String): String {
        val lower = style.lowercase()
        return when {
            lower == "title" || lower.contains("heading1") || lower == "heading 1" -> "# $text"
            lower.contains("heading2") || lower == "heading 2" -> "## $text"
            lower.contains("heading3") || lower == "heading 3" -> "### $text"
            lower.contains("list") -> "- $text"
            else -> text
        }
    }

    private fun extractDocxParagraphStyle(p: Element): String {
        val nodes = p.getElementsByTagName("*")
        for (i in 0 until nodes.length) {
            val el = nodes.item(i) as? Element ?: continue
            if (localName(el.tagName) == "pStyle") {
                val attrs = el.attributes
                for (a in 0 until attrs.length) {
                    val attr = attrs.item(a)
                    if (localName(attr.nodeName) == "val") {
                        return attr.nodeValue.orEmpty()
                    }
                }
            }
        }
        return ""
    }

    private fun extractDocxParagraphText(p: Element): String {
        val sb = StringBuilder()
        fun walk(node: Node) {
            if (node is Element) {
                when (localName(node.tagName)) {
                    "t" -> sb.append(node.textContent.orEmpty())
                    "tab" -> sb.append("    ")
                    "br", "cr" -> sb.append('\n')
                    else -> {
                        val kids = node.childNodes
                        for (i in 0 until kids.length) walk(kids.item(i))
                    }
                }
            }
        }
        walk(p)
        return sb.toString()
    }

    private fun parsePptxSlideParagraphs(xmlBytes: ByteArray): List<String> {
        val pull = tryAndroidPullParser(xmlBytes)
        if (pull != null) {
            val paragraphs = mutableListOf<String>()
            var inP = false
            var inT = false
            val pBuf = StringBuilder()
            var event = pull.eventType
            while (event != XmlPullParser.END_DOCUMENT) {
                when (event) {
                    XmlPullParser.START_TAG -> {
                        when (localName(pull.name)) {
                            "p" -> {
                                inP = true
                                pBuf.setLength(0)
                            }
                            "t" -> if (inP) inT = true
                            "br" -> if (inP) pBuf.append('\n')
                        }
                    }
                    XmlPullParser.TEXT -> {
                        if (inP && inT) pBuf.append(pull.text.orEmpty())
                    }
                    XmlPullParser.END_TAG -> {
                        when (localName(pull.name)) {
                            "t" -> inT = false
                            "p" -> {
                                val text = pBuf.toString().trim()
                                if (text.isNotEmpty()) paragraphs.add(text)
                                inP = false
                            }
                        }
                    }
                }
                event = pull.next()
            }
            return paragraphs
        }

        val root = parseDomSafe(xmlBytes) ?: return emptyList()
        val paragraphs = mutableListOf<String>()
        val all = root.getElementsByTagName("*")
        for (i in 0 until all.length) {
            val el = all.item(i) as? Element ?: continue
            if (localName(el.tagName) != "p") continue
            val sb = StringBuilder()
            collectTagText(el, "t", sb)
            val text = sb.toString().trim()
            if (text.isNotEmpty()) paragraphs.add(text)
        }
        return paragraphs
    }

    private fun collectTagText(root: Element, targetLocalName: String, out: StringBuilder) {
        val nodes = root.getElementsByTagName("*")
        for (i in 0 until nodes.length) {
            val el = nodes.item(i) as? Element ?: continue
            if (localName(el.tagName) == targetLocalName) {
                out.append(el.textContent.orEmpty())
            }
        }
    }

    private fun findFirstElementByLocalName(root: Element, name: String): Element? {
        val nodes = root.getElementsByTagName("*")
        for (i in 0 until nodes.length) {
            val el = nodes.item(i) as? Element ?: continue
            if (localName(el.tagName) == name) return el
        }
        return null
    }

    private fun localName(rawName: String?): String =
        rawName?.substringAfterLast(':').orEmpty()

    private fun padRow(row: List<String>, width: Int): List<String> =
        if (row.size >= width) row.take(width) else row + List(width - row.size) { "" }

    private fun readEntryBounded(zis: ZipInputStream): ByteArray {
        val out = ByteArrayOutputStream()
        val buf = ByteArray(8192)
        var total = 0
        while (true) {
            val read = zis.read(buf)
            if (read <= 0) break
            val allowed = (MAX_ZIP_ENTRY_BYTES - total).coerceAtMost(read)
            if (allowed > 0) {
                out.write(buf, 0, allowed)
                total += allowed
            }
            if (total >= MAX_ZIP_ENTRY_BYTES) break
        }
        return out.toByteArray()
    }
}
