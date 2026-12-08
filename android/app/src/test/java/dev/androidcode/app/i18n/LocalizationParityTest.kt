package dev.androidcode.app.i18n

import dev.androidcode.app.domain.catalog.ZCodeCatalogDefaults
import dev.androidcode.app.domain.model.ProviderGroup
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory

class LocalizationParityTest {

    private fun locateResDir(): File {
        val candidates = listOf(
            File("src/main/res"),
            File("app/src/main/res"),
            File("android/app/src/main/res"),
        )
        return candidates.firstOrNull { it.isDirectory }
            ?: error("Unable to locate Android res/ directory from ${File(".").absolutePath}")
    }

    private fun parseStringsXml(file: File): LinkedHashMap<String, String> {
        assertTrue("Expected strings file to exist: ${file.absolutePath}", file.exists())
        val doc = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file)
        val nodes = doc.getElementsByTagName("string")
        val map = LinkedHashMap<String, String>()
        for (i in 0 until nodes.length) {
            val elem = nodes.item(i) as Element
            val key = elem.getAttribute("name")
            assertFalse("Blank string resource name in ${file.name}", key.isBlank())
            assertFalse("Duplicate string key '$key' in ${file.name}", map.containsKey(key))
            map[key] = elem.textContent.orEmpty()
        }
        return map
    }

    private fun extractFormatSpecifiers(value: String): List<String> {
        val regex = Regex("%\\d+\\$[sd]")
        return regex.findAll(value).map { it.value }.sorted().toList()
    }

    @Test
    fun `en and vi strings have 100 percent key parity and zero blank values`() {
        val resDir = locateResDir()
        val enStrings = parseStringsXml(File(resDir, "values/strings.xml"))
        val viStrings = parseStringsXml(File(resDir, "values-vi/strings.xml"))

        assertTrue("English strings.xml must not be empty", enStrings.isNotEmpty())

        val missingInVi = enStrings.keys - viStrings.keys
        val extraInVi = viStrings.keys - enStrings.keys
        assertEquals("Keys present in values/strings.xml but missing in values-vi/strings.xml", emptySet<String>(), missingInVi)
        assertEquals("Extra keys in values-vi/strings.xml not present in values/strings.xml", emptySet<String>(), extraInVi)

        for ((key, enVal) in enStrings) {
            val viVal = viStrings.getValue(key)
            assertFalse("Blank English string for key '$key'", enVal.trim().isEmpty())
            assertFalse("Blank Vietnamese string for key '$key'", viVal.trim().isEmpty())
            assertEquals(
                "Mismatched format specifiers for key '$key'",
                extractFormatSpecifiers(enVal),
                extractFormatSpecifiers(viVal),
            )
        }
    }

    @Test
    fun `zcode catalog defaults expose all 37 BYOK presets across all 4 groups`() {
        assertEquals(37, ZCodeCatalogDefaults.presets.size)
        val uniqueIds = ZCodeCatalogDefaults.presets.map { it.presetId }.toSet()
        assertEquals(37, uniqueIds.size)

        val grouped = ZCodeCatalogDefaults.groupedPresets()
        assertEquals(4, grouped.getValue(ProviderGroup.ZHIPU).size)
        assertEquals(5, grouped.getValue(ProviderGroup.GLOBAL).size)
        assertEquals(8, grouped.getValue(ProviderGroup.OPENCODE).size)
        assertEquals(20, grouped.getValue(ProviderGroup.OTHER).size)
    }
}
