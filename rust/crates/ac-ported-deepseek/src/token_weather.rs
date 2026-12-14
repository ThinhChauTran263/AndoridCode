//! Pure-Rust port of DeepSeek Harness `token-weather.mjs`
//! (forecast bands, 8-level sparkline, short formatter, and trend delta).

#![forbid(unsafe_code)]

use crate::js;
use serde_json::{Value, json};

const HISTORY_CAP: usize = 12;
const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn read_num(obj: &Value, key: &str) -> Result<f64, String> {
    if is_nullish(obj) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    let Some(v) = obj.get(key) else {
        return Ok(f64::NAN);
    };
    if let Some(x) = js::as_number(v) {
        return Ok(x);
    }
    Ok(match v {
        Value::Null => 0.0,
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        _ => f64::NAN,
    })
}

fn to_fixed_1_num(x: f64) -> f64 {
    if !x.is_finite() || x.abs() >= 1e21 {
        return x;
    }
    let scaled = x * 10.0;
    let rounded = if scaled >= 0.0 {
        (scaled + 0.5).floor()
    } else {
        -(((-scaled) + 0.5).floor())
    };
    let res = rounded / 10.0;
    if res == 0.0 { 0.0 } else { res }
}

pub fn forecast_band(percent: f64) -> Result<Value, String> {
    let (icon, word, color) = if percent < 25.0 {
        ("☀", "Clear", "yellow")
    } else if percent < 50.0 {
        ("☁", "Cloudy", "cyan")
    } else if percent < 75.0 {
        ("☂", "Showers", "blue")
    } else if percent < 90.0 {
        ("☇", "Storm", "magenta")
    } else {
        ("↯", "Compact soon", "red")
    };
    Ok(json!({ "icon": icon, "word": word, "color": color }))
}

pub fn short_tokens(n: f64) -> Result<String, String> {
    if n >= 1_000_000.0 {
        Ok(format!(
            "{}M",
            js::number_to_string(to_fixed_1_num(n / 1_000_000.0))
        ))
    } else if n >= 1_000.0 {
        Ok(format!(
            "{}k",
            js::number_to_string(to_fixed_1_num(n / 1_000.0))
        ))
    } else {
        Ok(js::number_to_string(n))
    }
}

pub fn sparkline(history: Vec<Value>) -> Result<String, String> {
    let mut vals = Vec::with_capacity(history.len());
    let mut top = 1.0_f64;
    for r in &history {
        let t = read_num(r, "tokens")?;
        vals.push(t);
        if t.is_nan() || top.is_nan() {
            top = f64::NAN;
        } else if t > top {
            top = t;
        }
    }
    let mut out = String::with_capacity(vals.len() * 3);
    for t in vals {
        let idx = ((t / top) * 7.0).floor();
        if idx.is_finite() && (0.0..8.0).contains(&idx) {
            out.push(BARS[idx as usize]);
        }
    }
    Ok(out)
}

pub fn trend(history: Vec<Value>) -> Result<String, String> {
    if history.len() < 2 {
        return Err(
            "TypeError: Cannot read properties of undefined (reading 'tokens')".to_string(),
        );
    }
    let last = read_num(&history[history.len() - 1], "tokens")?;
    let prev = read_num(&history[history.len() - 2], "tokens")?;
    let delta = last - prev;
    if delta == 0.0 {
        Ok("  steady".to_string())
    } else if delta > 0.0 {
        Ok(format!("  ▲ +{} last turn", short_tokens(delta)?))
    } else {
        Ok(format!("  ▼ {} last turn", short_tokens(-delta)?))
    }
}

fn spread_history(history: Value) -> Result<Vec<Value>, String> {
    match history {
        Value::Array(arr) => Ok(arr),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        _ => Err("TypeError: history is not iterable".to_string()),
    }
}

fn js_str_val(v: Option<&Value>) -> String {
    let Some(v) = v else {
        return "undefined".to_string();
    };
    if js::is_undefined(v) {
        return "undefined".to_string();
    }
    if let Some(x) = js::as_number(v) {
        return js::number_to_string(x);
    }
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        _ => "[object Object]".to_string(),
    }
}

fn short_val(v: Option<&Value>, n: f64) -> Result<String, String> {
    if n >= 1_000.0 {
        short_tokens(n)
    } else {
        Ok(js_str_val(v))
    }
}

pub fn append_reading(
    history: Value,
    tokens: f64,
    window: f64,
    percent: Option<f64>,
) -> Result<Vec<Value>, String> {
    let mut history = spread_history(history)?;
    if window == 0.0 || window.is_nan() {
        return Ok(history);
    }
    let pct = percent.unwrap_or_else(|| js::math_round((tokens / window) * 100.0));
    history.push(json!({
        "tokens": js::number(tokens),
        "window": js::number(window),
        "percent": js::number(pct),
    }));
    if history.len() > HISTORY_CAP {
        let drop_n = history.len() - HISTORY_CAP;
        history.drain(..drop_n);
    }
    Ok(history)
}

pub fn format_weather_band(history: Value, columns: f64) -> Result<Option<Value>, String> {
    let history = spread_history(history)?;
    if history.is_empty() {
        return Ok(None);
    }
    let now = &history[history.len() - 1];
    let pct = read_num(now, "percent")?;
    let tokens = read_num(now, "tokens")?;
    let window = read_num(now, "window")?;
    let f = forecast_band(pct)?;
    let icon = f["icon"].as_str().unwrap_or("");
    let word = f["word"].as_str().unwrap_or("");
    let color = f["color"].as_str().unwrap_or("");
    let wide = columns >= 60.0;
    let spark = if wide {
        Some(sparkline(history.clone())?)
    } else {
        None
    };
    let tr = if wide && history.len() > 1 {
        Some(trend(history.clone())?)
    } else {
        None
    };
    let pct_str = js_str_val(now.get("percent"));
    let tok_str = short_val(now.get("tokens"), tokens)?;
    let win_str = short_val(now.get("window"), window)?;
    Ok(Some(json!({
        "icon": icon,
        "word": word,
        "color": color,
        "headline": format!("{icon}  {word}"),
        "percentLabel": format!("  {pct_str}% of context"),
        "usageLabel": format!("  {tok_str} / {win_str}"),
        "sparkline": spark,
        "trend": tr,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_forecast_sparkline_and_trend() {
        assert_eq!(
            forecast_band(10.0),
            Ok(json!({"icon":"☀","word":"Clear","color":"yellow"}))
        );
        assert_eq!(
            forecast_band(95.0),
            Ok(json!({"icon":"↯","word":"Compact soon","color":"red"}))
        );
        assert_eq!(short_tokens(1_540_000.0), Ok("1.5M".into()));
        assert_eq!(short_tokens(12_500.0), Ok("12.5k".into()));
        assert_eq!(
            sparkline(vec![
                json!({"tokens":0}),
                json!({"tokens":500}),
                json!({"tokens":1000})
            ]),
            Ok("▁▄█".into())
        );
        assert_eq!(
            trend(vec![json!({"tokens":1000}), json!({"tokens":3000})]),
            Ok("  ▲ +2k last turn".into())
        );
    }
}
