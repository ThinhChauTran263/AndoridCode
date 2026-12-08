//! 1:1 port of ZCode's Restricted CEL (`packages/model-option-map`) + RFC 7396 JSON Merge Patch.

use std::collections::HashMap;

use serde_json::{Map, Value};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CelError {
    #[error("tokenize error at pos {pos}: {msg}")]
    Tokenize { pos: usize, msg: String },
    #[error("parse error: {0}")]
    Parse(String),
    #[error("eval error: {0}")]
    Eval(String),
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Ident(String),
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    LParen,
    RParen,
    Colon,
    Comma,
    Question,
    Bang,
    EqEq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    AndAnd,
    OrOr,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
}

fn tokenize(input: &str) -> Result<Vec<Token>, CelError> {
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    let mut out = Vec::new();

    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '{' => {
                out.push(Token::LBrace);
                i += 1;
            }
            '}' => {
                out.push(Token::RBrace);
                i += 1;
            }
            '[' => {
                out.push(Token::LBracket);
                i += 1;
            }
            ']' => {
                out.push(Token::RBracket);
                i += 1;
            }
            '(' => {
                out.push(Token::LParen);
                i += 1;
            }
            ')' => {
                out.push(Token::RParen);
                i += 1;
            }
            ':' => {
                out.push(Token::Colon);
                i += 1;
            }
            ',' => {
                out.push(Token::Comma);
                i += 1;
            }
            '?' => {
                out.push(Token::Question);
                i += 1;
            }
            '+' => {
                out.push(Token::Plus);
                i += 1;
            }
            '-' => {
                out.push(Token::Minus);
                i += 1;
            }
            '*' => {
                out.push(Token::Star);
                i += 1;
            }
            '/' => {
                out.push(Token::Slash);
                i += 1;
            }
            '%' => {
                out.push(Token::Percent);
                i += 1;
            }
            '!' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    out.push(Token::NotEq);
                    i += 2;
                } else {
                    out.push(Token::Bang);
                    i += 1;
                }
            }
            '=' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    out.push(Token::EqEq);
                    i += 2;
                } else {
                    return Err(CelError::Tokenize {
                        pos: i,
                        msg: "expected '=='".into(),
                    });
                }
            }
            '<' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    out.push(Token::LtEq);
                    i += 2;
                } else {
                    out.push(Token::Lt);
                    i += 1;
                }
            }
            '>' => {
                if i + 1 < chars.len() && chars[i + 1] == '=' {
                    out.push(Token::GtEq);
                    i += 2;
                } else {
                    out.push(Token::Gt);
                    i += 1;
                }
            }
            '&' if i + 1 < chars.len() && chars[i + 1] == '&' => {
                out.push(Token::AndAnd);
                i += 2;
            }
            '|' if i + 1 < chars.len() && chars[i + 1] == '|' => {
                out.push(Token::OrOr);
                i += 2;
            }
            '"' | '\'' => {
                let quote = c;
                i += 1;
                let mut s = String::new();
                while i < chars.len() && chars[i] != quote {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 1;
                        match chars[i] {
                            'n' => s.push('\n'),
                            'r' => s.push('\r'),
                            't' => s.push('\t'),
                            '\\' => s.push('\\'),
                            '\'' => s.push('\''),
                            '"' => s.push('"'),
                            other => s.push(other),
                        }
                    } else {
                        s.push(chars[i]);
                    }
                    i += 1;
                }
                if i >= chars.len() {
                    return Err(CelError::Tokenize {
                        pos: i,
                        msg: "unterminated string literal".into(),
                    });
                }
                i += 1;
                out.push(Token::Str(s));
            }
            d if d.is_ascii_digit() => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let raw: String = chars[start..i].iter().collect();
                let n = raw.parse::<f64>().map_err(|_| CelError::Tokenize {
                    pos: start,
                    msg: format!("invalid number '{raw}'"),
                })?;
                out.push(Token::Num(n));
            }
            a if a.is_ascii_alphabetic() || a == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                match word.as_str() {
                    "true" => out.push(Token::Bool(true)),
                    "false" => out.push(Token::Bool(false)),
                    "null" => out.push(Token::Null),
                    _ => out.push(Token::Ident(word)),
                }
            }
            other => {
                return Err(CelError::Tokenize {
                    pos: i,
                    msg: format!("unexpected char '{other}'"),
                });
            }
        }
    }

    Ok(out)
}

#[derive(Debug, Clone)]
enum Expr {
    Lit(Value),
    Var(String),
    List(Vec<Expr>),
    Obj(Vec<(String, Expr)>),
    UnaryNot(Box<Expr>),
    UnaryNeg(Box<Expr>),
    Binary(Box<Expr>, BinOp, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy)]
enum BinOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&'a Token> {
        let t = self.tokens.get(self.pos);
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn expect(&mut self, expected: &Token) -> Result<(), CelError> {
        match self.next() {
            Some(t) if t == expected => Ok(()),
            other => Err(CelError::Parse(format!(
                "expected {expected:?}, got {other:?}"
            ))),
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, CelError> {
        self.parse_ternary()
    }

    fn parse_ternary(&mut self) -> Result<Expr, CelError> {
        let cond = self.parse_or()?;
        if self.peek() == Some(&Token::Question) {
            self.next();
            let then_e = self.parse_expr()?;
            self.expect(&Token::Colon)?;
            let else_e = self.parse_expr()?;
            return Ok(Expr::Ternary(
                Box::new(cond),
                Box::new(then_e),
                Box::new(else_e),
            ));
        }
        Ok(cond)
    }

    fn parse_or(&mut self) -> Result<Expr, CelError> {
        let mut left = self.parse_and()?;
        while self.peek() == Some(&Token::OrOr) {
            self.next();
            let right = self.parse_and()?;
            left = Expr::Binary(Box::new(left), BinOp::Or, Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, CelError> {
        let mut left = self.parse_eq()?;
        while self.peek() == Some(&Token::AndAnd) {
            self.next();
            let right = self.parse_eq()?;
            left = Expr::Binary(Box::new(left), BinOp::And, Box::new(right));
        }
        Ok(left)
    }

    fn parse_eq(&mut self) -> Result<Expr, CelError> {
        let mut left = self.parse_rel()?;
        loop {
            let op = match self.peek() {
                Some(Token::EqEq) => BinOp::Eq,
                Some(Token::NotEq) => BinOp::Ne,
                _ => break,
            };
            self.next();
            let right = self.parse_rel()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn parse_rel(&mut self) -> Result<Expr, CelError> {
        let mut left = self.parse_add()?;
        loop {
            let op = match self.peek() {
                Some(Token::Lt) => BinOp::Lt,
                Some(Token::LtEq) => BinOp::Le,
                Some(Token::Gt) => BinOp::Gt,
                Some(Token::GtEq) => BinOp::Ge,
                _ => break,
            };
            self.next();
            let right = self.parse_add()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<Expr, CelError> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinOp::Add,
                Some(Token::Minus) => BinOp::Sub,
                _ => break,
            };
            self.next();
            let right = self.parse_mul()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, CelError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinOp::Mul,
                Some(Token::Slash) => BinOp::Div,
                Some(Token::Percent) => BinOp::Mod,
                _ => break,
            };
            self.next();
            let right = self.parse_unary()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, CelError> {
        match self.peek() {
            Some(Token::Bang) => {
                self.next();
                Ok(Expr::UnaryNot(Box::new(self.parse_unary()?)))
            }
            Some(Token::Minus) => {
                self.next();
                Ok(Expr::UnaryNeg(Box::new(self.parse_unary()?)))
            }
            Some(Token::Plus) => {
                self.next();
                self.parse_unary()
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<Expr, CelError> {
        match self.next().cloned() {
            Some(Token::Str(s)) => Ok(Expr::Lit(Value::String(s))),
            Some(Token::Bool(b)) => Ok(Expr::Lit(Value::Bool(b))),
            Some(Token::Null) => Ok(Expr::Lit(Value::Null)),
            Some(Token::Num(n)) => {
                let v = if n.fract() == 0.0 && n >= (i64::MIN as f64) && n <= (i64::MAX as f64) {
                    Value::Number((n as i64).into())
                } else {
                    serde_json::Number::from_f64(n)
                        .map(Value::Number)
                        .ok_or_else(|| CelError::Parse("non-finite float".into()))?
                };
                Ok(Expr::Lit(v))
            }
            Some(Token::Ident(name)) => Ok(Expr::Var(name)),
            Some(Token::LParen) => {
                let e = self.parse_expr()?;
                self.expect(&Token::RParen)?;
                Ok(e)
            }
            Some(Token::LBracket) => {
                let mut items = Vec::new();
                while self.peek() != Some(&Token::RBracket) {
                    items.push(self.parse_expr()?);
                    if self.peek() == Some(&Token::Comma) {
                        self.next();
                    } else {
                        break;
                    }
                }
                self.expect(&Token::RBracket)?;
                Ok(Expr::List(items))
            }
            Some(Token::LBrace) => {
                let mut fields = Vec::new();
                while self.peek() != Some(&Token::RBrace) {
                    let key = match self.next().cloned() {
                        Some(Token::Str(s)) | Some(Token::Ident(s)) => s,
                        other => {
                            return Err(CelError::Parse(format!(
                                "expected object key, got {other:?}"
                            )))
                        }
                    };
                    self.expect(&Token::Colon)?;
                    let val = self.parse_expr()?;
                    fields.push((key, val));
                    if self.peek() == Some(&Token::Comma) {
                        self.next();
                    } else {
                        break;
                    }
                }
                self.expect(&Token::RBrace)?;
                Ok(Expr::Obj(fields))
            }
            other => Err(CelError::Parse(format!("unexpected token {other:?}"))),
        }
    }
}

fn eval_expr(expr: &Expr, vars: &HashMap<String, Value>) -> Result<Value, CelError> {
    match expr {
        Expr::Lit(v) => Ok(v.clone()),
        Expr::Var(name) => vars
            .get(name)
            .cloned()
            .ok_or_else(|| CelError::Eval(format!("unknown variable '{name}'"))),
        Expr::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for it in items {
                out.push(eval_expr(it, vars)?);
            }
            Ok(Value::Array(out))
        }
        Expr::Obj(fields) => {
            let mut map = Map::with_capacity(fields.len());
            for (k, v) in fields {
                map.insert(k.clone(), eval_expr(v, vars)?);
            }
            Ok(Value::Object(map))
        }
        Expr::UnaryNot(inner) => {
            let v = eval_expr(inner, vars)?;
            Ok(Value::Bool(!as_bool(&v)?))
        }
        Expr::UnaryNeg(inner) => {
            let n = as_f64(&eval_expr(inner, vars)?)?;
            num_to_value(-n)
        }
        Expr::Ternary(cond, then_e, else_e) => {
            if as_bool(&eval_expr(cond, vars)?)? {
                eval_expr(then_e, vars)
            } else {
                eval_expr(else_e, vars)
            }
        }
        Expr::Binary(l, op, r) => match op {
            BinOp::Or => {
                if as_bool(&eval_expr(l, vars)?)? {
                    Ok(Value::Bool(true))
                } else {
                    Ok(Value::Bool(as_bool(&eval_expr(r, vars)?)?))
                }
            }
            BinOp::And => {
                if !as_bool(&eval_expr(l, vars)?)? {
                    Ok(Value::Bool(false))
                } else {
                    Ok(Value::Bool(as_bool(&eval_expr(r, vars)?)?))
                }
            }
            BinOp::Eq => Ok(Value::Bool(eval_expr(l, vars)? == eval_expr(r, vars)?)),
            BinOp::Ne => Ok(Value::Bool(eval_expr(l, vars)? != eval_expr(r, vars)?)),
            BinOp::Lt => Ok(Value::Bool(
                as_f64(&eval_expr(l, vars)?)? < as_f64(&eval_expr(r, vars)?)?,
            )),
            BinOp::Le => Ok(Value::Bool(
                as_f64(&eval_expr(l, vars)?)? <= as_f64(&eval_expr(r, vars)?)?,
            )),
            BinOp::Gt => Ok(Value::Bool(
                as_f64(&eval_expr(l, vars)?)? > as_f64(&eval_expr(r, vars)?)?,
            )),
            BinOp::Ge => Ok(Value::Bool(
                as_f64(&eval_expr(l, vars)?)? >= as_f64(&eval_expr(r, vars)?)?,
            )),
            BinOp::Add => {
                let lv = eval_expr(l, vars)?;
                let rv = eval_expr(r, vars)?;
                if let (Value::String(a), Value::String(b)) = (&lv, &rv) {
                    Ok(Value::String(format!("{a}{b}")))
                } else {
                    num_to_value(as_f64(&lv)? + as_f64(&rv)?)
                }
            }
            BinOp::Sub => num_to_value(as_f64(&eval_expr(l, vars)?)? - as_f64(&eval_expr(r, vars)?)?),
            BinOp::Mul => num_to_value(as_f64(&eval_expr(l, vars)?)? * as_f64(&eval_expr(r, vars)?)?),
            BinOp::Div => {
                let denom = as_f64(&eval_expr(r, vars)?)?;
                if denom == 0.0 {
                    return Err(CelError::Eval("division by zero".into()));
                }
                num_to_value(as_f64(&eval_expr(l, vars)?)? / denom)
            }
            BinOp::Mod => {
                let denom = as_f64(&eval_expr(r, vars)?)?;
                if denom == 0.0 {
                    return Err(CelError::Eval("modulo by zero".into()));
                }
                num_to_value(as_f64(&eval_expr(l, vars)?)? % denom)
            }
        },
    }
}

fn as_bool(v: &Value) -> Result<bool, CelError> {
    v.as_bool()
        .ok_or_else(|| CelError::Eval(format!("expected bool, got {v}")))
}

fn as_f64(v: &Value) -> Result<f64, CelError> {
    v.as_f64()
        .ok_or_else(|| CelError::Eval(format!("expected number, got {v}")))
}

fn num_to_value(n: f64) -> Result<Value, CelError> {
    if n.fract() == 0.0 && n >= (i64::MIN as f64) && n <= (i64::MAX as f64) {
        Ok(Value::Number((n as i64).into()))
    } else {
        serde_json::Number::from_f64(n)
            .map(Value::Number)
            .ok_or_else(|| CelError::Eval("non-finite numeric result".into()))
    }
}

/// Evaluates a ZCode Restricted CEL option map expression (e.g. `{'max_tokens': maxOutputTokens}`).
pub fn evaluate_option_map(expr_src: &str, vars: &HashMap<String, Value>) -> Result<Value, CelError> {
    let trimmed = expr_src.trim();
    if trimmed.is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    let tokens = tokenize(trimmed)?;
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
    };
    let ast = parser.parse_expr()?;
    if parser.pos != tokens.len() {
        return Err(CelError::Parse(format!(
            "trailing tokens at index {}",
            parser.pos
        )));
    }
    eval_expr(&ast, vars)
}

/// RFC 7396 JSON Merge Patch (`packages/model-option-map/src/merge-patch.ts`).
pub fn json_merge_patch(target: &mut Value, patch: &Value) {
    if let Value::Object(patch_map) = patch {
        if !target.is_object() {
            *target = Value::Object(Map::new());
        }
        if let Value::Object(target_map) = target {
            for (k, v) in patch_map {
                if v.is_null() {
                    target_map.remove(k);
                } else {
                    let entry = target_map.entry(k.clone()).or_insert(Value::Null);
                    json_merge_patch(entry, v);
                }
            }
        }
    } else {
        *target = patch.clone();
    }
}
