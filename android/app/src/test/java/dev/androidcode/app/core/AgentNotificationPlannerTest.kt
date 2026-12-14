package dev.androidcode.app.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class AgentNotificationPlannerTest {

    @Test
    fun parsesAndPlansPermissionWithThreeDynamicOptions() {
        val raw = """
            {
              "event": "interaction_requested",
              "sessionId": "s1",
              "sessionTitle": "Fix login",
              "workspaceName": "demo",
              "interactionId": "perm-42",
              "kind": "permission",
              "toolName": "Bash",
              "title": "Bash",
              "summary": "Run npm test",
              "freeText": true,
              "sensitive": false,
              "multiSelect": false,
              "questionCount": 1,
              "options": [
                {"id": "allowOnce", "label": "Allow once", "kind": "allowOnce"},
                {"id": "allowAlways", "label": "Allow for session", "kind": "allowAlways"},
                {"id": "deny", "label": "Deny", "kind": "deny"}
              ]
            }
        """.trimIndent()

        val parsed = AgentNotificationPlanner.parseEventJson(raw) as CoreNotificationEventPayload.InteractionRequested
        val plan = AgentNotificationPlanner.planInteractionNotification(parsed)

        assertFalse(plan.isComplexForm)
        assertEquals(3, plan.actions.size)
        assertEquals(NotificationActionSpec.OptionButton("allowOnce", "Allow once"), plan.actions[0])
        assertEquals(NotificationActionSpec.OptionButton("allowAlways", "Allow for session"), plan.actions[1])
        assertEquals(NotificationActionSpec.OptionButton("deny", "Deny"), plan.actions[2])
        assertEquals("demo · Fix login", plan.subText)
    }

    @Test
    fun permissionWithFourOptionsFallsBackToTwoPlusOpenPopup() {
        val ev = CoreNotificationEventPayload.InteractionRequested(
            sessionId = "s1",
            sessionTitle = "Auto refactor",
            workspaceName = "app",
            interactionId = "perm-auto",
            kind = "permission",
            toolName = "Bash",
            title = "Bash",
            summary = "rm -rf dist",
            freeText = true,
            sensitive = false,
            multiSelect = false,
            questionCount = 1,
            options = listOf(
                DynamicInteractionOption("allowOnce", "Allow once", "allowOnce"),
                DynamicInteractionOption("allowAlways", "Allow for session", "allowAlways"),
                DynamicInteractionOption("fullAccess", "Full access", "custom"),
                DynamicInteractionOption("deny", "Deny", "deny"),
            ),
        )

        val plan = AgentNotificationPlanner.planInteractionNotification(ev)
        assertTrue(plan.isComplexForm)
        assertEquals(3, plan.actions.size)
        assertEquals(NotificationActionSpec.OptionButton("allowOnce", "Allow once"), plan.actions[0])
        assertEquals(NotificationActionSpec.OptionButton("allowAlways", "Allow for session"), plan.actions[1])
        assertTrue(plan.actions[2] is NotificationActionSpec.OpenPopup)
    }

    @Test
    fun singleQuestionWithTwoOptionsIncludesExactAgentLabelsAndDirectReply() {
        val ev = CoreNotificationEventPayload.InteractionRequested(
            sessionId = "s2",
            sessionTitle = "Setup DB",
            workspaceName = "api",
            interactionId = "q-db",
            kind = "userInput",
            toolName = "AskUserQuestion",
            title = "Database",
            summary = "Which database should we configure?",
            freeText = true,
            sensitive = false,
            multiSelect = false,
            questionCount = 1,
            options = listOf(
                DynamicInteractionOption("PostgreSQL", "PostgreSQL"),
                DynamicInteractionOption("SQLite", "SQLite"),
            ),
        )

        val plan = AgentNotificationPlanner.planInteractionNotification(ev)
        assertFalse(plan.isComplexForm)
        assertEquals(3, plan.actions.size)
        assertEquals(NotificationActionSpec.OptionButton("PostgreSQL", "PostgreSQL"), plan.actions[0])
        assertEquals(NotificationActionSpec.OptionButton("SQLite", "SQLite"), plan.actions[1])
        assertTrue(plan.actions[2] is NotificationActionSpec.DirectReply)
    }

    @Test
    fun multiQuestionMultiSelectAndSensitiveFormsRouteToOpenPopup() {
        val base = CoreNotificationEventPayload.InteractionRequested(
            sessionId = "s3",
            sessionTitle = "Configure auth",
            workspaceName = "web",
            interactionId = "q-complex",
            kind = "userInput",
            toolName = "AskUserQuestion",
            title = "Auth",
            summary = "Select providers",
            freeText = true,
            sensitive = false,
            multiSelect = true,
            questionCount = 1,
            options = listOf(
                DynamicInteractionOption("google", "Google"),
                DynamicInteractionOption("github", "GitHub"),
            ),
        )

        val multiSelectPlan = AgentNotificationPlanner.planInteractionNotification(base)
        assertTrue(multiSelectPlan.isComplexForm)
        assertEquals(1, multiSelectPlan.actions.size)
        assertTrue(multiSelectPlan.actions[0] is NotificationActionSpec.OpenPopup)

        val multiStepPlan = AgentNotificationPlanner.planInteractionNotification(
            base.copy(multiSelect = false, questionCount = 2),
        )
        assertTrue(multiStepPlan.isComplexForm)
        assertEquals(1, multiStepPlan.actions.size)
        assertTrue(multiStepPlan.actions[0] is NotificationActionSpec.OpenPopup)

        val sensitivePlan = AgentNotificationPlanner.planInteractionNotification(
            base.copy(multiSelect = false, sensitive = true),
        )
        assertTrue(sensitivePlan.isComplexForm)
        assertEquals(1, sensitivePlan.actions.size)
        assertTrue(sensitivePlan.actions[0] is NotificationActionSpec.OpenPopup)
    }

    @Test
    fun crossProcessPrefsAndActivitySerializeCleanly() {
        val prefs = CrossProcessNotificationPrefs(
            taskNotificationsEnabled = true,
            notificationSoundEnabled = false,
            floatingPopupEnabled = true,
            floatingPopupOnlyWhenActive = true,
        )
        assertEquals(prefs, AgentNotificationPlanner.parsePrefsJson(AgentNotificationPlanner.serializePrefsJson(prefs)))

        val activity = AgentActivitySnapshot(activeCount = 2, pendingInteractionCount = 1)
        assertEquals(activity, AgentNotificationPlanner.parseActivityJson(AgentNotificationPlanner.serializeActivityJson(activity)))
        assertTrue(activity.hasActiveWork)
        assertFalse(AgentActivitySnapshot(0, 0).hasActiveWork)

        assertNotEquals(
            AgentNotificationPlanner.interactionNotificationId("req-1"),
            AgentNotificationPlanner.interactionNotificationId("req-2"),
        )
    }
}
