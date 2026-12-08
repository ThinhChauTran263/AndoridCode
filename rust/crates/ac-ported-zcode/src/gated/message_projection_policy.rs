//! The Rust port of `packages/shared/src/conversation-message-projection-policy.ts`.


use serde_json::{Map, Value};

const MODEL_ONLY_VISIBILITY: &str = "model-only";
const FORK_SOURCE: &str = "fork";
const GOAL_CONTINUATION_REMINDER_PREFIX: &str = "<system-reminder source=\"goal-continuation\">";
const GOAL_CONTINUATION_TEXT_MARKER: &str = "Continue working toward the active session goal.";
const GOAL_STATE_TEXT_MARKER: &str = "Current session goal state";
const TASK_NOTIFICATION_PREFIX: &str = "<task-notification>";
const SUBAGENT_NOTIFICATION_PREFIX: &str = "<subagent-notification>";
const REWIND_NOTICE_MARKERS: [&str; 2] =
    ["Conversation rewind applied.", "Workspace rewind applied."];

const PROVIDER_CONTEXT_SYNTHETIC_SOURCES: [&str; 19] = [
    "agent_listing_delta",
    "agent_control_message",
    "background_task",
    "goal-continuation",
    "goal_completion_verification",
    "goal_state_change",
    "plugin_reference",
    "bot_topic_context",
    "queued_system_notification",
    "resume_goal_state",
    "resume_referenced_session_context",
    "rewind",
    "selection_side_chat",
    "subagent",
    "subagent_message",
    "target_continuation",
    "task_notification",
    "task_status",
    "todo_reminder",
];

const MODEL_ONLY_TURN_TRIGGER_SOURCES: [&str; 6] = [
    "background_task",
    "task_notification",
    "subagent",
    "subagent_message",
    "goal-continuation",
    "target_continuation",
];

const MODEL_ONLY_IN_TURN_PRESENTATIONS: [&str; 2] =
    ["task_notification_steer", "subagent_reply_steer"];

fn is_js_ws(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

fn is_defined(v: Option<&Value>) -> bool {
    v.is_some_and(|val| !super::js::is_undefined(val))
}

fn defined_non_null(v: Option<&Value>) -> Option<&Value> {
    v.filter(|val| !val.is_null() && !super::js::is_undefined(val))
}

fn is_marker_primitive(o: &Map<String, Value>) -> bool {
    o.len() == 1
        && o.keys()
            .next()
            .is_some_and(|k| matches!(k.as_str(), "$undefined" | "$utf16" | "$num" | "$bigint"))
}

fn metadata_record(value: Option<&Value>) -> Option<&Map<String, Value>> {
    let o = value?.as_object()?;
    if is_marker_primitive(o) {
        return None;
    }
    Some(o)
}

fn string_value(value: Option<&Value>) -> Option<&str> {
    value?.as_str().filter(|s| !s.is_empty())
}

fn is_js_string(value: Option<&Value>) -> bool {
    match value {
        Some(Value::String(_)) => true,
        Some(Value::Object(o)) if o.len() == 1 && o.contains_key("$utf16") => true,
        _ => false,
    }
}

fn str_prop<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    obj.get(key).and_then(Value::as_str)
}

fn extract_info_parts(message: &Value) -> Result<(&Map<String, Value>, &[Value]), String> {
    let msg = metadata_record(Some(message))
        .ok_or_else(|| "TypeError: message must be an object".to_string())?;
    let info = metadata_record(msg.get("info"))
        .ok_or_else(|| "TypeError: message.info must be an object".to_string())?;
    let parts = match defined_non_null(msg.get("parts")) {
        None => &[][..],
        Some(Value::Array(arr)) => arr.as_slice(),
        Some(_) => return Err("TypeError: message.parts must be an array".to_string()),
    };
    Ok((info, parts))
}

fn part_obj(part: &Value) -> Result<&Map<String, Value>, String> {
    metadata_record(Some(part))
        .ok_or_else(|| "TypeError: message part must be an object".to_string())
}

fn has_session_fork_context(metadata: Option<&Map<String, Value>>) -> bool {
    metadata
        .and_then(|m| metadata_record(m.get("forkContext")))
        .and_then(|fc| str_prop(fc, "kind"))
        == Some("session_fork")
}

fn is_timeline_only_message(info: &Map<String, Value>, parts: &[Value]) -> Result<bool, String> {
    if metadata_record(info.get("semantics")).and_then(|s| str_prop(s, "kind"))
        == Some("timeline_event")
    {
        return Ok(true);
    }
    let info_metadata = metadata_record(info.get("metadata"));
    if str_prop(info, "source") == Some(FORK_SOURCE)
        || string_value(info_metadata.and_then(|m| m.get("source"))) == Some(FORK_SOURCE)
    {
        return Ok(true);
    }
    for part in parts {
        let p = part_obj(part)?;
        let metadata = metadata_record(p.get("metadata"));
        let p_type = str_prop(p, "type");
        if p_type == Some("timeline")
            || has_session_fork_context(metadata)
            || (p_type == Some("compaction")
                && (is_js_string(metadata.and_then(|m| m.get("timelineStatus")))
                    || is_js_string(p.get("summaryMessageId"))))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn has_model_only_part(parts: &[Value]) -> Result<bool, String> {
    for part in parts {
        let p = part_obj(part)?;
        let metadata = metadata_record(p.get("metadata"));
        if metadata.and_then(|m| str_prop(m, "visibility")) == Some(MODEL_ONLY_VISIBILITY)
            || string_value(metadata.and_then(|m| m.get("source"))) == Some("goal-continuation")
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn message_source<'a>(
    info: &'a Map<String, Value>,
    parts: &'a [Value],
) -> Result<Option<&'a str>, String> {
    if let Some(v) = defined_non_null(info.get("source")) {
        return Ok(v.as_str());
    }
    if let Some(s) =
        metadata_record(info.get("metadata")).and_then(|m| string_value(m.get("source")))
    {
        return Ok(Some(s));
    }
    if let Some(v) =
        metadata_record(info.get("semantics")).and_then(|s| defined_non_null(s.get("source")))
    {
        return Ok(v.as_str());
    }
    for part in parts {
        let p = part_obj(part)?;
        if let Some(s) =
            metadata_record(p.get("metadata")).and_then(|m| string_value(m.get("source")))
        {
            return Ok(Some(s));
        }
    }
    Ok(None)
}

fn text_from_parts(parts: &[Value]) -> Result<String, String> {
    let mut out = String::new();
    for part in parts {
        let p = part_obj(part)?;
        if str_prop(p, "type") == Some("text")
            && p.get("ignored") != Some(&Value::Bool(true))
            && let Some(v) = defined_non_null(p.get("text"))
        {
            match v {
                Value::String(s) => out.push_str(s),
                Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
                Value::Number(n) => {
                    if let Some(x) = n.as_f64() {
                        out.push_str(&super::js::number_to_string(x));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

fn has_legacy_system_reminder_context_text(parts: &[Value]) -> Result<bool, String> {
    let raw = text_from_parts(parts)?;
    let text = raw.trim_start_matches(is_js_ws);
    Ok(text.starts_with(GOAL_CONTINUATION_REMINDER_PREFIX)
        || (text.starts_with("<system-reminder>")
            && (text.contains(GOAL_CONTINUATION_TEXT_MARKER)
                || text.contains(GOAL_STATE_TEXT_MARKER)))
        || REWIND_NOTICE_MARKERS.iter().any(|m| text.contains(m)))
}

fn has_legacy_notification_context_text(parts: &[Value]) -> Result<bool, String> {
    let raw = text_from_parts(parts)?;
    let text = raw.trim_start_matches(is_js_ws);
    Ok(
        text.starts_with(TASK_NOTIFICATION_PREFIX)
            || text.starts_with(SUBAGENT_NOTIFICATION_PREFIX),
    )
}

fn any_part_synthetic(parts: &[Value]) -> Result<bool, String> {
    for part in parts {
        if part_obj(part)?.get("synthetic") == Some(&Value::Bool(true)) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn compute_policy(info: &Map<String, Value>, parts: &[Value]) -> Result<&'static str, String> {
    let semantics = metadata_record(info.get("semantics"));

    if semantics.and_then(|s| str_prop(s, "kind")) == Some("compact_summary")
        || is_defined(info.get("summary"))
    {
        return Ok("providerContextOnly");
    }

    if let Some(sem) = semantics {
        let kind = str_prop(sem, "kind");
        let ui_vis = str_prop(sem, "uiVisibility");
        let transcript_vis = str_prop(sem, "transcriptVisibility");
        let origin = str_prop(sem, "origin");

        if kind == Some("timeline_event") && ui_vis != Some("hidden") {
            return Ok("timelineOnly");
        }
        if origin == Some("real_user")
            && info.get("synthetic") != Some(&Value::Bool(true))
            && str_prop(info, "visibility") != Some(MODEL_ONLY_VISIBILITY)
        {
            return Ok("realUserInput");
        }
        if str_prop(info, "role") == Some("assistant")
            && kind == Some("assistant_response")
            && ui_vis == Some("visible")
            && transcript_vis == Some("visible")
        {
            return Ok("visibleAssistant");
        }
        if str_prop(sem, "providerVisibility") == Some("visible") {
            return Ok("providerContextOnly");
        }
        if kind == Some("fork_notice") {
            return Ok("timelineOnly");
        }
        if origin == Some("agent_runtime")
            || ui_vis == Some("hidden")
            || transcript_vis == Some("hidden")
        {
            return Ok("hiddenSynthetic");
        }
    }

    if str_prop(info, "visibility") == Some(MODEL_ONLY_VISIBILITY) || has_model_only_part(parts)? {
        return Ok("providerContextOnly");
    }

    if is_timeline_only_message(info, parts)? {
        return Ok("timelineOnly");
    }

    let source = message_source(info, parts)?;
    if source == Some(FORK_SOURCE) {
        return Ok("timelineOnly");
    }
    if source.is_some_and(|s| PROVIDER_CONTEXT_SYNTHETIC_SOURCES.contains(&s)) {
        return Ok("providerContextOnly");
    }

    if has_legacy_system_reminder_context_text(parts)? {
        return Ok("providerContextOnly");
    }

    let is_synthetic =
        info.get("synthetic") == Some(&Value::Bool(true)) || any_part_synthetic(parts)?;
    if is_synthetic && has_legacy_notification_context_text(parts)? {
        return Ok("providerContextOnly");
    }
    if is_synthetic {
        return Ok("hiddenSynthetic");
    }

    Ok(if str_prop(info, "role") == Some("assistant") {
        "visibleAssistant"
    } else {
        "realUserInput"
    })
}

/// Port of `getConversationMessageProjectionPolicy` (`packages/shared/src/conversation-message-projection-policy.ts:84`).
pub fn get_conversation_message_projection_policy(message: Value) -> Result<String, String> {
    let (info, parts) = extract_info_parts(&message)?;
    Ok(compute_policy(info, parts)?.to_string())
}

/// Port of `isConversationRealUserTurnStarter` (`packages/shared/src/conversation-message-projection-policy.ts:168`).
pub fn is_conversation_real_user_turn_starter(message: Value) -> Result<bool, String> {
    let (info, parts) = extract_info_parts(&message)?;
    if str_prop(info, "role") != Some("user") {
        return Ok(false);
    }
    Ok(compute_policy(info, parts)? == "realUserInput")
}

/// Port of `getConversationModelOnlyTurnTriggerSource` (`packages/shared/src/conversation-message-projection-policy.ts:179`).
pub fn get_conversation_model_only_turn_trigger_source(
    message: Value,
) -> Result<Option<String>, String> {
    let (info, parts) = extract_info_parts(&message)?;
    if str_prop(info, "role") != Some("user") {
        return Ok(None);
    }
    if compute_policy(info, parts)? != "providerContextOnly" {
        return Ok(None);
    }

    let input_presentation = metadata_record(info.get("metadata"))
        .and_then(|m| string_value(m.get("inputPresentation")))
        .or_else(|| {
            parts.iter().find_map(|part| {
                metadata_record(Some(part))
                    .and_then(|p| metadata_record(p.get("metadata")))
                    .and_then(|m| string_value(m.get("inputPresentation")))
            })
        });
    if input_presentation.is_some_and(|p| MODEL_ONLY_IN_TURN_PRESENTATIONS.contains(&p)) {
        return Ok(None);
    }

    if let Some(source) = message_source(info, parts)?
        && MODEL_ONLY_TURN_TRIGGER_SOURCES.contains(&source)
    {
        return Ok(Some(source.to_string()));
    }

    if has_legacy_notification_context_text(parts)? {
        return Ok(Some("background_task".to_string()));
    }
    Ok(None)
}

/// Port of `isConversationProviderContextOnlyMessage` (`packages/shared/src/conversation-message-projection-policy.ts:202`).
pub fn is_conversation_provider_context_only_message(message: Value) -> Result<bool, String> {
    let (info, parts) = extract_info_parts(&message)?;
    Ok(compute_policy(info, parts)? == "providerContextOnly")
}

/// Port of `isConversationTimelineOnlyMessage` (`packages/shared/src/conversation-message-projection-policy.ts:208`).
pub fn is_conversation_timeline_only_message(message: Value) -> Result<bool, String> {
    let (info, parts) = extract_info_parts(&message)?;
    Ok(compute_policy(info, parts)? == "timelineOnly")
}

/// Port of `isConversationHiddenSyntheticMessage` (`packages/shared/src/conversation-message-projection-policy.ts:212`).
pub fn is_conversation_hidden_synthetic_message(message: Value) -> Result<bool, String> {
    let (info, parts) = extract_info_parts(&message)?;
    Ok(compute_policy(info, parts)? == "hiddenSynthetic")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn classifies_core_projection_policies() {
        assert_eq!(
            get_conversation_message_projection_policy(json!({"info": {"role": "user"}}))
                .expect("ok"),
            "realUserInput"
        );
        assert_eq!(
            get_conversation_message_projection_policy(json!({"info": {"role": "assistant"}}))
                .expect("ok"),
            "visibleAssistant"
        );
        assert_eq!(
            get_conversation_message_projection_policy(json!({
                "info": {
                    "role": "assistant",
                    "semantics": {
                        "kind": "timeline_event",
                        "uiVisibility": "hidden",
                        "providerVisibility": "visible"
                    }
                }
            }))
            .expect("ok"),
            "providerContextOnly"
        );
        assert_eq!(
            get_conversation_message_projection_policy(json!({
                "info": {"role": "user", "summary": null}
            }))
            .expect("ok"),
            "providerContextOnly"
        );
    }

    #[test]
    fn detects_model_only_turn_trigger_and_steer_suppression() {
        let wake = json!({
            "info": {"role": "user", "visibility": "model-only", "source": "background_task"}
        });
        assert_eq!(
            get_conversation_model_only_turn_trigger_source(wake).expect("ok"),
            Some("background_task".to_string())
        );

        let steer = json!({
            "info": {
                "role": "user",
                "visibility": "model-only",
                "source": "task_notification",
                "metadata": {"inputPresentation": "task_notification_steer"}
            }
        });
        assert_eq!(
            get_conversation_model_only_turn_trigger_source(steer).expect("ok"),
            None
        );

        let legacy = json!({
            "info": {"role": "user", "synthetic": true},
            "parts": [{"type": "text", "text": "  <task-notification>done"}]
        });
        assert_eq!(
            get_conversation_model_only_turn_trigger_source(legacy).expect("ok"),
            Some("background_task".to_string())
        );
    }
}
