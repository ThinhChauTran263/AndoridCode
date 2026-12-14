package dev.androidcode.app.domain.catalog

import dev.androidcode.app.domain.model.BuiltinPluginItem
import dev.androidcode.app.domain.model.SkillCatalogItem
import dev.androidcode.app.domain.model.SlashCommandItem

/**
 * Complete offline-first catalog of AndroidCode's 11 official on-device plugins
 * (plus AndroidCode Safety Core = 12 total), bundled skills, and built-in slash commands.
 * Zero proprietary server dependencies — every capability works on-device.
 */
object BuiltinPluginsCatalog {

    val officialPlugins: List<BuiltinPluginItem> = listOf(
        BuiltinPluginItem(
            id = "androidcode-guide",
            name = "AndroidCode Guide",
            description = "Usage & self-diagnosis guide for MCP, commands, skills, hooks & plugins",
            iconKey = "guide",
            skillCommand = "/skill androidcode-guide",
            bundledSkills = listOf("androidcode-guide"),
        ),
        BuiltinPluginItem(
            id = "pdf",
            name = "PDF",
            description = "PDF production skills & native PDF viewer panel",
            iconKey = "pdf",
            skillCommand = "/skill pdf",
            bundledSkills = listOf("pdf"),
            viewerExtensions = listOf("pdf"),
        ),
        BuiltinPluginItem(
            id = "presentations",
            name = "Presentations",
            description = "PPTX & HTML presentation skills & slide viewer",
            iconKey = "presentations",
            skillCommand = "/skill presentations",
            bundledSkills = listOf("presentations"),
            viewerExtensions = listOf("pptx", "html", "htm"),
        ),
        BuiltinPluginItem(
            id = "spreadsheets",
            name = "Spreadsheets",
            description = "XLSX/CSV spreadsheet skills & table grid viewer",
            iconKey = "spreadsheets",
            skillCommand = "/skill spreadsheets",
            bundledSkills = listOf("spreadsheets"),
            viewerExtensions = listOf("xlsx", "csv", "tsv"),
        ),
        BuiltinPluginItem(
            id = "documents",
            name = "Documents",
            description = "DOCX/Markdown document skills & rich reader",
            iconKey = "documents",
            skillCommand = "/skill documents",
            bundledSkills = listOf("documents"),
            viewerExtensions = listOf("docx", "md", "txt"),
        ),
        BuiltinPluginItem(
            id = "browser-use",
            name = "Browser Use",
            description = "On-device WebView browser preview, console inspect & Vision capture",
            iconKey = "browser",
            skillCommand = "/skill browser-use",
            bundledSkills = listOf("browser-use"),
            opensPreviewTab = true,
        ),
        BuiltinPluginItem(
            id = "design",
            name = "Design",
            description = "UI, web, app prototypes & HTML decks craft workflow",
            iconKey = "design",
            skillCommand = "/skill design",
            bundledSkills = listOf("design"),
            viewerExtensions = listOf("html", "htm", "svg"),
        ),
        BuiltinPluginItem(
            id = "visualize",
            name = "Visualize",
            description = "Interactive explanations, SVG/Chart.js charts & live previews",
            iconKey = "visualize",
            skillCommand = "/skill visualize",
            bundledSkills = listOf("visualize"),
            viewerExtensions = listOf("html", "htm", "svg"),
        ),
        BuiltinPluginItem(
            id = "superpowers",
            name = "Superpowers",
            description = "Brainstorming, TDD, debugging & planning workflows",
            iconKey = "superpowers",
            skillCommand = "/skill superpowers",
            bundledSkills = listOf(
                "superpowers",
                "brainstorming",
                "tdd",
                "systematic-debugging",
                "writing-plans",
                "verification-before-completion",
            ),
        ),
        BuiltinPluginItem(
            id = "skill-creator",
            name = "Skill Creator",
            description = "Create & validate workspace SKILL.md skills",
            iconKey = "skill-creator",
            skillCommand = "/skill skill-creator",
            bundledSkills = listOf("skill-creator"),
        ),
        BuiltinPluginItem(
            id = "plugin-creator",
            name = "Plugin Creator",
            description = "Create & validate workspace plugins & hooks",
            iconKey = "plugin-creator",
            skillCommand = "/skill plugin-creator",
            bundledSkills = listOf("plugin-creator"),
        ),
    )

    val safetyCorePlugin: BuiltinPluginItem = BuiltinPluginItem(
        id = "safety-core",
        name = "AndroidCode Safety Core",
        description = "Non-bypassable PreToolUse credential gate, shell policy guard & secret redaction",
        iconKey = "safety",
        skillCommand = "/hooks",
        bundledSkills = emptyList(),
        isSafetyCore = true,
        enabled = true,
    )

    val allPlugins: List<BuiltinPluginItem> = officialPlugins + safetyCorePlugin

    val defaultBundledSkills: List<SkillCatalogItem> = listOf(
        SkillCatalogItem("androidcode-guide", "Self-diagnosis & configuration guide for MCP, commands, skills, hooks & plugins", "builtin://androidcode-guide", true),
        SkillCatalogItem("dynamic-workflows", "Design and run multi-stage dynamic DAG workflows (/workflow)", "builtin://dynamic-workflows", true),
        SkillCatalogItem("pdf", "Create, inspect, and view PDF reports on-device", "builtin://pdf", true),
        SkillCatalogItem("presentations", "Build PPTX and HTML presentation slide decks", "builtin://presentations", true),
        SkillCatalogItem("spreadsheets", "Generate and analyze XLSX/CSV spreadsheets with formulas", "builtin://spreadsheets", true),
        SkillCatalogItem("documents", "Author and format DOCX and Markdown technical documents", "builtin://documents", true),
        SkillCatalogItem("browser-use", "Verify local web apps in Preview WebView with console & Vision capture", "builtin://browser-use", true),
        SkillCatalogItem("design", "Craft polished UI, web apps, mobile prototypes & HTML decks", "builtin://design", true),
        SkillCatalogItem("visualize", "Create interactive explanations, SVG diagrams & Chart.js previews", "builtin://visualize", true),
        SkillCatalogItem("superpowers", "Structured brainstorming, TDD, debugging, planning & verification workflows", "builtin://superpowers", true),
        SkillCatalogItem("brainstorming", "Explore requirements and tradeoffs before coding", "builtin://superpowers/brainstorming", true),
        SkillCatalogItem("tdd", "Red-green-refactor test-driven development workflow", "builtin://superpowers/tdd", true),
        SkillCatalogItem("systematic-debugging", "Root-cause investigation before proposing fixes", "builtin://superpowers/systematic-debugging", true),
        SkillCatalogItem("writing-plans", "Break specs into ordered, verifiable implementation steps", "builtin://superpowers/writing-plans", true),
        SkillCatalogItem("skill-creator", "Scaffold and validate workspace .androidcode/skills/*/SKILL.md modules", "builtin://skill-creator", true),
        SkillCatalogItem("plugin-creator", "Scaffold and validate workspace plugins and SHA-256 hooks", "builtin://plugin-creator", true),
    )

    val defaultSlashCommands: List<SlashCommandItem> = listOf(
        SlashCommandItem("/goal", "Show or start an iterative verification goal loop", "builtin"),
        SlashCommandItem("/workflow", "Design and launch a dynamic multi-stage workflow for a task", "builtin"),
        SlashCommandItem("/compact", "Compact the current conversation context window", "builtin"),
        SlashCommandItem("/init", "Inspect repository and generate workspace AGENTS.md instructions", "builtin"),
        SlashCommandItem("/plugins", "List built-in official plugins and workspace extensions", "builtin"),
        SlashCommandItem("/hooks", "Inspect active lifecycle hooks and safety audit events", "builtin"),
        SlashCommandItem("/skill", "Load a bundled or workspace SKILL.md into the active turn", "builtin"),
        SlashCommandItem("/permission", "Set tool permission policy (ask, session, full, readonly)", "builtin"),
        SlashCommandItem("/effort", "Set reasoning effort (default, off, low, medium, high, extra_high)", "builtin"),
        SlashCommandItem("/review", "Review uncommitted workspace diff for bugs and security issues", "builtin"),
        SlashCommandItem("/rewind", "Rewind workspace files to a previous turn checkpoint", "builtin"),
        SlashCommandItem("/mcp", "Inspect configured MCP servers and live tool status", "builtin"),
        SlashCommandItem("/side", "Ask an ephemeral side question without mutating main history", "builtin"),
        SlashCommandItem("/export", "Export the current session transcript as Markdown", "builtin"),
        SlashCommandItem("/mode", "Switch agent mode (build, plan, explore, goal)", "builtin"),
        SlashCommandItem("/model", "Switch the active model ID for subsequent turns", "builtin"),
        SlashCommandItem("/new", "Start a fresh conversation session", "builtin"),
        SlashCommandItem("/help", "List available built-in, workspace, and skill slash commands", "builtin"),
    )

    val viewableDocumentExtensions: Set<String> = setOf(
        "pdf",
        "csv",
        "tsv",
        "xlsx",
        "docx",
        "md",
        "markdown",
        "txt",
        "html",
        "htm",
        "svg",
        "pptx",
    )

    val binaryDocumentExtensions: Set<String> = setOf("pdf", "xlsx", "docx", "pptx")

    fun extensionOf(path: String): String =
        path.substringAfterLast('/', path).substringAfterLast('.', "").lowercase()

    fun isViewableDocumentPath(path: String): Boolean =
        extensionOf(path) in viewableDocumentExtensions

    fun isBinaryDocumentPath(path: String): Boolean =
        extensionOf(path) in binaryDocumentExtensions
}
