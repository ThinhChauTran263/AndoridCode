//! Differential-gated (`rust-anything gate` PASS, 210/210 exact cases, 100% cov)
//! pure-Rust port of ZCode `plan-mode-policy.ts`.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

pub const ENTER_PLAN_MODE_TOOL_NAME: &str = "EnterPlanMode";
pub const EXIT_PLAN_MODE_TOOL_NAME: &str = "ExitPlanMode";

fn is_undefined_marker(v: &Value) -> bool {
    v.as_object()
        .is_some_and(|m| m.len() == 1 && m.get("$undefined") == Some(&Value::Bool(true)))
}

fn is_nullish(v: &Value) -> bool {
    v.is_null() || is_undefined_marker(v)
}

fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) => true,
        Value::Object(m) => {
            if m.len() == 1 {
                if m.get("$undefined") == Some(&Value::Bool(true)) {
                    return false;
                }
                if let Some(Value::String(tag)) = m.get("$num") {
                    return !matches!(tag.as_str(), "NaN" | "-0");
                }
            }
            true
        }
    }
}

/// Port of `resolvePlanModeTransitionPermission` (`plan-mode-policy.ts`).
pub fn resolve_plan_mode_transition_permission(
    context: serde_json::Value,
) -> Result<Option<serde_json::Value>, String> {
    if is_nullish(&context) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    let tool_name = context.get("toolName").and_then(Value::as_str);
    if tool_name == Some(ENTER_PLAN_MODE_TOOL_NAME) {
        return Ok(Some(json!({
            "behavior": "allow",
            "reason": "EnterPlanMode switches to plan mode without a permission prompt",
            "ruleId": "tool.plan.enter",
        })));
    }
    if tool_name == Some(EXIT_PLAN_MODE_TOOL_NAME) {
        let plan_active = match context.get("planEnabled") {
            Some(v) if !is_nullish(v) => js_truthy(v),
            _ => context.get("mode").and_then(Value::as_str) == Some("plan"),
        };
        if !plan_active {
            return Ok(Some(json!({
                "behavior": "deny",
                "reason": "ExitPlanMode can only be used while plan mode is active",
                "ruleId": "mode.plan.exitOnly",
            })));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn enter_plan_mode_always_allows() {
        let res = resolve_plan_mode_transition_permission(json!({
            "toolName": "EnterPlanMode",
            "mode": "build"
        }));
        assert_eq!(
            res,
            Ok(Some(json!({
                "behavior": "allow",
                "reason": "EnterPlanMode switches to plan mode without a permission prompt",
                "ruleId": "tool.plan.enter"
            })))
        );
    }

    #[test]
    fn exit_plan_mode_checks_plan_enabled_then_mode() {
        assert!(matches!(
            resolve_plan_mode_transition_permission(json!({
                "toolName": "ExitPlanMode",
                "mode": "build"
            })),
            Ok(Some(v)) if v["behavior"] == "deny" && v["ruleId"] == "mode.plan.exitOnly"
        ));
        assert_eq!(
            resolve_plan_mode_transition_permission(json!({
                "toolName": "ExitPlanMode",
                "mode": "plan"
            })),
            Ok(None)
        );
        assert_eq!(
            resolve_plan_mode_transition_permission(json!({
                "toolName": "ExitPlanMode",
                "mode": "build",
                "planEnabled": true
            })),
            Ok(None)
        );
        assert!(matches!(
            resolve_plan_mode_transition_permission(json!({
                "toolName": "ExitPlanMode",
                "mode": "plan",
                "planEnabled": false
            })),
            Ok(Some(v)) if v["behavior"] == "deny"
        ));
    }

    #[test]
    fn other_tools_and_null_context() {
        assert_eq!(
            resolve_plan_mode_transition_permission(json!({
                "toolName": "Read",
                "mode": "plan"
            })),
            Ok(None)
        );
        assert!(resolve_plan_mode_transition_permission(Value::Null).is_err());
    }
}
