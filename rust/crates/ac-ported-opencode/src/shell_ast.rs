//! Pure-Rust port of OpenCode portable shell scanner, parser, and permission classifier
//! (`shell/scan.ts`, `shell/parse.ts`, `shell/permissions.ts`, `shell/select.ts`).

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use fancy_regex::Regex;
use serde_json::{Map, Value};

use crate::js;

const MAX_INPUT_LENGTH: usize = 64 * 1024;
const MAX_SUBSTITUTION_DEPTH: usize = 32;
const INITIAL_BUDGET: i64 = (MAX_INPUT_LENGTH * MAX_SUBSTITUTION_DEPTH) as i64;

const JS_WS_CLASS: &str = r"[ \t\n\r\x0B\x0C\u{00A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]";
const JS_NON_NL_WS_CLASS: &str = r"[ \t\x0B\x0C\u{00A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]";

fn is_js_ws(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | ' '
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

fn re_once(cell: &'static OnceLock<Option<Regex>>, pat: &str) -> Option<&'static Regex> {
    cell.get_or_init(|| Regex::new(pat).ok()).as_ref()
}

fn re_is_match(re: Option<&Regex>, text: &str) -> bool {
    re.is_some_and(|r| r.is_match(text).unwrap_or(false))
}

#[derive(Debug, Clone)]
struct JsText<'a> {
    raw: &'a str,
    units: Vec<u16>,
    u16_to_byte: Vec<Option<usize>>,
    byte_to_u16: Vec<usize>,
}

impl<'a> JsText<'a> {
    fn new(raw: &'a str) -> Self {
        let mut units = Vec::with_capacity(raw.len());
        let mut u16_to_byte = Vec::with_capacity(raw.len() + 1);
        let mut byte_to_u16 = vec![0usize; raw.len() + 1];
        for (byte_idx, ch) in raw.char_indices() {
            let u16_idx = units.len();
            let mut buf = [0u16; 2];
            let enc = ch.encode_utf16(&mut buf);
            for (k, &u) in enc.iter().enumerate() {
                units.push(u);
                u16_to_byte.push(if k == 0 { Some(byte_idx) } else { None });
            }
            for slot in &mut byte_to_u16[byte_idx..byte_idx + ch.len_utf8()] {
                *slot = u16_idx;
            }
        }
        u16_to_byte.push(Some(raw.len()));
        byte_to_u16[raw.len()] = units.len();
        Self {
            raw,
            units,
            u16_to_byte,
            byte_to_u16,
        }
    }

    fn len(&self) -> usize {
        self.units.len()
    }

    fn char_at(&self, u16_idx: usize) -> Option<char> {
        let b = (*self.u16_to_byte.get(u16_idx)?)?;
        self.raw[b..].chars().next()
    }

    fn byte_at(&self, u16_idx: usize) -> Option<usize> {
        *self.u16_to_byte.get(u16_idx)?
    }

    fn slice(&self, start: usize, end: usize) -> String {
        let s = start.min(self.units.len());
        let e = end.min(self.units.len());
        if s >= e {
            return String::new();
        }
        if let (Some(bs), Some(be)) = (self.byte_at(s), self.byte_at(e)) {
            return self.raw[bs..be].to_owned();
        }
        String::from_utf16_lossy(&self.units[s..e])
    }

    fn tail(&self, start: usize) -> &'a str {
        match self.byte_at(start) {
            Some(b) => &self.raw[b..],
            None => "",
        }
    }

    fn starts_with(&self, u16_idx: usize, pat: &str) -> bool {
        self.byte_at(u16_idx)
            .is_some_and(|b| self.raw[b..].starts_with(pat))
    }

    fn index_of(&self, pat: &str, from: usize) -> Option<usize> {
        let mut idx = from.min(self.units.len());
        while idx < self.units.len() && self.byte_at(idx).is_none() {
            idx += 1;
        }
        let b = self.byte_at(idx)?;
        self.raw[b..].find(pat).map(|rel| self.byte_to_u16[b + rel])
    }

    fn test_at(&self, re: Option<&Regex>, u16_idx: usize) -> Option<usize> {
        let b = self.byte_at(u16_idx)?;
        let r = re?;
        let m = r.find(&self.raw[b..]).ok().flatten()?;
        if m.start() != 0 {
            return None;
        }
        Some(self.byte_to_u16[b + m.end()])
    }

    fn match_at(&self, re: Option<&Regex>, u16_idx: usize) -> Option<(String, usize)> {
        let b = self.byte_at(u16_idx)?;
        let r = re?;
        let m = r.find(&self.raw[b..]).ok().flatten()?;
        if m.start() != 0 {
            return None;
        }
        Some((m.as_str().to_owned(), self.byte_to_u16[b + m.end()]))
    }

    fn captures_at(
        &self,
        re: Option<&Regex>,
        u16_idx: usize,
    ) -> Option<(Vec<Option<String>>, usize)> {
        let b = self.byte_at(u16_idx)?;
        let r = re?;
        let caps = r.captures(&self.raw[b..]).ok().flatten()?;
        let whole = caps.get(0)?;
        if whole.start() != 0 {
            return None;
        }
        let groups: Vec<Option<String>> = (0..caps.len())
            .map(|i| caps.get(i).map(|m| m.as_str().to_owned()))
            .collect();
        Some((groups, self.byte_to_u16[b + whole.end()]))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dialect {
    Bash,
    Zsh,
    Posix,
}

impl Dialect {
    fn from_opt(opt: Option<&str>) -> Self {
        match opt {
            Some("bash") => Self::Bash,
            Some("zsh") => Self::Zsh,
            _ => Self::Posix,
        }
    }
}

#[derive(Debug, Clone)]
struct Command {
    resource: String,
    words: Vec<String>,
    raw_words: Vec<String>,
    word_ends: Option<Vec<usize>>,
    statement_head: bool,
    declaration: bool,
    redirect_word_count: Option<usize>,
    redirect_prefix_end: Option<usize>,
}

impl Command {
    fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("resource".to_owned(), Value::String(self.resource.clone()));
        map.insert(
            "words".to_owned(),
            Value::Array(self.words.iter().cloned().map(Value::String).collect()),
        );
        map.insert(
            "rawWords".to_owned(),
            Value::Array(self.raw_words.iter().cloned().map(Value::String).collect()),
        );
        if let Some(ends) = &self.word_ends {
            map.insert(
                "wordEnds".to_owned(),
                Value::Array(ends.iter().map(|&n| Value::from(n as u64)).collect()),
            );
        }
        if self.statement_head {
            map.insert("statementHead".to_owned(), Value::Bool(true));
        }
        if self.declaration {
            map.insert("declaration".to_owned(), Value::Bool(true));
        }
        if let Some(cnt) = self.redirect_word_count {
            map.insert("redirectWordCount".to_owned(), Value::from(cnt as u64));
        }
        if let Some(end) = self.redirect_prefix_end {
            map.insert("redirectPrefixEnd".to_owned(), Value::from(end as u64));
        }
        Value::Object(map)
    }
}

enum ScanResult {
    Scanned(Vec<Command>),
    Opaque(&'static str),
}

impl ScanResult {
    fn to_value(&self) -> Value {
        let mut map = Map::new();
        match self {
            Self::Scanned(cmds) => {
                map.insert("kind".to_owned(), Value::String("scanned".to_owned()));
                map.insert(
                    "commands".to_owned(),
                    Value::Array(cmds.iter().map(Command::to_value).collect()),
                );
            }
            Self::Opaque(reason) => {
                map.insert("kind".to_owned(), Value::String("opaque".to_owned()));
                map.insert("reason".to_owned(), Value::String((*reason).to_owned()));
            }
        }
        Value::Object(map)
    }
}

enum BashResult {
    Scanned { commands: Vec<Command>, end: usize },
    Opaque(&'static str),
}

const BASH_REDIRECTS: &[&str] = &[
    "&>>", "&>", "<<<", "<<-", "<<", "<>", "<&", ">&", ">|", ">>", ">", "<",
];
const BASH_LIST_OPERATORS: &[&str] = &["&&", "||", "|&"];
const ZSH_LIST_OPERATORS: &[&str] = &["&&", "||", "|&", "&!", "&|"];
const BASH_CASE_OPERATORS: &[&str] = &[";;&", ";;", ";&", ";|", "&&", "||", "|&"];
const ZSH_CASE_OPERATORS: &[&str] = &[";;&", ";;", ";&", ";|", "&&", "||", "|&", "&!", "&|"];

fn is_bash_binding_builtin(s: &str) -> bool {
    matches!(
        s,
        "declare"
            | "typeset"
            | "local"
            | "export"
            | "readonly"
            | "private"
            | "unset"
            | "read"
            | "getln"
            | "vared"
            | "getopts"
            | "mapfile"
            | "readarray"
            | "compgen"
            | "zparseopts"
            | "zregexparse"
            | "zformat"
            | "zstyle"
            | "zstat"
            | "stat"
    )
}

fn is_bash_arith_cmp(s: &str) -> bool {
    matches!(s, "-eq" | "-ne" | "-lt" | "-le" | "-gt" | "-ge")
}

fn is_bash_assignment_decl(s: &str) -> bool {
    matches!(s, "declare" | "typeset" | "export" | "readonly" | "local")
}

fn is_bash_decl(s: &str) -> bool {
    is_bash_assignment_decl(s) || matches!(s, "unset" | "unsetenv")
}

fn is_bash_precommand(s: &str) -> bool {
    matches!(s, "builtin" | "command" | "time" | "coproc" | "!")
}

fn is_zsh_precommand(s: &str) -> bool {
    matches!(s, "noglob" | "nocorrect" | "exec" | "-")
}

fn is_zsh_arith_builtin(s: &str) -> bool {
    matches!(
        s,
        "integer" | "float" | "exit" | "return" | "shift" | "break" | "continue" | "bye" | "logout"
    )
}

fn is_bash_non_func_keyword(s: &str) -> bool {
    matches!(
        s,
        "if" | "for"
            | "select"
            | "case"
            | "then"
            | "elif"
            | "else"
            | "fi"
            | "do"
            | "done"
            | "in"
            | "esac"
    )
}

fn re_bash_expansion() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\$(?:\\.|\\\n)*[({]|`")
}
fn re_bash_escape() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\\(?:x[0-9a-fA-F]{1,2}|[0-7]{1,3}|u[0-9a-fA-F]{1,4}|U[0-9a-fA-F]{1,8})",
    )
}
fn re_token() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\A[A-Za-z_][A-Za-z0-9_]*(?=(?:\\\n)*(?:[ \t\n;|&()<>]|\z))",
    )
}
fn re_brace_close_ahead() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A(?:\\\n)*(?:[ \t\n;&|()<>]|\z)")
}
fn re_space_cont_ahead() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A(?:\\\n)*[ \t\n]")
}
fn re_negation_ahead() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A(?:\\\n)*[ \t\n(]")
}
fn re_coproc_ahead() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\Acoproc(?:[ \t]|\\\n)+(?:--(?:[ \t]|\\\n)+)?(?:[A-Za-z_][A-Za-z0-9_]*(?:[ \t]|\\\n)+)?(?=(?:!(?:[ \t]|\\\n)*)*(?:[{(]|\[\[(?:\\\n)*[ \t\n]|(?:if|while|until|for|select|case|repeat)(?![A-Za-z0-9_])))",
    )
}
fn re_time_ahead() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\Atime(?:[ \t]|\\\n)+(?:-p(?:[ \t]|\\\n)+)?(?:--(?:[ \t]|\\\n)+)?(?=(?:!(?:[ \t]|\\\n)*)*(?:[{(]|\[\[(?:\\\n)*[ \t\n]|(?:if|while|until|for|select|case|repeat)(?![A-Za-z0-9_])))",
    )
}
fn re_function_head() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\A(function[ \t](?:[ \t]|\\\n)*)?([A-Za-z_][A-Za-z0-9_.:+@%-]*)?(?:[ \t]|\\\n)*(\([ \t]*\))?((?:[ \t\n]|\\\n|#[^\n]*\n)*)",
    )
}
fn re_function_body() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\A(?:[{(]|\[\[(?=(?:\\\n)*[ \t\n])|(?:if|while|until|for|select|case|repeat)(?=(?:\\\n)*(?:[ \t\n(]|\z)))",
    )
}
fn re_do_ahead() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\A(?:[ \t\n;]|\\\n|#[^\n]*(?:\n|\z))*(?:do(?=(?:\\\n)*(?:[ \t\n;{(]|\z))|\{(?=(?:\\\n)*[ \t\n]))",
    )
}
fn re_nofork_open() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A\$\{(?:\\\n)*(?:[ \t\n]|\|)")
}
fn re_zsh_safe_flags() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\A\$\{\((?:[@AaBbCcDEfFikLMmNnOopPqStUuVvWwXZz0-]|q[+]|[js]([^({\[<\\])(?:(?!\1)[^)])*\1)*\)",
    )
}
fn re_zsh_quoted_flag_arg() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"[js]([^({\[<\\])(?:(?!\1)[^)])*\1")
}
fn re_zsh_glob_modifier() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A(?:[\^=~#+]|\\\n)*~")
}
fn re_zsh_glob_qualifier() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\A\((?:[/F.@=*rwxAIERWsStUG^MTNDn-]|[oO][nLlamcdN]|[amc][Mwhmsd]?[-+]?[0-9]+|L[kKmMpPgGtT]?[-+]?[0-9]+|[lY][-+]?[0-9]+|\[[-+]?[0-9]+(?:,[-+]?[0-9]+)?\]|,)+\)(?=(?:\\\n)*(?:[ \t\n;&|<>)]|\z))",
    )
}
fn re_zsh_subscript() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\A\$(?:[\^=+~#]|\\\n)*(?:[A-Za-z_](?:[A-Za-z0-9_]|\\\n)*|[@*#?$!0-9-])(?:\\\n)*\[",
    )
}
fn re_line_cont() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A(?:\\\n)*")
}
fn re_param_prefix() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A(?:\\\n)*(?:\([^)]*\))?(?:[!#^=+~]|\\\n)*")
}
fn re_param_name() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\A(?:[A-Za-z_](?:[A-Za-z0-9_]|\\\n)*|[0-9](?:[0-9]|\\\n)*|[@*#?$!-])(?:\\\n)*",
    )
}
fn re_param_prompt() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A@(?:\\\n)*[EP](?:\\\n)*\}")
}

fn bash_ansi_escape(c: char) -> Option<char> {
    match c {
        'a' => Some('\x07'),
        'b' => Some('\x08'),
        'e' | 'E' => Some('\x1b'),
        'f' => Some('\x0c'),
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        'v' => Some('\x0b'),
        '\\' => Some('\\'),
        '\'' => Some('\''),
        '"' => Some('"'),
        '?' => Some('?'),
        _ => None,
    }
}

#[derive(Default)]
struct BashContext {
    remaining: i64,
    dialect: Option<Dialect>,
    bound_dollar: bool,
    bound_open: bool,
    bound_bracket: bool,
    sink_bracket: bool,
    variable_sink: bool,
    eval_sink: bool,
}

impl BashContext {
    fn dialect(&self) -> Dialect {
        self.dialect.unwrap_or(Dialect::Posix)
    }
}

#[derive(Clone)]
struct BashHeredoc {
    delimiter: String,
    dash_delimiter: Option<String>,
    quoted: bool,
    tabs: bool,
    binding: Option<bool>,
    owned: bool,
    // Index into state.commands when this heredoc belongs to an emitted command.
    command_idx: Option<usize>,
    start: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StructKind {
    If,
    While,
    Until,
    For,
    Case,
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StructPhase {
    Header,
    Condition,
    Pattern,
    Body,
    Do,
}

#[derive(Debug, Clone)]
struct BashStructure {
    kind: StructKind,
    phase: StructPhase,
    count: usize,
    saw_else: bool,
    saw_in: bool,
    pattern_started: bool,
    parenthesized: bool,
}

#[derive(Default, Clone)]
struct BashText {
    word: String,
    literal: String,
    output: String,
}

impl BashText {
    fn append(&mut self, value: &str) {
        self.word.push_str(value);
        self.literal.push_str(value);
    }

    fn append_char(&mut self, c: char) {
        self.word.push(c);
        self.literal.push(c);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BashEvaluation {
    Arithmetic,
    Binding,
    Deferred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BashClose {
    Paren,
    Brace,
    Nofork,
}

struct BashState<'a> {
    input: &'a JsText<'a>,
    commands: Vec<Command>,
    nested_commands: Vec<Command>,
    words: Vec<String>,
    raw_words: Vec<String>,
    structures: Vec<BashStructure>,
    word: BashText,
    word_started: bool,
    word_start: usize,
    word_end: usize,
    command_start: Option<usize>,
    redirect_word_count: Option<usize>,
    redirect_prefix_end: Option<usize>,
    ampersand_redirect_words: Option<usize>,
    command_word_index: Option<usize>,
    assignment_word: bool,
    assignment_head_unsafe: bool,
    invalid: Option<&'static str>,
    redirect_target: bool,
    dup_redirect: bool,
    here_string: bool,
    has_redirect: bool,
    has_file_redirect: bool,
    compound_end: bool,
    dangling: bool,
    has_shared_heredocs: bool,
}

impl<'a> BashState<'a> {
    fn new(input: &'a JsText<'a>, start: usize, has_shared_heredocs: bool) -> Self {
        Self {
            input,
            commands: Vec::new(),
            nested_commands: Vec::new(),
            words: Vec::new(),
            raw_words: Vec::new(),
            structures: Vec::new(),
            word: BashText::default(),
            word_started: false,
            word_start: start,
            word_end: start,
            command_start: None,
            redirect_word_count: None,
            redirect_prefix_end: None,
            ampersand_redirect_words: None,
            command_word_index: None,
            assignment_word: false,
            assignment_head_unsafe: false,
            invalid: None,
            redirect_target: false,
            dup_redirect: false,
            here_string: false,
            has_redirect: false,
            has_file_redirect: false,
            compound_end: false,
            dangling: false,
            has_shared_heredocs,
        }
    }

    fn bash_statement(&mut self) {
        if let Some(s) = self.structures.last_mut() {
            s.count += 1;
        }
    }

    fn in_header(&self) -> bool {
        matches!(
            self.structures.last().map(|s| s.phase),
            Some(StructPhase::Header | StructPhase::Pattern | StructPhase::Do)
        )
    }

    fn at_command_start(&self) -> bool {
        self.words.is_empty() && !self.has_redirect && !self.compound_end && !self.in_header()
    }

    fn pending(&self) -> bool {
        self.word_started || !self.words.is_empty() || self.has_redirect || self.compound_end
    }
}

/// Port of `scan` (`shell/scan.ts`).
pub fn scan(input: String, dialect: Option<String>) -> Result<serde_json::Value, String> {
    Ok(scan_impl(&input, Dialect::from_opt(dialect.as_deref())).to_value())
}

fn scan_impl(input: &str, dialect: Dialect) -> ScanResult {
    let text = JsText::new(input);
    if text.len() > MAX_INPUT_LENGTH {
        return ScanResult::Opaque("invalid-structure");
    }
    let mut ctx = BashContext {
        remaining: INITIAL_BUDGET,
        dialect: Some(dialect),
        ..Default::default()
    };
    let mut heredocs = Vec::new();
    match scan_bash(&text, 0, 0, &mut ctx, None, &mut heredocs, false, None) {
        BashResult::Opaque(r) => ScanResult::Opaque(r),
        BashResult::Scanned { commands, .. } => {
            if ctx.bound_dollar
                && ctx.bound_open
                && (ctx.eval_sink || ((ctx.bound_bracket || ctx.sink_bracket) && ctx.variable_sink))
            {
                return ScanResult::Opaque("dynamic-execution");
            }
            ScanResult::Scanned(commands)
        }
    }
}

fn end_bash_list(
    state: &mut BashState<'_>,
    ctx: &mut BashContext,
    heredocs: &mut [BashHeredoc],
    outer: &mut Option<&mut BashText>,
) -> bool {
    if state.pending() {
        finish_bash_command(state, ctx, heredocs, outer, false, true);
    }
    !state.dangling
}

fn close_bash_list(
    state: &mut BashState<'_>,
    ctx: &mut BashContext,
    heredocs: &mut [BashHeredoc],
    outer: &mut Option<&mut BashText>,
    end: usize,
) -> BashResult {
    if !end_bash_list(state, ctx, heredocs, outer) {
        return BashResult::Opaque("invalid-structure");
    }
    if let Some(reason) = state.invalid {
        return BashResult::Opaque(reason);
    }
    if !state.structures.is_empty() {
        return BashResult::Opaque("compound-command");
    }
    BashResult::Scanned {
        commands: std::mem::take(&mut state.commands),
        end,
    }
}

fn is_zsh_special_binding_word(word: &str) -> bool {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    let re = re_once(
        &R,
        r"\A(?:-[A-Za-z]*v)?(?:(?:dis_)?(?:functions|[gs]?aliases)|options|commands)(?:\+?=|\[|\z)",
    );
    re_is_match(re, word)
}

fn finish_bash_word(
    state: &mut BashState<'_>,
    ctx: &mut BashContext,
    outer: &mut Option<&mut BashText>,
) {
    if !state.word_started {
        return;
    }
    if state.word.word.contains("PS4") {
        ctx.eval_sink = true;
    }
    let evaluation = bash_word_evaluation(state, ctx);
    if ctx.dialect() != Dialect::Bash
        && (state.word.word.contains("NULLCMD")
            || ((state.assignment_word || evaluation == Some(BashEvaluation::Binding))
                && is_zsh_special_binding_word(&state.word.word)))
    {
        state.invalid.get_or_insert("dynamic-execution");
    }
    if let Some(eval) = evaluation
        && bash_evaluates_expansion(&state.word, eval, ctx)
    {
        state.invalid.get_or_insert("dynamic-execution");
    }
    if state.word.word != state.word.literal
        && state.command_word_index.is_some()
        && let Some(idx) = bash_builtin_index(state, ctx)
        && matches!(
            state.words.get(idx).map(String::as_str),
            Some("declare" | "typeset" | "local")
        )
    {
        ctx.eval_sink = true;
    }
    if let Some(o) = outer.as_deref_mut() {
        o.output.push(' ');
        o.output.push_str(&state.word.literal);
        o.output.push(' ');
        o.output.push_str(&state.word.output);
    }
    let repeat_header = state
        .structures
        .last()
        .is_some_and(|s| s.kind == StructKind::Repeat && s.phase == StructPhase::Header);
    if !state.redirect_target
        && repeat_header
        && let Some(s) = state.structures.last_mut()
    {
        s.phase = StructPhase::Do;
    }
    if !state.redirect_target && !repeat_header {
        if !state.assignment_word && state.command_word_index.is_none() {
            state.command_word_index = Some(state.words.len());
        }
        state.command_start.get_or_insert(state.word_start);
        state.words.push(state.word.word.clone());
        state
            .raw_words
            .push(state.input.slice(state.word_start, state.word_end));
    }
    if state.redirect_target {
        let raw_tok = state.input.slice(state.word_start, state.word_end);
        let is_dup_fd = raw_tok == "-"
            || raw_tok
                .strip_suffix('-')
                .unwrap_or(&raw_tok)
                .bytes()
                .all(|b| b.is_ascii_digit())
                && !raw_tok.strip_suffix('-').unwrap_or(&raw_tok).is_empty();
        if !state.dup_redirect || !is_dup_fd {
            state.has_file_redirect = true;
        }
        state.redirect_prefix_end.get_or_insert(state.word_end);
    }
    state.redirect_target = false;
    state.dup_redirect = false;
    state.here_string = false;
    state.word = BashText::default();
    state.word_started = false;
    state.assignment_word = false;
    state.assignment_head_unsafe = false;
}

fn bash_word_evaluation(state: &BashState<'_>, ctx: &BashContext) -> Option<BashEvaluation> {
    if state.redirect_target {
        return state.here_string.then_some(BashEvaluation::Deferred);
    }
    if let Some(s) = state.structures.last() {
        if s.kind == StructKind::Repeat && s.phase == StructPhase::Header {
            return Some(BashEvaluation::Arithmetic);
        }
        if s.kind == StructKind::For && s.phase == StructPhase::Header && s.saw_in {
            return Some(BashEvaluation::Deferred);
        }
    }
    if state.command_word_index.is_none() {
        return state.assignment_word.then_some(BashEvaluation::Deferred);
    }
    let name = bash_builtin_index(state, ctx)?;
    let command = state.words.get(name)?.as_str();
    if command == "let" || (ctx.dialect() != Dialect::Bash && is_zsh_arith_builtin(command)) {
        return Some(BashEvaluation::Arithmetic);
    }
    if command == "set" {
        let has_a = state.words[name + 1..].iter().any(|w| {
            let b = w.as_bytes();
            b.len() >= 2
                && (b[0] == b'-' || b[0] == b'+')
                && b[1..]
                    .iter()
                    .position(|&c| c == b'A')
                    .is_some_and(|p| b[1..1 + p].iter().all(|c| c.is_ascii_alphanumeric()))
        });
        return Some(if has_a {
            BashEvaluation::Binding
        } else {
            BashEvaluation::Deferred
        });
    }
    if is_bash_binding_builtin(command) {
        let options = &state.words[name + 1..];
        if options.iter().any(|w| {
            w.starts_with('-') && w.bytes().any(|b| matches!(b, b'E' | b'F' | b'i' | b'n'))
        }) {
            return Some(BashEvaluation::Arithmetic);
        }
        if state.assignment_word
            && is_bash_assignment_decl(command)
            && options.iter().all(|w| !w.starts_with('-'))
            && (command == "export"
                || command == "readonly"
                || ctx.dialect() == Dialect::Zsh
                || !re_is_match(
                    {
                        static R: OnceLock<Option<Regex>> = OnceLock::new();
                        re_once(&R, r"\+?=(?:\(|[$`])")
                    },
                    &state.word.word,
                ))
        {
            return Some(BashEvaluation::Deferred);
        }
        return Some(BashEvaluation::Binding);
    }
    if command == "printf" || command == "print" {
        let has_v = state.words[name + 1..]
            .iter()
            .chain(std::iter::once(&state.word.word))
            .any(|w| {
                if command == "print" {
                    let b = w.as_bytes();
                    b.len() >= 2
                        && b[0] == b'-'
                        && b[1..]
                            .iter()
                            .position(|&c| c == b'v')
                            .is_some_and(|p| b[1..1 + p].iter().all(|c| c.is_ascii_alphabetic()))
                } else {
                    w.starts_with("-v")
                }
            });
        return has_v.then_some(BashEvaluation::Binding);
    }
    if command == "wait" {
        static R1: OnceLock<Option<Regex>> = OnceLock::new();
        static R2: OnceLock<Option<Regex>> = OnceLock::new();
        let last = state.words.last().map(String::as_str).unwrap_or("");
        if re_is_match(re_once(&R1, r"\A-[nf]*p"), &state.word.word)
            || re_is_match(re_once(&R2, r"\A-[nf]*p\z"), last)
        {
            return Some(BashEvaluation::Binding);
        }
        return None;
    }
    if command == "test" || command == "[" {
        let last = state.words.last().map(String::as_str).unwrap_or("");
        if last == "-v" {
            return Some(BashEvaluation::Binding);
        }
        if ctx.dialect() != Dialect::Bash && last == "-t" {
            return Some(BashEvaluation::Arithmetic);
        }
    }
    None
}

fn bash_builtin_index(state: &BashState<'_>, ctx: &BashContext) -> Option<usize> {
    let mut name = state.command_word_index?;
    while let Some(w) = state.words.get(name) {
        if !(is_bash_precommand(w) || (ctx.dialect() != Dialect::Bash && is_zsh_precommand(w))) {
            break;
        }
        let pre = w.as_str();
        name += 1;
        while pre != "-" && state.words.get(name).is_some_and(|s| s.starts_with('-')) {
            if pre == "exec"
                && state.words.get(name).is_some_and(|s| {
                    let b = s.as_bytes();
                    b.len() >= 2
                        && b[0] == b'-'
                        && b[b.len() - 1] == b'a'
                        && b[1..b.len() - 1].iter().all(|&c| c == b'c' || c == b'l')
                })
            {
                name += 1;
            }
            name += 1;
        }
    }
    Some(name)
}

fn trim_bash_ws(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n'])
}

fn finish_bash_command(
    state: &mut BashState<'_>,
    ctx: &mut BashContext,
    heredocs: &mut [BashHeredoc],
    outer: &mut Option<&mut BashText>,
    boundary: bool,
    newline: bool,
) {
    finish_bash_word(state, ctx, outer);
    if state.redirect_target {
        state.invalid.get_or_insert("invalid-redirect");
    }
    state.redirect_target = false;
    if state.compound_end && !state.words.is_empty() {
        state.invalid.get_or_insert("invalid-structure");
    }
    let name = state.command_word_index;
    let in_header = state.in_header();
    if let Some(n) = name
        && state.words.get(n).is_none_or(String::is_empty)
    {
        state.invalid.get_or_insert("invalid-structure");
    }
    let mut owner_idx: Option<usize> = None;
    if let Some(n) = name
        && !in_header
    {
        let start = state.command_start.unwrap_or(0);
        let raw_res = state.input.slice(start, state.word_end);
        let resource = trim_bash_ws(&raw_res).to_owned();
        let decl = n == 0
            && !state.has_redirect
            && state
                .raw_words
                .first()
                .is_some_and(|w| is_bash_decl(w) && resource.starts_with(w.as_str()));
        let redir_wc = state
            .redirect_word_count
            .filter(|&c| c < state.words.len())
            .map(|c| c - n);
        let command = Command {
            resource,
            words: state.words[n..].to_vec(),
            raw_words: state.raw_words[n..].to_vec(),
            word_ends: None,
            statement_head: false,
            declaration: decl,
            redirect_word_count: redir_wc,
            redirect_prefix_end: None,
        };
        let cmd_idx = state.commands.len();
        state.commands.push(command);
        let builtin = bash_builtin_index(state, ctx).unwrap_or(state.words.len());
        let builtin_name = state.words.get(builtin).map(String::as_str);
        let builtin_args = if builtin < state.words.len() {
            &state.words[builtin + 1..]
        } else {
            &[]
        };
        if builtin_name == Some("eval") {
            ctx.eval_sink = true;
        }
        if builtin_name == Some("set")
            && builtin_args.iter().any(|w| {
                w == "keyword" || {
                    let b = w.as_bytes();
                    b.len() >= 2
                        && b[0] == b'-'
                        && b[1..]
                            .iter()
                            .position(|&c| c == b'k')
                            .is_some_and(|p| b[1..1 + p].iter().all(|c| c.is_ascii_alphanumeric()))
                }
            })
        {
            state.invalid.get_or_insert("dynamic-execution");
        }
        if builtin_name == Some("alias") && builtin_args.iter().any(|w| w.contains('=')) {
            state.invalid.get_or_insert("dynamic-execution");
        }
        if ctx.dialect() != Dialect::Bash
            && (builtin_name == Some("emulate")
                || ((matches!(builtin_name, Some("setopt" | "unsetopt"))
                    || (builtin_name == Some("set")
                        && builtin_args.iter().any(|w| {
                            static R: OnceLock<Option<Regex>> = OnceLock::new();
                            re_is_match(re_once(&R, r"\A[-+][A-Za-z0-9]*o"), w)
                        })))
                    && builtin_args.iter().any(|w| {
                        static RM: OnceLock<Option<Regex>> = OnceLock::new();
                        static RO: OnceLock<Option<Regex>> = OnceLock::new();
                        if re_is_match(re_once(&RM, r"\A-[A-Za-z0-9]*m"), w) {
                            return true;
                        }
                        let stripped = re_once(&RO, r"\A(?i:[-+][A-Za-z0-9]*?o)")
                            .map(|r| r.replace(w, "").into_owned())
                            .unwrap_or_else(|| w.clone());
                        let norm: String = stripped
                            .to_ascii_lowercase()
                            .chars()
                            .filter(|&c| c != '_' && c != '-')
                            .collect();
                        let base = norm.strip_prefix("no").unwrap_or(&norm);
                        matches!(
                            base,
                            "globsubst" | "kshglob" | "promptsubst" | "promptvars" | "aliases"
                        )
                    })))
        {
            state.invalid.get_or_insert("dynamic-execution");
        }
        if ctx.dialect() != Dialect::Zsh
            && builtin_name == Some("compgen")
            && builtin_args
                .iter()
                .any(|w| w.starts_with('-') && (w.contains('C') || w.contains('F')))
        {
            state.invalid.get_or_insert("dynamic-execution");
        }
        if builtin_name.is_some_and(is_bash_binding_builtin) {
            for hd in heredocs.iter_mut() {
                hd.binding.get_or_insert(true);
            }
        }
        owner_idx = Some(cmd_idx);
    } else if name.is_none()
        && !in_header
        && let Some(cmd_start) = state.command_start
        && (state.has_file_redirect || (state.has_redirect && !state.compound_end))
    {
        let raw_span = state.input.slice(cmd_start, state.word_end);
        let leading_bytes = raw_span.len() - raw_span.trim_start_matches([' ', '\t', '\n']).len();
        let leading_u16 = raw_span[..leading_bytes].encode_utf16().count();
        let resource = raw_span[leading_bytes..]
            .trim_end_matches([' ', '\t', '\n'])
            .to_owned();
        if !resource.is_empty() {
            let res_u16_len = resource.encode_utf16().count();
            let prefix_end = match state.redirect_prefix_end {
                Some(rpe) => {
                    let rel = rpe.saturating_sub(cmd_start).saturating_sub(leading_u16);
                    rel.min(res_u16_len).max(1)
                }
                None => res_u16_len,
            };
            let res_text = JsText::new(&resource);
            let prefix_token = res_text.slice(0, prefix_end);
            let cmd_idx = state.commands.len();
            state.commands.push(Command {
                resource,
                words: vec![prefix_token.clone()],
                raw_words: vec![prefix_token],
                word_ends: None,
                statement_head: false,
                declaration: false,
                redirect_word_count: None,
                redirect_prefix_end: Some(prefix_end),
            });
            owner_idx = Some(cmd_idx);
        }
    }
    for hd in heredocs.iter_mut() {
        if let Some(idx) = owner_idx
            && newline
            && !hd.owned
        {
            hd.command_idx = Some(idx);
            hd.start = state.command_start;
        }
        hd.owned = true;
    }
    if boundary
        && state.words.is_empty()
        && !state.has_redirect
        && !state.compound_end
        && !in_header
    {
        state.invalid.get_or_insert("invalid-structure");
    }
    if let Some(amp_words) = state.ampersand_redirect_words
        && state.words.len() > amp_words
    {
        state.invalid.get_or_insert("invalid-redirect");
    }
    state.commands.append(&mut state.nested_commands);
    if !in_header && (!state.words.is_empty() || state.has_redirect) {
        state.bash_statement();
    }
    state.words.clear();
    state.raw_words.clear();
    state.command_word_index = None;
    state.command_start = None;
    state.dup_redirect = false;
    state.has_redirect = false;
    state.has_file_redirect = false;
    state.redirect_word_count = None;
    state.redirect_prefix_end = None;
    state.ampersand_redirect_words = None;
    state.compound_end = false;
    state.dangling = false;
}

#[allow(clippy::too_many_arguments)]
fn scan_bash(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    ctx: &mut BashContext,
    close: Option<BashClose>,
    heredocs: &mut Vec<BashHeredoc>,
    has_shared_heredocs: bool,
    mut outer: Option<&mut BashText>,
) -> BashResult {
    if depth > MAX_SUBSTITUTION_DEPTH || ctx.remaining < 0 {
        return BashResult::Opaque("invalid-structure");
    }
    let mut state = BashState::new(input, start, has_shared_heredocs);
    let mut index = start;
    while index < input.len() {
        ctx.remaining -= 1;
        if ctx.remaining < 0 {
            return BashResult::Opaque("invalid-structure");
        }
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if ch == '\\' && input.char_at(index + 1) == Some('\n') {
            index += 2;
            continue;
        }
        if !state.word_started {
            state.word_start = index;
            if ch == ' ' || ch == '\t' {
                index += 1;
                continue;
            }
            if ch == '}'
                && state.words.is_empty()
                && !state.redirect_target
                && matches!(close, Some(BashClose::Brace | BashClose::Nofork))
                && state.structures.is_empty()
                && (state.has_shared_heredocs || heredocs.is_empty())
                && (close == Some(BashClose::Nofork)
                    || input.test_at(re_brace_close_ahead(), index + 1).is_some())
            {
                return close_bash_list(&mut state, ctx, heredocs, &mut outer, index);
            }
            if ch == '}' {
                return BashResult::Opaque(if !state.structures.is_empty() {
                    "compound-command"
                } else {
                    "invalid-structure"
                });
            }
            match scan_bash_command_start(&mut state, index, depth, ctx, heredocs, &mut outer) {
                StepResult::Opaque(r) => return BashResult::Opaque(r),
                StepResult::Consumed(end) => {
                    index = end + 1;
                    continue;
                }
                StepResult::None => {}
            }
        }
        if ch == '\\' && index + 1 >= input.len() {
            return BashResult::Opaque("unterminated-escape");
        }
        if !state.assignment_word
            && (matches!(ch, '\'' | '"' | '\\')
                || (ch == '$' && matches!(input.char_at(index + 1), Some('\'' | '"'))))
        {
            state.assignment_head_unsafe = true;
        }
        let in_case_pattern = state
            .structures
            .last()
            .is_some_and(|s| s.phase == StructPhase::Pattern);
        let is_array = matches!(ch, '=' | '(')
            && state.assignment_word
            && state.word.word.len() > 1
            && state.word.word.ends_with('=')
            && !state.word.word.ends_with("==")
            && match state.command_word_index {
                None => true,
                Some(i) => state
                    .raw_words
                    .get(i)
                    .is_some_and(|w| is_bash_assignment_decl(w)),
            };
        if ch == '=' && (!state.word_started || is_array) && input.char_at(index + 1) == Some('(') {
            match scan_bash_nested(
                input,
                index + 2,
                depth,
                ctx,
                &mut state.nested_commands,
                BashClose::Paren,
                None,
            ) {
                Err(r) => return BashResult::Opaque(r),
                Ok(end) => {
                    state.word_started = true;
                    state.word.word.push_str(&input.slice(index, end + 1));
                    index = end + 1;
                    state.word_end = index;
                    continue;
                }
            }
        }
        if matches!(ch, '\\' | '$' | '\'' | '"' | '`' | '<' | '>') {
            let allow_bracket = !state.assignment_word
                && state.command_word_index.is_some()
                && !state.raw_words.first().is_some_and(|w| is_bash_decl(w));
            match scan_bash_unit(
                input,
                index,
                depth,
                ctx,
                &mut state.nested_commands,
                BashTextMode::Word,
                allow_bracket,
                Some(&mut state.word),
            ) {
                UnitResult::Opaque(r) => return BashResult::Opaque(r),
                UnitResult::Consumed(end) => {
                    state.word_started = true;
                    index = end + 1;
                    state.word_end = index;
                    continue;
                }
                UnitResult::None => {}
            }
        }
        if ch == '['
            && !in_case_pattern
            && !state.assignment_word
            && !state.assignment_head_unsafe
            && state.command_word_index.is_none()
            && is_ident(&state.word.word)
        {
            let mut subscript = Vec::new();
            let end = match scan_bash_subscript(
                input,
                index + 1,
                depth,
                ctx,
                &mut subscript,
                SPAN_ASSIGNMENT_SUBSCRIPT,
                None,
            ) {
                Ok(e) => e,
                Err(r) => return BashResult::Opaque(r),
            };
            let assign = match bash_operator(input, end + 1, &["+=", "="]) {
                Ok(op) => op,
                Err(r) => return BashResult::Opaque(r),
            };
            if assign.is_some() {
                let inner_sub = input.slice(index + 1, end);
                if ctx.dialect() == Dialect::Posix
                    && (inner_sub.contains('$') || inner_sub.contains('`'))
                {
                    return BashResult::Opaque("invalid-structure");
                }
                state.nested_commands.append(&mut subscript);
                state.assignment_word = true;
                state.word.word.push_str(&input.slice(index, end + 1));
                index = end + 1;
                state.word_end = index;
                continue;
            }
        }
        if ch == '('
            && (is_array
                || ((in_case_pattern || ctx.dialect() == Dialect::Bash)
                    && state
                        .word
                        .word
                        .chars()
                        .last()
                        .is_some_and(|c| matches!(c, '?' | '*' | '+' | '@' | '!'))))
        {
            let mode = if is_array {
                ArrayOrPatternMode::Array
            } else {
                ArrayOrPatternMode::Pattern
            };
            let end = match scan_bash_array_or_pattern(
                input,
                index,
                depth + 1,
                ctx,
                &mut state.nested_commands,
                mode,
            ) {
                Ok(e) => e,
                Err(r) => return BashResult::Opaque(r),
            };
            if !heredocs.is_empty() && input.slice(index, end).contains('\n') {
                return BashResult::Opaque("heredoc");
            }
            if is_array
                && end + 1 < input.len()
                && !input.char_at(end + 1).is_some_and(|c| {
                    matches!(c, ' ' | '\t' | '\n' | ';' | '&' | '|' | '<' | '>' | ')')
                })
            {
                return BashResult::Opaque("invalid-structure");
            }
            state.word_started = true;
            state.word.word.push_str(&input.slice(index, end + 1));
            index = end + 1;
            state.word_end = index;
            continue;
        }
        if ch == '#' && !state.word_started {
            match input.index_of("\n", index) {
                None => break,
                Some(nl) => {
                    index = nl;
                    continue;
                }
            }
        }
        if matches!(ch, '<' | '>' | '&' | '|' | ';' | '\n') {
            match scan_bash_operator_or_separator(
                &mut state, index, depth, ctx, heredocs, &mut outer,
            ) {
                Err(r) => return BashResult::Opaque(r),
                Ok(next_idx) => {
                    index = next_idx;
                    continue;
                }
            }
        }
        if in_case_pattern && ch == ')' {
            finish_bash_word(&mut state, ctx, &mut outer);
            continue;
        }
        if ch == ')' {
            if close != Some(BashClose::Paren)
                || !state.structures.is_empty()
                || (!state.has_shared_heredocs && !heredocs.is_empty())
            {
                return BashResult::Opaque("compound-command");
            }
            return close_bash_list(&mut state, ctx, heredocs, &mut outer, index);
        }
        if ch == '('
            && ctx.dialect() == Dialect::Zsh
            && state.word_started
            && !in_case_pattern
            && let Some(end_excl) = input.test_at(re_zsh_glob_qualifier(), index)
        {
            state.word.append(&input.slice(index, end_excl));
            index = end_excl;
            state.word_end = index;
            continue;
        }
        if ch == '(' {
            return BashResult::Opaque(if state.word_started {
                "dynamic-execution"
            } else {
                "compound-command"
            });
        }
        if is_js_ws(ch) && !matches!(ch, ' ' | '\t' | '\n') {
            return BashResult::Opaque("invalid-structure");
        }
        if ch == ' ' || ch == '\t' {
            finish_bash_word(&mut state, ctx, &mut outer);
            index += 1;
            continue;
        }
        state.word_started = true;
        if ch == '='
            && !state.assignment_word
            && !state.assignment_head_unsafe
            && is_ident(
                state
                    .word
                    .word
                    .strip_suffix('+')
                    .unwrap_or(&state.word.word),
            )
        {
            state.assignment_word = true;
        }
        state.word.append_char(ch);
        let step = ch.len_utf16();
        if step > 1 {
            ctx.remaining -= (step - 1) as i64;
        }
        index += step;
        state.word_end = index;
    }

    if let Some(c) = close {
        return BashResult::Opaque(if c == BashClose::Paren {
            "command-substitution"
        } else {
            "invalid-structure"
        });
    }
    if !heredocs.is_empty() {
        return BashResult::Opaque("heredoc");
    }
    close_bash_list(&mut state, ctx, heredocs, &mut outer, input.len())
}

fn is_ident(s: &str) -> bool {
    let mut bytes = s.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_fd_prefix(s: &str) -> bool {
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    s.strip_prefix('{')
        .and_then(|r| r.strip_suffix('}'))
        .is_some_and(is_ident)
}

// Returns the next index to process (NOT last consumed, to avoid signed underflow on index - 1).
fn scan_bash_operator_or_separator(
    state: &mut BashState<'_>,
    index: usize,
    depth: usize,
    ctx: &mut BashContext,
    heredocs: &mut Vec<BashHeredoc>,
    outer: &mut Option<&mut BashText>,
) -> Result<usize, &'static str> {
    let input = state.input;
    let ch = input.char_at(index).unwrap_or('\0');
    let redirect = if matches!(ch, '<' | '>' | '&') {
        bash_operator(input, index, BASH_REDIRECTS)?
    } else {
        None
    };
    if redirect.is_some()
        && state
            .structures
            .last()
            .is_some_and(|s| s.kind == StructKind::Case && s.phase != StructPhase::Body)
    {
        return Err("invalid-redirect");
    }
    if let Some(redir) = redirect {
        state.has_redirect = true;
        state.command_start.get_or_insert(state.word_start);
        if state.redirect_target {
            state.invalid.get_or_insert("invalid-redirect");
        }
        let fd_prefix =
            state.word_started && !state.assignment_head_unsafe && is_fd_prefix(&state.word.word);
        if fd_prefix {
            state.word = BashText::default();
            state.word_started = false;
        } else {
            finish_bash_word(state, ctx, outer);
        }
        if redir.starts_with('&') && ctx.dialect() == Dialect::Posix {
            state
                .ampersand_redirect_words
                .get_or_insert(state.words.len());
        }
        if state.redirect_word_count.is_none() && state.command_word_index.is_some() {
            state.redirect_word_count = Some(state.words.len());
        }
        if redir == "<<" || redir == "<<-" {
            let Some((delim, delim_end)) =
                bash_heredoc_delimiter(input, index + redir.len(), redir == "<<-", ctx.dialect())
            else {
                return Err("invalid-redirect");
            };
            state.has_file_redirect = true;
            let next_after_op = input.char_at(index + redir.len());
            let rpe = if matches!(next_after_op, Some(' ' | '\t')) {
                index + redir.len()
            } else {
                delim_end + 1
            };
            state.redirect_prefix_end.get_or_insert(rpe);
            heredocs.push(delim);
            state.word_end = delim_end + 1;
            state.redirect_target = false;
            state.dup_redirect = false;
            return Ok(delim_end + 1);
        }
        if matches!(input.char_at(index + redir.len()), Some(' ' | '\t' | '\n')) {
            state.redirect_prefix_end.get_or_insert(index + redir.len());
        }
        state.redirect_target = true;
        state.dup_redirect = redir == "<&" || redir == ">&";
        state.here_string = redir == "<<<";
        return Ok(index + redir.len());
    }
    if state
        .structures
        .last()
        .is_some_and(|s| s.phase == StructPhase::Pattern)
        && ch == '|'
    {
        finish_bash_word(state, ctx, outer);
        return Ok(index);
    }
    let case_body = state
        .structures
        .last()
        .is_some_and(|s| s.kind == StructKind::Case && s.phase == StructPhase::Body);
    let operators = match (ctx.dialect() == Dialect::Zsh, case_body) {
        (true, true) => ZSH_CASE_OPERATORS,
        (true, false) => ZSH_LIST_OPERATORS,
        (false, true) => BASH_CASE_OPERATORS,
        (false, false) => BASH_LIST_OPERATORS,
    };
    let operator = bash_operator(input, index, operators)?;
    let sep_owned;
    let separator = match operator {
        Some(op) => op,
        None => {
            sep_owned = ch.to_string();
            sep_owned.as_str()
        }
    };
    if case_body && separator.starts_with(';') && separator.len() > 1 {
        if !end_bash_list(state, ctx, heredocs, outer) {
            return Err("invalid-structure");
        }
        if let Some(s) = state.structures.last_mut() {
            s.phase = StructPhase::Pattern;
            s.pattern_started = false;
        }
        return Ok(index + separator.len());
    }
    if let Some(s) = state.structures.last()
        && s.kind == StructKind::Case
        && matches!(s.phase, StructPhase::Header | StructPhase::Pattern)
    {
        if separator != "\n" {
            return Err("compound-command");
        }
        if s.phase == StructPhase::Pattern && (state.word_started || !state.words.is_empty()) {
            return Err("compound-command");
        }
        finish_bash_word(state, ctx, outer);
        return Ok(read_bash_heredocs(state, index, depth, ctx, heredocs)? + 1);
    }
    if let Some(s) = state.structures.last()
        && matches!(s.kind, StructKind::For | StructKind::Repeat)
        && matches!(s.phase, StructPhase::Header | StructPhase::Do)
    {
        if separator != ";" && separator != "\n" {
            return Err("compound-command");
        }
        if s.phase == StructPhase::Header
            && !s.saw_in
            && !state.word_started
            && state.words.is_empty()
        {
            return Err("compound-command");
        }
    }
    if separator == "\n" && !state.pending() {
        return Ok(read_bash_heredocs(state, index, depth, ctx, heredocs)? + 1);
    }
    if separator == ";" && ctx.dialect() == Dialect::Zsh && !state.pending() && !state.dangling {
        return Ok(index + 1);
    }
    finish_bash_command(state, ctx, heredocs, outer, true, separator == "\n");
    if let Some(s) = state.structures.last_mut()
        && s.kind == StructKind::For
        && s.phase == StructPhase::Header
    {
        s.phase = StructPhase::Do;
    }
    state.dangling = !(separator == ";"
        || separator == "\n"
        || (separator.starts_with('&') && separator != "&&"));
    if separator == "\n" && !heredocs.is_empty() {
        return Ok(index);
    }
    Ok(index + separator.len())
}

fn bash_command_key(command: &Command) -> (String, Vec<String>) {
    (command.resource.clone(), command.words.clone())
}

fn read_bash_heredocs(
    state: &mut BashState<'_>,
    index: usize,
    depth: usize,
    ctx: &mut BashContext,
    heredocs: &mut Vec<BashHeredoc>,
) -> Result<usize, &'static str> {
    let mut end = index;
    let pending: Vec<BashHeredoc> = std::mem::take(heredocs);
    for hd in pending {
        let Some((body_source, body_end)) = bash_heredoc(state.input, end + 1, &hd) else {
            return Err("heredoc");
        };
        if let Some(cmd_idx) = hd.command_idx
            && let Some(cmd) = state.commands.get_mut(cmd_idx)
        {
            let slice = state.input.slice(hd.start.unwrap_or(0), body_end);
            cmd.resource = slice.trim_matches(is_js_ws).to_owned();
        }
        let mut text = if hd.quoted {
            BashText {
                word: body_source.clone(),
                literal: body_source.clone(),
                output: String::new(),
            }
        } else {
            BashText::default()
        };
        if !hd.quoted {
            let body_js = JsText::new(&body_source);
            scan_bash_span(
                &body_js,
                0,
                depth,
                ctx,
                &mut state.commands,
                SPAN_HEREDOC,
                true,
                Some(&mut text),
            )?;
        }
        if hd.binding == Some(true) {
            bash_evaluates_expansion(&text, BashEvaluation::Deferred, ctx);
        }
        end = body_end;
    }
    Ok(end)
}

enum StepResult {
    None,
    Consumed(usize),
    Opaque(&'static str),
}

fn scan_bash_command_start(
    state: &mut BashState<'_>,
    index: usize,
    depth: usize,
    ctx: &mut BashContext,
    heredocs: &mut Vec<BashHeredoc>,
    outer: &mut Option<&mut BashText>,
) -> StepResult {
    let input = state.input;
    let ch = input.char_at(index).unwrap_or('\0');
    if let Some(s) = state.structures.last_mut()
        && s.phase == StructPhase::Pattern
    {
        if !s.pattern_started && state.words.is_empty() && ch == '(' {
            s.pattern_started = true;
            return StepResult::Consumed(index);
        }
        if ch == '|' {
            if state.words.is_empty() {
                return StepResult::Opaque("compound-command");
            }
            finish_bash_word(state, ctx, outer);
            if let Some(st) = state.structures.last_mut() {
                st.pattern_started = true;
            }
            return StepResult::Consumed(index);
        }
        if ch == ')' {
            if state.words.is_empty() {
                return StepResult::Opaque("compound-command");
            }
            finish_bash_command(state, ctx, heredocs, outer, false, false);
            if let Some(st) = state.structures.last_mut() {
                st.phase = StructPhase::Body;
                st.count = 0;
            }
            return StepResult::Consumed(index);
        }
    }
    if state
        .structures
        .last()
        .is_some_and(|s| s.kind == StructKind::For && s.phase == StructPhase::Header)
        && ch == '('
        && input.char_at(index + 1) != Some('(')
    {
        let end = match scan_bash_array_or_pattern(
            input,
            index,
            depth + 1,
            ctx,
            &mut state.nested_commands,
            ArrayOrPatternMode::Array,
        ) {
            Ok(e) => e,
            Err(r) => return StepResult::Opaque(r),
        };
        if !heredocs.is_empty() && input.slice(index, end).contains('\n') {
            return StepResult::Opaque("heredoc");
        }
        finish_bash_command(state, ctx, heredocs, outer, false, false);
        if let Some(st) = state.structures.last_mut() {
            st.phase = StructPhase::Do;
            st.parenthesized = true;
        }
        if input.test_at(re_do_ahead(), end + 1).is_none() {
            state.structures.pop();
        }
        return StepResult::Consumed(end);
    }
    if state
        .structures
        .last()
        .is_some_and(|s| s.kind == StructKind::Repeat && s.phase == StructPhase::Do)
        && !matches!(ch, '\n' | '#' | ';')
        && input.match_at(re_token(), index).map(|(t, _)| t).as_deref() != Some("do")
    {
        state.structures.pop();
    }
    match scan_bash_keyword(state, index, depth, ctx, heredocs, outer) {
        StepResult::None => {}
        other => return other,
    }
    if state
        .structures
        .last()
        .is_some_and(|s| s.kind == StructKind::For && s.phase == StructPhase::Do)
        && !matches!(ch, '\n' | '#' | ';')
    {
        if ch != '{' || input.test_at(re_space_cont_ahead(), index + 1).is_none() {
            return StepResult::Opaque("compound-command");
        }
        state.structures.pop();
    }
    let at_start = state.at_command_start();
    if at_start && ch == '(' {
        let fh = bash_function_head_length(input, index);
        if fh > 0 {
            return StepResult::Consumed(index + fh - 1);
        }
    }
    if at_start && ch == '!' && input.test_at(re_negation_ahead(), index + 1).is_some() {
        return StepResult::Consumed(index);
    }
    let for_header = state
        .structures
        .last()
        .is_some_and(|s| s.kind == StructKind::For && s.phase == StructPhase::Header);
    let compound_open = if (at_start || for_header) && matches!(ch, '(' | '[') {
        match bash_operator(input, index, &["((", "[["]) {
            Ok(op) => op,
            Err(r) => return StepResult::Opaque(r),
        }
    } else {
        None
    };
    if compound_open == Some("((") {
        if for_header && !state.words.is_empty() {
            return StepResult::Opaque("compound-command");
        }
        let span = if for_header {
            SPAN_FOR_ARITHMETIC
        } else {
            SPAN_ARITHMETIC
        };
        match scan_bash_arithmetic(input, index + 2, depth, ctx, &mut state.commands, span) {
            ArithResult::End(end) => {
                if !heredocs.is_empty() && input.slice(index, end).contains('\n') {
                    return StepResult::Opaque("heredoc");
                }
                if !for_header && ctx.dialect() == Dialect::Posix {
                    let mut local_hd = Vec::new();
                    match scan_bash(
                        input,
                        index + 1,
                        depth + 1,
                        ctx,
                        Some(BashClose::Paren),
                        &mut local_hd,
                        false,
                        None,
                    ) {
                        BashResult::Opaque(r) => return StepResult::Opaque(r),
                        BashResult::Scanned {
                            commands: sub_cmds,
                            end: sub_end,
                        } => {
                            if sub_end != end {
                                return StepResult::Opaque("compound-command");
                            }
                            let seen: HashSet<(String, Vec<String>)> =
                                state.commands.iter().map(bash_command_key).collect();
                            for c in sub_cmds {
                                if !seen.contains(&bash_command_key(&c)) {
                                    state.commands.push(c);
                                }
                            }
                        }
                    }
                }
                if for_header {
                    if let Some(st) = state.structures.last_mut() {
                        st.phase = StructPhase::Do;
                        st.saw_in = true;
                    }
                } else {
                    state.bash_statement();
                    state.compound_end = true;
                }
                return StepResult::Consumed(end);
            }
            ArithResult::Opaque(r) => return StepResult::Opaque(r),
            ArithResult::NotArith => {
                if for_header {
                    return StepResult::Opaque("invalid-structure");
                }
            }
        }
    }
    if at_start
        && (ch == '(' || (ch == '{' && input.test_at(re_space_cont_ahead(), index + 1).is_some()))
    {
        let group_close = if ch == '{' {
            BashClose::Brace
        } else {
            BashClose::Paren
        };
        match scan_bash(
            input,
            index + 1,
            depth + 1,
            ctx,
            Some(group_close),
            heredocs,
            true,
            None,
        ) {
            BashResult::Opaque(r) => return StepResult::Opaque(r),
            BashResult::Scanned { commands, end } => {
                if input
                    .slice(index + 1, end)
                    .trim_matches(is_js_ws)
                    .is_empty()
                {
                    return StepResult::Opaque("invalid-structure");
                }
                state.commands.extend(commands);
                state.bash_statement();
                state.compound_end = true;
                return StepResult::Consumed(end);
            }
        }
    }
    if at_start
        && compound_open == Some("[[")
        && input.test_at(re_space_cont_ahead(), index + 2).is_some()
    {
        let end = match scan_bash_conditional(input, index + 2, depth, ctx, &mut state.commands) {
            Ok(e) => e,
            Err(r) => return StepResult::Opaque(r),
        };
        if !heredocs.is_empty() && input.slice(index, end).contains('\n') {
            return StepResult::Opaque("heredoc");
        }
        state.bash_statement();
        state.compound_end = true;
        return StepResult::Consumed(end);
    }
    StepResult::None
}

fn scan_bash_keyword(
    state: &mut BashState<'_>,
    index: usize,
    depth: usize,
    ctx: &mut BashContext,
    heredocs: &mut [BashHeredoc],
    outer: &mut Option<&mut BashText>,
) -> StepResult {
    let input = state.input;
    let ch = input.char_at(index).unwrap_or('\0');
    if !(ch.is_ascii_alphabetic() || ch == '_') {
        return StepResult::None;
    }
    let token_match = input.match_at(re_token(), index);
    let token = token_match.as_ref().map(|(t, _)| t.as_str());
    let end = token_match
        .as_ref()
        .map(|(_, e)| e.saturating_sub(1))
        .unwrap_or(index);

    if state
        .structures
        .last()
        .is_some_and(|s| s.kind == StructKind::Case && s.phase == StructPhase::Header)
        && token == Some("in")
    {
        if state.words.len() != 1 || state.has_redirect {
            return StepResult::Opaque("compound-command");
        }
        finish_bash_command(state, ctx, heredocs, outer, false, false);
        if let Some(st) = state.structures.last_mut() {
            st.phase = StructPhase::Pattern;
            st.pattern_started = false;
        }
        return StepResult::Consumed(end);
    }
    if state.structures.last().is_some_and(|s| {
        s.kind == StructKind::For
            && matches!(s.phase, StructPhase::Header | StructPhase::Do)
            && !s.saw_in
            && !s.parenthesized
            && (s.phase == StructPhase::Do || !state.words.is_empty())
    }) && token == Some("in")
    {
        if let Some(st) = state.structures.last_mut() {
            st.saw_in = true;
            st.phase = StructPhase::Header;
        }
        return StepResult::Consumed(end);
    }
    if state
        .structures
        .last()
        .is_some_and(|s| s.phase == StructPhase::Pattern && !s.pattern_started)
        && state.words.is_empty()
        && token == Some("esac")
    {
        state.structures.pop();
        state.bash_statement();
        state.compound_end = true;
        return StepResult::Consumed(end);
    }
    if state
        .structures
        .last()
        .is_some_and(|s| s.kind == StructKind::For && s.phase == StructPhase::Header && !s.saw_in)
        && state.words.len() == 1
        && !state.has_redirect
        && token == Some("do")
    {
        finish_bash_command(state, ctx, heredocs, outer, false, false);
        if let Some(st) = state.structures.last_mut() {
            st.phase = StructPhase::Do;
        }
    }
    let in_header = state.in_header();
    if let Some(tok) = token
        && matches!(
            tok,
            "then" | "elif" | "else" | "fi" | "do" | "done" | "esac"
        )
        && state.words.is_empty()
        && !state.redirect_target
        && (!in_header
            || (tok == "do"
                && state
                    .structures
                    .last()
                    .is_some_and(|s| s.phase == StructPhase::Do)))
    {
        if (state.has_redirect && ctx.dialect() != Dialect::Zsh)
            || !end_bash_list(state, ctx, heredocs, outer)
            || state.structures.is_empty()
        {
            return StepResult::Opaque("compound-command");
        }
        let Some(st) = state.structures.last_mut() else {
            return StepResult::Opaque("compound-command");
        };
        if tok == "then" {
            if st.kind != StructKind::If || st.phase != StructPhase::Condition || st.count == 0 {
                return StepResult::Opaque("compound-command");
            }
            st.phase = StructPhase::Body;
            st.count = 0;
            return StepResult::Consumed(end);
        }
        if tok == "elif" || tok == "else" {
            if st.kind != StructKind::If
                || st.phase != StructPhase::Body
                || st.count == 0
                || st.saw_else
            {
                return StepResult::Opaque("compound-command");
            }
            st.phase = if tok == "elif" {
                StructPhase::Condition
            } else {
                StructPhase::Body
            };
            st.saw_else = tok == "else";
            st.count = 0;
            return StepResult::Consumed(end);
        }
        if tok == "do" {
            if !matches!(
                st.kind,
                StructKind::For | StructKind::While | StructKind::Until | StructKind::Repeat
            ) || !matches!(st.phase, StructPhase::Condition | StructPhase::Do)
                || (!matches!(st.kind, StructKind::For | StructKind::Repeat) && st.count == 0)
            {
                return StepResult::Opaque("compound-command");
            }
            st.phase = StructPhase::Body;
            st.count = 0;
            return StepResult::Consumed(end);
        }
        let invalid_close = (tok == "fi"
            && (st.kind != StructKind::If || st.phase != StructPhase::Body || st.count == 0))
            || (tok == "done"
                && (!matches!(
                    st.kind,
                    StructKind::For | StructKind::While | StructKind::Until | StructKind::Repeat
                ) || st.phase != StructPhase::Body
                    || st.count == 0))
            || (tok == "esac" && (st.kind != StructKind::Case || st.phase == StructPhase::Header));
        if invalid_close {
            return StepResult::Opaque("compound-command");
        }
        state.structures.pop();
        state.bash_statement();
        state.compound_end = true;
        return StepResult::Consumed(end);
    }
    if !state.at_command_start() {
        return StepResult::None;
    }
    let def_len = bash_function_head_length(input, index);
    if def_len > 0 {
        return StepResult::Consumed(index + def_len - 1);
    }
    if let Some(tok) = token {
        let kind = match tok {
            "if" => Some((StructKind::If, StructPhase::Condition)),
            "while" => Some((StructKind::While, StructPhase::Condition)),
            "until" => Some((StructKind::Until, StructPhase::Condition)),
            "for" | "select" => Some((StructKind::For, StructPhase::Header)),
            "case" => Some((StructKind::Case, StructPhase::Header)),
            "repeat" if ctx.dialect() != Dialect::Bash => {
                Some((StructKind::Repeat, StructPhase::Header))
            }
            _ => None,
        };
        if let Some((kind, phase)) = kind {
            if depth + state.structures.len() >= MAX_SUBSTITUTION_DEPTH {
                return StepResult::Opaque("compound-command");
            }
            state.structures.push(BashStructure {
                kind,
                phase,
                count: 0,
                saw_else: false,
                saw_in: false,
                pattern_started: false,
                parenthesized: false,
            });
            state.dangling = false;
            return StepResult::Consumed(end);
        }
        let prefix_re = match tok {
            "coproc" => re_coproc_ahead(),
            "time" => re_time_ahead(),
            _ => None,
        };
        if let Some((_, pend)) = input.match_at(prefix_re, index) {
            return StepResult::Consumed(pend - 1);
        }
    }
    StepResult::None
}

fn bash_function_head_length(input: &JsText<'_>, start: usize) -> usize {
    let Some((groups, end_u16)) = input.captures_at(re_function_head(), start) else {
        return 0;
    };
    let g1 = groups.get(1).and_then(Option::as_deref);
    let g2 = groups.get(2).and_then(Option::as_deref);
    let g3 = groups.get(3).and_then(Option::as_deref);
    let g4 = groups.get(4).and_then(Option::as_deref).unwrap_or("");
    let bad = if g1.is_some() {
        g2.is_none()
    } else {
        g3.is_none() || is_bash_non_func_keyword(g2.unwrap_or(""))
    };
    if bad {
        return 0;
    }
    if input.test_at(re_function_body(), end_u16).is_some() {
        let whole_len = end_u16 - start;
        let g4_len = g4.encode_utf16().count();
        whole_len.saturating_sub(g4_len)
    } else {
        0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BashTextMode {
    Word,
    Quoted,
    Arithmetic,
}

#[derive(Debug, Clone, Copy)]
struct BashSpan {
    open: Option<char>,
    close: Option<char>,
    reject: &'static str,
    mode: BashTextMode,
}

const SPAN_DOUBLE: BashSpan = BashSpan {
    open: None,
    close: Some('"'),
    reject: "",
    mode: BashTextMode::Quoted,
};
const SPAN_HEREDOC: BashSpan = BashSpan {
    open: None,
    close: None,
    reject: "",
    mode: BashTextMode::Quoted,
};
const SPAN_ARITHMETIC: BashSpan = BashSpan {
    open: Some('('),
    close: Some(')'),
    reject: ";#}",
    mode: BashTextMode::Arithmetic,
};
const SPAN_FOR_ARITHMETIC: BashSpan = BashSpan {
    open: Some('('),
    close: Some(')'),
    reject: "#}",
    mode: BashTextMode::Arithmetic,
};
const SPAN_BRACKET_ARITHMETIC: BashSpan = BashSpan {
    open: None,
    close: Some(']'),
    reject: ";|&<>()[\n'\"\\#",
    mode: BashTextMode::Arithmetic,
};
const SPAN_SUBSCRIPT: BashSpan = BashSpan {
    open: Some('['),
    close: Some(']'),
    reject: "\"}",
    mode: BashTextMode::Arithmetic,
};
const SPAN_QUOTED_SUBSCRIPT: BashSpan = BashSpan {
    open: Some('['),
    close: Some(']'),
    reject: "\"",
    mode: BashTextMode::Quoted,
};
const SPAN_ASSIGNMENT_SUBSCRIPT: BashSpan = BashSpan {
    open: Some('['),
    close: Some(']'),
    reject: " \t\n\r\x0b\x0c;&|<>()",
    mode: BashTextMode::Arithmetic,
};
const SPAN_ARITHMETIC_QUOTE: BashSpan = BashSpan {
    open: None,
    close: Some('\''),
    reject: "()[];\"}",
    mode: BashTextMode::Quoted,
};
const SPAN_ARITHMETIC_DOUBLE: BashSpan = BashSpan {
    open: None,
    close: Some('"'),
    reject: "()[];}",
    mode: BashTextMode::Quoted,
};
const SPAN_PARAMETER_QUOTE: BashSpan = BashSpan {
    open: None,
    close: Some('\''),
    reject: "\"}[]",
    mode: BashTextMode::Quoted,
};

enum UnitResult {
    None,
    Consumed(usize),
    Opaque(&'static str),
}

#[allow(clippy::too_many_arguments)]
fn scan_bash_unit(
    input: &JsText<'_>,
    index: usize,
    depth: usize,
    ctx: &mut BashContext,
    commands: &mut Vec<Command>,
    mode: BashTextMode,
    allow_bracket: bool,
    mut text: Option<&mut BashText>,
) -> UnitResult {
    let ch = input.char_at(index).unwrap_or('\0');
    let next = input.char_at(index + 1).unwrap_or('\0');
    if ch == '\\' {
        if mode == BashTextMode::Quoted && !matches!(next, '$' | '`' | '"' | '\\' | '\n') {
            return UnitResult::None;
        }
        if let Some(t) = text.as_deref_mut()
            && next != '\n'
            && index + 1 < input.len()
        {
            t.append(&input.slice(index + 1, index + 1 + next.len_utf16()));
        }
        return UnitResult::Consumed(index + next.len_utf16());
    }
    if ch == '$' && ctx.dialect() != Dialect::Bash && zsh_evaluates(input, index) {
        return UnitResult::Opaque("dynamic-execution");
    }
    if ch == '$'
        && ctx.dialect() != Dialect::Bash
        && matches!(mode, BashTextMode::Word | BashTextMode::Quoted)
        && let Some(bracket) = input.test_at(re_zsh_subscript(), index)
    {
        let mut subscript = BashText::default();
        let span = if mode == BashTextMode::Quoted {
            SPAN_QUOTED_SUBSCRIPT
        } else {
            SPAN_SUBSCRIPT
        };
        let end = match scan_bash_subscript(
            input,
            bracket,
            depth,
            ctx,
            commands,
            span,
            Some(&mut subscript),
        ) {
            Ok(e) => e,
            Err(r) => return UnitResult::Opaque(r),
        };
        if let Some(t) = text.as_deref_mut() {
            t.word.push_str(&input.slice(index, bracket));
            t.word.push_str(&subscript.word);
            t.word.push(']');
        }
        return UnitResult::Consumed(end);
    }
    let opener = if ch == '$' {
        match bash_operator(input, index, &["$$", "$((", "$(", "${", "$[", "$'", "$\""]) {
            Ok(op) => op,
            Err(r) => return UnitResult::Opaque(r),
        }
    } else if mode == BashTextMode::Word && matches!(ch, '<' | '>') {
        let ops: &[&str] = if ch == '<' { &["<("] } else { &[">("] };
        match bash_operator(input, index, ops) {
            Ok(op) => op,
            Err(r) => return UnitResult::Opaque(r),
        }
    } else {
        None
    };
    if opener == Some("$$") {
        let quote_start = input
            .test_at(re_line_cont(), index + 2)
            .unwrap_or(index + 2);
        if input.char_at(quote_start) == Some('\'') {
            let Some(next_quote) = input.index_of("'", quote_start + 1) else {
                return UnitResult::Opaque("unterminated-quote");
            };
            if input.slice(quote_start + 1, next_quote).contains('\\')
                && input.index_of("'", next_quote + 1).is_some()
            {
                return UnitResult::Opaque("unterminated-quote");
            }
        }
        if let Some(t) = text.as_deref_mut() {
            t.word.push_str("$$");
        }
        return UnitResult::Consumed(index + 1);
    }
    if mode == BashTextMode::Word && opener == Some("$'") {
        let (val, end) = match bash_ansi_quote(input, index + 1, ctx.dialect(), true) {
            Ok(q) => q,
            Err(r) => return UnitResult::Opaque(r),
        };
        let first_quote = input.index_of("'", index + 2);
        if first_quote != Some(end) {
            let fq = first_quote.unwrap_or(usize::MAX);
            let after_fq = if fq < input.len() {
                input.tail(fq + 1)
            } else {
                ""
            };
            let next_after_fq = if fq < input.len() {
                input.index_of("'", fq + 1)
            } else {
                None
            };
            let bad = (ctx.dialect() != Dialect::Bash
                && index >= 2
                && input.char_at(index - 2) == Some('$'))
                || (ctx.dialect() == Dialect::Posix
                    && (next_after_fq.is_some_and(|nq| nq < end)
                        || after_fq.contains(['#', '"', '\n'])
                        || after_fq.contains("\\'")));
            if bad {
                return UnitResult::Opaque("unterminated-quote");
            }
        }
        if let Some(t) = text.as_deref_mut() {
            t.append(&val);
        }
        return UnitResult::Consumed(end);
    }
    if mode == BashTextMode::Arithmetic && opener == Some("$'") {
        let (val, end) = match bash_ansi_quote(input, index + 1, ctx.dialect(), true) {
            Ok(q) => q,
            Err(_) => return UnitResult::Opaque("invalid-structure"),
        };
        if input.index_of("'", index + 2) != Some(end)
            || val.contains(['(', ')', '[', ']', ';', '"', '}'])
        {
            return UnitResult::Opaque("invalid-structure");
        }
        if let Some(t) = text.as_deref_mut() {
            t.append(&val);
        }
        return match scan_bash_span(
            input,
            index + 2,
            depth,
            ctx,
            commands,
            SPAN_ARITHMETIC_QUOTE,
            allow_bracket,
            text,
        ) {
            Ok(e) => UnitResult::Consumed(e),
            Err(r) => UnitResult::Opaque(r),
        };
    }
    if mode == BashTextMode::Word && ch == '\'' {
        let Some(end) = input.index_of("'", index + 1) else {
            return UnitResult::Opaque("unterminated-quote");
        };
        if let Some(t) = text.as_deref_mut() {
            t.append(&input.slice(index + 1, end));
        }
        return UnitResult::Consumed(end);
    }
    if mode == BashTextMode::Arithmetic && ch == '\'' {
        return match scan_bash_span(
            input,
            index + 1,
            depth,
            ctx,
            commands,
            SPAN_ARITHMETIC_QUOTE,
            allow_bracket,
            text,
        ) {
            Ok(e) => UnitResult::Consumed(e),
            Err(r) => UnitResult::Opaque(r),
        };
    }
    if mode == BashTextMode::Word && opener == Some("$\"") {
        return match scan_bash_span(
            input,
            index + 2,
            depth,
            ctx,
            commands,
            SPAN_DOUBLE,
            allow_bracket,
            text,
        ) {
            Ok(e) => UnitResult::Consumed(e),
            Err(r) => UnitResult::Opaque(r),
        };
    }
    if mode != BashTextMode::Quoted && ch == '"' {
        let span = if mode == BashTextMode::Arithmetic {
            SPAN_ARITHMETIC_DOUBLE
        } else {
            SPAN_DOUBLE
        };
        return match scan_bash_span(
            input,
            index + 1,
            depth,
            ctx,
            commands,
            span,
            allow_bracket,
            text,
        ) {
            Ok(e) => UnitResult::Consumed(e),
            Err(r) => UnitResult::Opaque(r),
        };
    }
    let end_res: Option<Result<usize, &'static str>> = if matches!(opener, Some("<(" | ">(")) {
        Some(scan_bash_nested(
            input,
            index + 2,
            depth,
            ctx,
            commands,
            BashClose::Paren,
            None,
        ))
    } else if (opener.is_some() && !matches!(opener, Some("$'" | "$\""))) || ch == '`' {
        Some(scan_bash_dollar_or_backtick(
            input,
            index,
            depth,
            ctx,
            commands,
            mode != BashTextMode::Word,
            allow_bracket,
            text.as_deref_mut(),
        ))
    } else {
        None
    };
    match end_res {
        None => {
            if ch == '$'
                && (next.is_ascii_alphanumeric()
                    || matches!(next, '_' | '@' | '*' | '#' | '?' | '$' | '!' | '-'))
            {
                if let Some(t) = text.as_deref_mut() {
                    t.word.push('$');
                }
                return UnitResult::Consumed(index);
            }
            UnitResult::None
        }
        Some(Err(r)) => UnitResult::Opaque(r),
        Some(Ok(end)) => {
            if let Some(t) = text {
                t.word.push_str(&input.slice(index, end + 1));
            }
            UnitResult::Consumed(end)
        }
    }
}

fn zsh_evaluates(input: &JsText<'_>, index: usize) -> bool {
    let mut at = index + 1;
    if input.starts_with(at, "{\\\n") {
        return true;
    }
    if input.char_at(at) == Some('{') && input.char_at(at + 1) == Some('(') {
        let Some(end) = input.test_at(re_zsh_safe_flags(), index) else {
            return true;
        };
        at = end;
    }
    if input.char_at(at) == Some('{') {
        at += 1;
    }
    input.test_at(re_zsh_glob_modifier(), at).is_some()
}

fn bash_evaluates_expansion(
    text: &BashText,
    evaluation: BashEvaluation,
    ctx: &mut BashContext,
) -> bool {
    let combined = format!("{} {}", text.literal, text.output);
    let has_expansion = re_is_match(re_bash_expansion(), &combined);
    let has_escape = re_is_match(re_bash_escape(), &combined);
    if has_expansion || has_escape || text.literal.contains(['$', '`']) {
        ctx.bound_dollar = true;
    }
    if has_expansion || has_escape || text.literal.contains(['(', '{', '`']) {
        ctx.bound_open = true;
    }
    if has_expansion
        || has_escape
        || !text.output.trim_matches(is_js_ws).is_empty()
        || combined.contains('[')
    {
        ctx.bound_bracket = true;
    }
    if evaluation == BashEvaluation::Deferred {
        return false;
    }
    if text.word.contains('[') || combined.contains('[') {
        ctx.sink_bracket = true;
    }
    let var_sink = if evaluation == BashEvaluation::Arithmetic {
        static R: OnceLock<Option<Regex>> = OnceLock::new();
        re_is_match(
            re_once(&R, r"[A-Za-z_]|(?:\$(?![?#!-]|\$(?!\[)))"),
            &text.word,
        )
    } else {
        text.word.contains('$') || combined.contains('[')
    };
    if var_sink {
        ctx.variable_sink = true;
    }
    if evaluation == BashEvaluation::Arithmetic {
        return has_expansion;
    }
    combined.contains('[') && has_expansion
}

fn scan_bash_subscript(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    ctx: &mut BashContext,
    commands: &mut Vec<Command>,
    span: BashSpan,
    text_opt: Option<&mut BashText>,
) -> Result<usize, &'static str> {
    let mut owned = BashText::default();
    let text = text_opt.unwrap_or(&mut owned);
    let end = scan_bash_span(input, start, depth, ctx, commands, span, false, Some(text))?;
    ctx.sink_bracket = true;
    if bash_evaluates_expansion(text, BashEvaluation::Arithmetic, ctx) {
        return Err("dynamic-execution");
    }
    Ok(end)
}

#[allow(clippy::too_many_arguments)]
fn scan_bash_span(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    ctx: &mut BashContext,
    commands: &mut Vec<Command>,
    span: BashSpan,
    allow_bracket: bool,
    mut text: Option<&mut BashText>,
) -> Result<usize, &'static str> {
    let mut nesting = 0usize;
    let mut index = start;
    while index < input.len() {
        ctx.remaining -= 1;
        if ctx.remaining < 0 {
            return Err("invalid-structure");
        }
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if span.close == Some(ch) && nesting == 0 {
            return Ok(index);
        }
        if span.reject.contains(ch)
            && !(ch == '#'
                && index > 0
                && input
                    .char_at(index - 1)
                    .is_some_and(|p| p.is_ascii_digit() || p == '$'))
        {
            return Err("invalid-structure");
        }
        if span.open == Some(ch) {
            nesting += 1;
            if nesting + depth > MAX_SUBSTITUTION_DEPTH {
                return Err("invalid-structure");
            }
        }
        if span.close == Some(ch) {
            nesting -= 1;
        }
        let unit = if span.open == Some(ch) || span.close == Some(ch) {
            UnitResult::None
        } else {
            scan_bash_unit(
                input,
                index,
                depth,
                ctx,
                commands,
                span.mode,
                allow_bracket,
                text.as_deref_mut(),
            )
        };
        match unit {
            UnitResult::Opaque(r) => return Err(r),
            UnitResult::Consumed(end) => {
                index = end + 1;
            }
            UnitResult::None => {
                let next_ch = input.char_at(index + 1);
                if ch == '\\'
                    && next_ch.is_some()
                    && (next_ch == span.open || next_ch == span.close)
                {
                    if let Some(t) = text.as_deref_mut() {
                        t.append(&input.slice(index, index + 2));
                    }
                    index += 2;
                } else {
                    if let Some(t) = text.as_deref_mut() {
                        t.append_char(ch);
                    }
                    let step = ch.len_utf16();
                    if step > 1 {
                        ctx.remaining -= (step - 1) as i64;
                    }
                    index += step;
                }
            }
        }
    }
    if span.close.is_some() {
        Err("unterminated-quote")
    } else {
        Ok(input.len())
    }
}

fn scan_bash_nested(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    ctx: &mut BashContext,
    commands: &mut Vec<Command>,
    close: BashClose,
    text: Option<&mut BashText>,
) -> Result<usize, &'static str> {
    let mut local_hd = Vec::new();
    match scan_bash(
        input,
        start,
        depth + 1,
        ctx,
        Some(close),
        &mut local_hd,
        false,
        text,
    ) {
        BashResult::Opaque(r) => Err(r),
        BashResult::Scanned {
            commands: nested_cmds,
            end,
        } => {
            commands.extend(nested_cmds);
            Ok(end)
        }
    }
}

fn bash_operator(
    input: &JsText<'_>,
    index: usize,
    operators: &[&'static str],
) -> Result<Option<&'static str>, &'static str> {
    let mut text = String::new();
    let mut cursor = index;
    while text.len() < 3 && cursor < input.len() {
        if input.starts_with(cursor, "\\\n") {
            cursor += 2;
        } else if let Some(ch) = input.char_at(cursor) {
            text.push(ch);
            cursor += ch.len_utf16();
        } else {
            break;
        }
    }
    let op = operators
        .iter()
        .copied()
        .find(|cand| text.starts_with(cand));
    if let Some(found) = op
        && !input.starts_with(index, found)
    {
        return Err("invalid-structure");
    }
    Ok(op)
}

#[allow(clippy::too_many_arguments)]
fn scan_bash_dollar_or_backtick(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    ctx: &mut BashContext,
    commands: &mut Vec<Command>,
    quoted: bool,
    allow_bracket: bool,
    text: Option<&mut BashText>,
) -> Result<usize, &'static str> {
    if depth >= MAX_SUBSTITUTION_DEPTH {
        return Err("command-substitution");
    }
    if input.char_at(start) == Some('`') {
        return scan_bash_backtick(input, start, depth + 1, ctx, commands, quoted, text);
    }
    if input.starts_with(start, "$((") {
        match scan_bash_arithmetic(input, start + 3, depth + 1, ctx, commands, SPAN_ARITHMETIC) {
            ArithResult::End(end) => return Ok(end),
            ArithResult::Opaque(r) => return Err(r),
            ArithResult::NotArith => {}
        }
    }
    if input.starts_with(start, "$(") {
        return scan_bash_nested(
            input,
            start + 2,
            depth,
            ctx,
            commands,
            BashClose::Paren,
            text,
        );
    }
    if let Some(nofork_end) = input.test_at(re_nofork_open(), start) {
        return scan_bash_nested(
            input,
            nofork_end,
            depth,
            ctx,
            commands,
            BashClose::Nofork,
            text,
        );
    }
    if input.starts_with(start, "${") {
        let mut parameter = BashText::default();
        let end = scan_bash_parameter(
            input,
            start + 2,
            depth + 1,
            ctx,
            commands,
            quoted,
            &mut parameter,
        )?;
        let indirect_bang = {
            static R: OnceLock<Option<Regex>> = OnceLock::new();
            input
                .test_at(re_once(&R, r"\A(?:\\\n)*!"), start + 2)
                .is_some()
        };
        let indirect_zsh = ctx.dialect() != Dialect::Bash
            && input.char_at(start + 2) == Some('(')
            && input
                .test_at(re_zsh_safe_flags(), start)
                .is_some_and(|flags_end| {
                    let inner = input.slice(start + 3, flags_end - 1);
                    let stripped = re_zsh_quoted_flag_arg()
                        .map(|r| r.replace_all(&inner, "").into_owned())
                        .unwrap_or(inner);
                    stripped.contains('P')
                });
        if indirect_bang || indirect_zsh {
            ctx.variable_sink = true;
            if bash_evaluates_expansion(&parameter, BashEvaluation::Binding, ctx) {
                return Err("dynamic-execution");
            }
        }
        if let Some(t) = text {
            t.literal.push_str(&parameter.literal);
            t.output.push_str(&parameter.output);
        }
        return Ok(end);
    }
    if !allow_bracket && ctx.dialect() == Dialect::Posix {
        return Err("command-substitution");
    }
    let mut expression = BashText::default();
    let end = scan_bash_span(
        input,
        start + 2,
        depth + 1,
        ctx,
        commands,
        SPAN_BRACKET_ARITHMETIC,
        true,
        Some(&mut expression),
    )?;
    if bash_evaluates_expansion(&expression, BashEvaluation::Arithmetic, ctx) {
        return Err("dynamic-execution");
    }
    Ok(end)
}

enum ArithResult {
    End(usize),
    NotArith,
    Opaque(&'static str),
}

fn scan_bash_arithmetic(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    ctx: &mut BashContext,
    commands: &mut Vec<Command>,
    span: BashSpan,
) -> ArithResult {
    let mut arithmetic = Vec::new();
    let mut text = BashText::default();
    let end = match scan_bash_span(
        input,
        start,
        depth,
        ctx,
        &mut arithmetic,
        span,
        true,
        Some(&mut text),
    ) {
        Ok(e) => e,
        Err(_) => return ArithResult::Opaque("invalid-structure"),
    };
    let close = match bash_operator(input, end, &["))"]) {
        Ok(op) => op,
        Err(r) => return ArithResult::Opaque(r),
    };
    if close.is_none() {
        return ArithResult::NotArith;
    }
    if bash_evaluates_expansion(&text, BashEvaluation::Arithmetic, ctx) {
        return ArithResult::Opaque("dynamic-execution");
    }
    commands.extend(arithmetic);
    ArithResult::End(end + 1)
}

fn scan_bash_backtick(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    ctx: &mut BashContext,
    commands: &mut Vec<Command>,
    quoted: bool,
    text: Option<&mut BashText>,
) -> Result<usize, &'static str> {
    let mut source = String::new();
    let mut index = start + 1;
    while index < input.len() {
        ctx.remaining -= 1;
        if ctx.remaining < 0 {
            return Err("invalid-structure");
        }
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if ch == '`' {
            let src_js = JsText::new(&source);
            let mut local_hd = Vec::new();
            return match scan_bash(&src_js, 0, depth, ctx, None, &mut local_hd, false, text) {
                BashResult::Opaque(_) => Err("command-substitution"),
                BashResult::Scanned {
                    commands: inner, ..
                } => {
                    commands.extend(inner);
                    Ok(index)
                }
            };
        }
        let next = input.char_at(index + 1).unwrap_or('\0');
        if ch == '\\' && (matches!(next, '$' | '`' | '\\' | '\n') || (quoted && next == '"')) {
            if next != '\n' {
                source.push(next);
            }
            index += 2;
            continue;
        }
        source.push(ch);
        let step = ch.len_utf16();
        if step > 1 {
            ctx.remaining -= (step - 1) as i64;
        }
        index += step;
    }
    Err("command-substitution")
}

fn scan_bash_parameter(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    ctx: &mut BashContext,
    commands: &mut Vec<Command>,
    quoted: bool,
    text: &mut BashText,
) -> Result<usize, &'static str> {
    let name_start = input.test_at(re_param_prefix(), start).unwrap_or(start);
    let mut colon: Option<usize> = input.test_at(re_param_name(), name_start);
    let name = match colon {
        Some(c) if c > name_start => input.slice(name_start, c).replace("\\\n", ""),
        _ => String::new(),
    };
    if ctx.dialect() != Dialect::Bash
        && (matches!(name.as_str(), "NULLCMD" | "READNULLCMD")
            || (matches!(
                name.as_str(),
                "functions"
                    | "dis_functions"
                    | "aliases"
                    | "dis_aliases"
                    | "galiases"
                    | "dis_galiases"
                    | "saliases"
                    | "dis_saliases"
                    | "options"
                    | "commands"
            ) && colon
                .and_then(|c| input.char_at(c))
                .is_some_and(|ch| matches!(ch, '[' | '=' | ':'))))
    {
        return Err("dynamic-execution");
    }
    if name == "PS4" {
        ctx.eval_sink = true;
    }
    let mut evaluation: Option<BashEvaluation> = None;
    let mut word_offset = 0usize;
    let mut literal_offset = 0usize;
    let mut index = start;
    while index < input.len() {
        ctx.remaining -= 1;
        if ctx.remaining < 0 {
            return Err("invalid-structure");
        }
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if ch == '}' {
            if let Some(eval) = evaluation {
                let sub_text = BashText {
                    word: text.word[word_offset..].to_owned(),
                    literal: text.literal[literal_offset..].to_owned(),
                    output: text.output.clone(),
                };
                if bash_evaluates_expansion(&sub_text, eval, ctx) {
                    return Err("dynamic-execution");
                }
            }
            return Ok(index);
        }
        if colon == Some(index) && evaluation.is_none() {
            let next_ch = input.char_at(index + 1).unwrap_or('\0');
            if ch == ':' && !matches!(next_ch, '-' | '=' | '?' | '+') {
                evaluation = Some(BashEvaluation::Arithmetic);
            }
            if ch == '=' || (ch == ':' && next_ch == '=') {
                evaluation = Some(BashEvaluation::Deferred);
            }
            if evaluation.is_some() {
                word_offset = text.word.len();
                literal_offset = text.literal.len();
            }
        }
        if ch == '@' && input.test_at(re_param_prompt(), index).is_some() {
            return Err("dynamic-execution");
        }
        if !quoted && ctx.dialect() != Dialect::Bash && ch == '(' && index > start {
            return Err("dynamic-execution");
        }
        if quoted && ch == '\'' && index > 0 && input.char_at(index - 1) == Some('$') {
            let (val, _) = bash_ansi_quote(input, index, ctx.dialect(), true)?;
            text.literal.push_str(&val);
        }
        let is_subscript = colon == Some(index) && ch == '[';
        let unit = if is_subscript {
            match scan_bash_subscript(input, index + 1, depth, ctx, commands, SPAN_SUBSCRIPT, None)
            {
                Ok(e) => UnitResult::Consumed(e),
                Err(r) => UnitResult::Opaque(r),
            }
        } else if quoted && ch == '\'' {
            match scan_bash_span(
                input,
                index + 1,
                depth,
                ctx,
                commands,
                SPAN_PARAMETER_QUOTE,
                false,
                Some(text),
            ) {
                Ok(e) => UnitResult::Consumed(e),
                Err(r) => UnitResult::Opaque(r),
            }
        } else if quoted && ch == '"' {
            match scan_bash_span(
                input,
                index + 1,
                depth,
                ctx,
                commands,
                SPAN_DOUBLE,
                false,
                Some(text),
            ) {
                Ok(e) => UnitResult::Consumed(e),
                Err(r) => UnitResult::Opaque(r),
            }
        } else {
            scan_bash_unit(
                input,
                index,
                depth,
                ctx,
                commands,
                if quoted {
                    BashTextMode::Quoted
                } else {
                    BashTextMode::Word
                },
                false,
                Some(text),
            )
        };
        match unit {
            UnitResult::Opaque(r) => return Err(r),
            UnitResult::Consumed(end) => {
                if quoted
                    && input.starts_with(index, "$(")
                    && input.slice(index, end + 1).contains('}')
                {
                    return Err("command-substitution");
                }
                if is_subscript || (index == name_start && input.starts_with(index, "${")) {
                    colon = Some(input.test_at(re_line_cont(), end + 1).unwrap_or(end + 1));
                }
                index = end + 1;
            }
            UnitResult::None => {
                text.append_char(ch);
                let step = ch.len_utf16();
                if step > 1 {
                    ctx.remaining -= (step - 1) as i64;
                }
                index += step;
            }
        }
    }
    Err("command-substitution")
}

fn scan_bash_conditional(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    ctx: &mut BashContext,
    commands: &mut Vec<Command>,
) -> Result<usize, &'static str> {
    let mut words: Vec<BashText> = Vec::new();
    let mut text = BashText::default();
    let mut word_started = false;
    let mut has_word = false;
    let mut paren_depth: usize = 0;
    let mut pattern_paren_depth: usize = 0;
    let mut index = start;
    while index < input.len() {
        ctx.remaining -= 1;
        if ctx.remaining < 0 {
            return Err("invalid-structure");
        }
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if ch == '\\' && input.char_at(index + 1) == Some('\n') {
            index += 2;
            continue;
        }
        if !word_started && has_word {
            words.push(std::mem::take(&mut text));
            has_word = false;
        }
        let close = if !word_started && ch == ']' {
            bash_operator(input, index, &["]]"])?
        } else {
            None
        };
        if close.is_some() && input.test_at(re_brace_close_ahead(), index + 2).is_some() {
            if paren_depth != 0 {
                return Err("invalid-structure");
            }
            for at in 0..words.len() {
                let prev = at
                    .checked_sub(1)
                    .and_then(|i| words.get(i))
                    .map(|w| w.word.as_str());
                let next = words.get(at + 1).map(|w| w.word.as_str());
                if prev == Some("-v")
                    && bash_evaluates_expansion(&words[at], BashEvaluation::Binding, ctx)
                {
                    return Err("dynamic-execution");
                }
                let is_arith = (ctx.dialect() != Dialect::Bash && prev == Some("-t"))
                    || prev.is_some_and(is_bash_arith_cmp)
                    || next.is_some_and(is_bash_arith_cmp);
                if is_arith && bash_evaluates_expansion(&words[at], BashEvaluation::Arithmetic, ctx)
                {
                    return Err("dynamic-execution");
                }
            }
            return Ok(index + 1);
        }
        if !word_started && ch == '#' {
            let Some(nl) = input.index_of("\n", index) else {
                return Err("invalid-structure");
            };
            index = nl + 1;
            continue;
        }
        if matches!(ch, ' ' | '\t' | '\n') {
            if pattern_paren_depth == 0 {
                word_started = false;
            }
            index += 1;
            continue;
        }
        if ch == ';' {
            return Err("invalid-structure");
        }
        if ch == '(' || ch == ')' {
            if ch == ')' && paren_depth == 0 {
                return Err("invalid-structure");
            }
            let in_pattern = pattern_paren_depth > 0
                || (ch == '('
                    && matches!(
                        words.last().map(|w| w.word.as_str()),
                        Some("=" | "==" | "!=" | "=~")
                    ));
            if ch == '(' {
                paren_depth += 1;
            } else {
                paren_depth -= 1;
            }
            if in_pattern {
                if ch == '(' {
                    pattern_paren_depth += 1;
                } else {
                    pattern_paren_depth -= 1;
                }
                word_started = true;
                has_word = true;
                text.append_char(ch);
                index += 1;
                continue;
            }
            if has_word {
                words.push(std::mem::take(&mut text));
                has_word = false;
            }
            words.push(BashText {
                word: ch.to_string(),
                literal: String::new(),
                output: String::new(),
            });
            word_started = false;
            index += 1;
            continue;
        }
        match scan_bash_unit(
            input,
            index,
            depth,
            ctx,
            commands,
            BashTextMode::Word,
            true,
            Some(&mut text),
        ) {
            UnitResult::Opaque(r) => return Err(r),
            UnitResult::Consumed(end) => {
                word_started = true;
                has_word = true;
                index = end + 1;
            }
            UnitResult::None => {
                if pattern_paren_depth == 0 && matches!(ch, '&' | '|' | '<' | '>') {
                    if has_word {
                        words.push(std::mem::take(&mut text));
                        has_word = false;
                    }
                    words.push(BashText {
                        word: ch.to_string(),
                        literal: String::new(),
                        output: String::new(),
                    });
                    word_started = false;
                    index += 1;
                    continue;
                }
                word_started = true;
                has_word = true;
                text.append_char(ch);
                let step = ch.len_utf16();
                if step > 1 {
                    ctx.remaining -= (step - 1) as i64;
                }
                index += step;
            }
        }
    }
    Err("invalid-structure")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArrayOrPatternMode {
    Array,
    Pattern,
}

fn scan_bash_array_or_pattern(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    ctx: &mut BashContext,
    commands: &mut Vec<Command>,
    mode: ArrayOrPatternMode,
) -> Result<usize, &'static str> {
    if depth > MAX_SUBSTITUTION_DEPTH {
        return Err("command-substitution");
    }
    let mut text = (mode == ArrayOrPatternMode::Array).then(BashText::default);
    let mut word_started = false;
    let mut index = start + 1;
    while index < input.len() {
        ctx.remaining -= 1;
        if ctx.remaining < 0 {
            return Err("invalid-structure");
        }
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if ch == '\\' && input.char_at(index + 1) == Some('\n') {
            index += 2;
            continue;
        }
        if let Some(t) = text.as_mut()
            && matches!(ch, ')' | ' ' | '\t' | '\n')
        {
            bash_evaluates_expansion(t, BashEvaluation::Deferred, ctx);
            t.literal.clear();
            t.output.clear();
        }
        if ch == ')' {
            return Ok(index);
        }
        if mode == ArrayOrPatternMode::Array && !word_started && ch == '#' {
            let Some(nl) = input.index_of("\n", index) else {
                return Err("command-substitution");
            };
            index = nl + 1;
            continue;
        }
        if matches!(ch, ' ' | '\t') || (mode == ArrayOrPatternMode::Array && ch == '\n') {
            word_started = false;
            index += 1;
            continue;
        }
        if mode == ArrayOrPatternMode::Array
            && word_started
            && ch == '('
            && ctx.dialect() == Dialect::Zsh
            && let Some(end_excl) = input.test_at(re_zsh_glob_qualifier(), index)
        {
            if let Some(t) = text.as_mut() {
                t.literal.push_str(&input.slice(index, end_excl));
            }
            index = end_excl;
            continue;
        }
        if matches!(ch, '\n' | ';' | '&')
            || (mode == ArrayOrPatternMode::Array && matches!(ch, '|' | '('))
        {
            return Err("command-substitution");
        }
        word_started = true;
        let unit = if mode == ArrayOrPatternMode::Array
            && ch == '='
            && input.char_at(index + 1) == Some('(')
        {
            match scan_bash_nested(
                input,
                index + 2,
                depth,
                ctx,
                commands,
                BashClose::Paren,
                None,
            ) {
                Ok(e) => UnitResult::Consumed(e),
                Err(r) => UnitResult::Opaque(r),
            }
        } else if ch == '(' {
            match scan_bash_array_or_pattern(input, index, depth + 1, ctx, commands, mode) {
                Ok(e) => UnitResult::Consumed(e),
                Err(r) => UnitResult::Opaque(r),
            }
        } else if ch == '[' {
            match scan_bash_subscript(input, index + 1, depth, ctx, commands, SPAN_SUBSCRIPT, None)
            {
                Ok(e) => UnitResult::Consumed(e),
                Err(r) => UnitResult::Opaque(r),
            }
        } else {
            scan_bash_unit(
                input,
                index,
                depth,
                ctx,
                commands,
                BashTextMode::Word,
                false,
                text.as_mut(),
            )
        };
        match unit {
            UnitResult::Opaque(r) => return Err(r),
            UnitResult::Consumed(end) => {
                index = end + 1;
            }
            UnitResult::None => {
                if let Some(t) = text.as_mut() {
                    t.literal.push(ch);
                }
                let step = ch.len_utf16();
                if step > 1 {
                    ctx.remaining -= (step - 1) as i64;
                }
                index += step;
            }
        }
    }
    Err("command-substitution")
}

fn bash_ansi_quote(
    input: &JsText<'_>,
    start: usize,
    dialect: Dialect,
    allow_unicode: bool,
) -> Result<(String, usize), &'static str> {
    let mut value = String::new();
    let mut index = start + 1;
    while index < input.len() {
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if ch == '\'' {
            return Ok((value, index));
        }
        if ch != '\\' {
            value.push(ch);
            index += ch.len_utf16();
            continue;
        }
        index += 1;
        let Some(escaped) = input.char_at(index) else {
            break;
        };
        if let Some(mapped) = bash_ansi_escape(escaped) {
            value.push(mapped);
            index += 1;
            continue;
        }
        let digits: Option<(String, bool)> = if escaped == 'x' {
            let s = input.slice(index + 1, (index + 3).min(input.len()));
            let d: String = s.chars().take_while(char::is_ascii_hexdigit).collect();
            (!d.is_empty()).then_some((d, false))
        } else if allow_unicode && escaped == 'u' {
            let s = input.slice(index + 1, (index + 5).min(input.len()));
            let d: String = s.chars().take_while(char::is_ascii_hexdigit).collect();
            (!d.is_empty()).then_some((d, false))
        } else if allow_unicode && escaped == 'U' {
            let s = input.slice(index + 1, (index + 9).min(input.len()));
            let d: String = s.chars().take_while(char::is_ascii_hexdigit).collect();
            (!d.is_empty()).then_some((d, false))
        } else if matches!(escaped, '0'..='7') {
            let s = input.slice(index, (index + 3).min(input.len()));
            let d: String = s.chars().take_while(|c| matches!(c, '0'..='7')).collect();
            (!d.is_empty()).then_some((d, true))
        } else {
            None
        };
        if let Some((d, octal)) = digits {
            let point = u32::from_str_radix(&d, if octal { 8 } else { 16 }).unwrap_or(0);
            if point == 0 || point > 0x10ffff || (0xd800..=0xdfff).contains(&point) {
                return Err("unsupported-escape");
            }
            if let Some(cp) = char::from_u32(point) {
                value.push(cp);
            }
            index += if octal { d.len() } else { d.len() + 1 };
            continue;
        }
        if dialect == Dialect::Posix
            || (dialect == Dialect::Bash
                && (escaped == 'c' || (!allow_unicode && matches!(escaped, 'u' | 'U'))))
            || (dialect == Dialect::Zsh && matches!(escaped, 'C' | 'M' | 'x' | 'u' | 'U'))
        {
            return Err("unsupported-escape");
        }
        if dialect == Dialect::Bash {
            value.push('\\');
        }
        value.push(escaped);
        index += escaped.len_utf16();
    }
    Err("unterminated-quote")
}

fn bash_heredoc_delimiter(
    input: &JsText<'_>,
    start: usize,
    tabs: bool,
    dialect: Dialect,
) -> Option<(BashHeredoc, usize)> {
    let mut delimiter = String::new();
    let mut dash_delimiter: Option<String> = None;
    let mut quoted = false;
    let mut quote: Option<char> = None;
    let mut end = start;
    let mut started = false;
    let mut index = start;
    while index < input.len() {
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if !started && matches!(ch, ' ' | '\t') {
            index += 1;
            continue;
        }
        if !started && ch == '#' {
            return None;
        }
        if quote.is_none()
            && matches!(
                ch,
                ' ' | '\t' | '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>'
            )
        {
            return started.then_some((
                BashHeredoc {
                    delimiter,
                    dash_delimiter,
                    quoted,
                    tabs,
                    binding: None,
                    owned: false,
                    command_idx: None,
                    start: None,
                },
                end,
            ));
        }
        if quote.is_none() && ch == '$' && input.starts_with(index + 1, "\\\n") {
            return None;
        }
        if quote.is_none() && input.starts_with(index, "$'") {
            let Ok((lit_val, lit_end)) = bash_ansi_quote(input, index + 1, dialect, false) else {
                return None;
            };
            if input.index_of("'", index + 2) != Some(lit_end) {
                return None;
            }
            let base = dash_delimiter.as_deref().unwrap_or(&delimiter);
            dash_delimiter = Some(format!("{base}${}", input.slice(index + 2, lit_end)));
            delimiter.push_str(&lit_val);
            quoted = true;
            started = true;
            end = lit_end;
            index = lit_end + 1;
            continue;
        }
        if quote.is_none() && input.starts_with(index, "$\"") {
            return None;
        }
        if quote == Some(ch) {
            quote = None;
            end = index;
            index += 1;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            let next = input.char_at(index + 1)?;
            if next == '\n' {
                index += 2;
                continue;
            }
            if quote.is_none() || matches!(next, '$' | '`' | '"' | '\\') {
                quoted = true;
                started = true;
                let escaped = next;
                if let Some(dd) = dash_delimiter.as_mut() {
                    dd.push(escaped);
                }
                delimiter.push(escaped);
                end = index + escaped.len_utf16();
                index = end + 1;
                continue;
            }
        }
        if quote.is_none() && matches!(ch, '\'' | '"') {
            quote = Some(ch);
            quoted = true;
            started = true;
            end = index;
            index += 1;
            continue;
        }
        if let Some(dd) = dash_delimiter.as_mut() {
            dd.push(ch);
        }
        delimiter.push(ch);
        started = true;
        let step = ch.len_utf16();
        end = index + step - 1;
        index += step;
    }
    (started && quote.is_none()).then_some((
        BashHeredoc {
            delimiter,
            dash_delimiter,
            quoted,
            tabs,
            binding: None,
            owned: false,
            command_idx: None,
            start: None,
        },
        end,
    ))
}

fn bash_heredoc(
    input: &JsText<'_>,
    mut start: usize,
    delim: &BashHeredoc,
) -> Option<(String, usize)> {
    let body_start = start;
    let mut line_start = start;
    let mut line = String::new();
    let mut backslashes = 0usize;
    let mut index = start;
    while index <= input.len() {
        if index < input.len() && input.char_at(index) != Some('\n') {
            index += input.char_at(index).map_or(1, char::len_utf16);
            continue;
        }
        let raw_line = input.slice(start, index);
        let text: &str = if delim.tabs && start == line_start {
            raw_line.trim_start_matches('\t')
        } else {
            &raw_line
        };
        let run = text.bytes().rev().take_while(|&b| b == b'\\').count();
        backslashes = if run == text.len() {
            backslashes + run
        } else {
            run
        };
        let continued = !delim.quoted && backslashes % 2 == 1 && index < input.len();
        let max_len = delim
            .delimiter
            .len()
            .max(delim.dash_delimiter.as_ref().map_or(0, String::len));
        if line.len() <= max_len {
            if continued {
                line.push_str(&text[..text.len().saturating_sub(1)]);
            } else {
                line.push_str(text);
            }
        }
        if continued {
            backslashes -= 1;
            start = index + 1;
            index += 1;
            continue;
        }
        if delim.dash_delimiter.as_deref() == Some(line.as_str()) {
            return None;
        }
        if line == delim.delimiter {
            if start > line_start && input.tail(index + 1).contains(&delim.delimiter) {
                return None;
            }
            return Some((input.slice(body_start, line_start), index));
        }
        line.clear();
        backslashes = 0;
        start = index + 1;
        line_start = start;
        index += 1;
    }
    None
}

// ---------------------------------------------------------------------------
// PowerShell scanner (`scanPowerShell` from `shell/scan.ts`)
// ---------------------------------------------------------------------------

fn re_ps_stop_parsing() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    let pat = format!(
        r"\A--%(?=\z|[{ws};|&(){{}}])",
        ws = &JS_WS_CLASS[1..JS_WS_CLASS.len() - 1]
    );
    re_once(&R, &pat)
}

fn re_ps_parameter_colon() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A-[\p{L}\p{Nl}_?][\p{L}\p{Nl}0-9_?-]*:\z")
}

fn re_ps_merge_redirect() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A[0-9]>&")
}

fn re_ps_label() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    let ws = &JS_WS_CLASS[1..JS_WS_CLASS.len() - 1];
    let pat = format!(
        r"\A(?i::[A-Za-z_][A-Za-z0-9_]*(?=[{ws}]*(?:while|for|foreach|do|switch)(?=\z|[{ws}&(),;{{|}}])))"
    );
    re_once(&R, &pat)
}

fn re_ps_keyword() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    let ws = &JS_WS_CLASS[1..JS_WS_CLASS.len() - 1];
    let pat = format!(r"\A[A-Za-z]+(?=\z|[{ws}&(),;{{|}}])");
    re_once(&R, &pat)
}

fn re_ps_foreach() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    let ws = &JS_WS_CLASS[1..JS_WS_CLASS.len() - 1];
    let pat = format!(r"\A(?i:foreach)[{ws}]*\(");
    re_once(&R, &pat)
}

fn re_ps_param() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    let ws = &JS_WS_CLASS[1..JS_WS_CLASS.len() - 1];
    let pat = format!(r"\A(?i:param)[{ws}]*\(");
    re_once(&R, &pat)
}

fn re_ps_in() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    let ws = &JS_WS_CLASS[1..JS_WS_CLASS.len() - 1];
    let pat = format!(r"\A(?i:in)(?=\z|[{ws}&(),;{{|}}])");
    re_once(&R, &pat)
}

fn re_ps_at_opener() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r#"\A[({'\"\p{L}\p{Nl}0-9_?]"#)
}

fn re_ps_indexable_var() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(
        &R,
        r"\A(?::[\p{L}\p{Nl}0-9_?]+|[\p{L}\p{Nl}0-9_][\p{L}\p{Nl}0-9_?]*)",
    )
}

fn re_ps_here_header() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    let pat = format!(r#"\A@['"]{JS_NON_NL_WS_CLASS}*(?:\r\n|\r|\n)"#);
    re_once(&R, &pat)
}

fn re_ps_unicode_escape() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A(?i:u\{([0-9a-f]{1,6})\})")
}

fn re_ps_bracket_type() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_once(&R, r"\A[\p{L}\p{Nl}_][\p{L}\p{Nl}0-9_.#+`\\]*\z")
}

fn re_ps_expression() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    let ws = &JS_WS_CLASS[1..JS_WS_CLASS.len() - 1];
    let pat = format!(
        r"\A(?i:(?:!*(?:\+\+|--|[+-])?\$(?:\{{|(?:\?|\$|\^)(?=\z|[{ws};|&(){{}},#>])|:[\p{{L}}\p{{Nl}}0-9_?]+|[\p{{L}}\p{{Nl}}0-9_][\p{{L}}\p{{Nl}}0-9_?]*(?::[\p{{L}}\p{{Nl}}0-9_?]+)?)|!(?![\p{{L}}\p{{Nl}}_.0-9])|\+(?![=\p{{L}}\p{{Nl}}_.0-9])|--(?!=)|-(?![=\p{{L}}\p{{Nl}}0-9_?.])|,(?![{ws}]*\z)|!*[+-]?(?:0[xX][0-9a-fA-F]+|0[bB][01]+|(?:[0-9]+(?:\.(?!\.)[0-9]*|(?!\.(?!\.)))|\.[0-9]+)(?:[eE][+-]?[0-9]+)?)(?:[dDlLnN]|[uU][sSyYlL]?|[sSyY])?(?:[kKmMgGtTpP][bB])?(?=\z|[{ws}!#%&()*+,\-/.;<=>\]|{{}}])|-(?:not|bnot|join|[ic]?split)(?![\p{{L}}\p{{Nl}}])))"
    );
    re_once(&R, &pat)
}

fn is_ps_member_char(s: &str) -> bool {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re_is_match(re_once(&R, r"[\p{L}\p{Nl}0-9_]"), s)
}

fn is_ps_var_char(c: char) -> bool {
    if c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '?') {
        return true;
    }
    if c.is_ascii() {
        return false;
    }
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    let mut buf = [0u8; 4];
    re_is_match(
        re_once(&R, r"\A[\p{L}\p{Nl}0-9_:?]\z"),
        c.encode_utf8(&mut buf),
    )
}

fn is_ps_member_single(c: char) -> bool {
    if c.is_ascii_alphanumeric() || c == '_' {
        return true;
    }
    if c.is_ascii() {
        return false;
    }
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    let mut buf = [0u8; 4];
    re_is_match(
        re_once(&R, r"\A[\p{L}\p{Nl}0-9_]\z"),
        c.encode_utf8(&mut buf),
    )
}

fn ps_escape_char(c: char) -> char {
    match c {
        '0' => '\0',
        'a' => '\x07',
        'b' => '\x08',
        'e' => '\x1b',
        'f' => '\x0c',
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'v' => '\x0b',
        other => other,
    }
}

/// Port of `scanPowerShell` (`shell/scan.ts`).
pub fn scan_power_shell(input: String) -> Result<serde_json::Value, String> {
    Ok(scan_power_shell_impl(&input).to_value())
}

fn scan_power_shell_impl(input: &str) -> ScanResult {
    let text = JsText::new(input);
    if text.len() > MAX_INPUT_LENGTH {
        return ScanResult::Opaque("invalid-structure");
    }
    if input.chars().any(|c| {
        matches!(
            c,
            '\0' | '\u{0085}' | '\u{2013}'..='\u{2015}' | '\u{2018}'..='\u{201e}' | '\u{feff}'
        )
    }) {
        return ScanResult::Opaque("invalid-structure");
    }
    let mut budget = INITIAL_BUDGET;
    match scan_power_shell_list(&text, 0, 0, &mut budget, None, PsHash::False, None) {
        BashResult::Opaque(r) => ScanResult::Opaque(r),
        BashResult::Scanned { commands, .. } => ScanResult::Scanned(commands),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PsClause {
    Member,
    Block,
    If,
    Try,
    Clause,
    Switch,
    Paren,
    Do,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PsAfter {
    Do,
    If,
    Try,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PsIndexable {
    None,
    Variable,
    Closed,
    Member,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PsHash {
    False,
    True,
    Clause,
    Switch,
}

#[allow(unused_assignments)]
fn scan_power_shell_list(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    budget: &mut i64,
    close: Option<char>,
    hash: PsHash,
    skipped: Option<&HashSet<usize>>,
) -> BashResult {
    if depth >= MAX_SUBSTITUTION_DEPTH || *budget < 0 {
        return BashResult::Opaque("invalid-structure");
    }
    let mut commands: Vec<Command> = Vec::new();
    let mut nested_commands: Vec<Command> = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut raw_words: Vec<String> = Vec::new();
    let mut word_ends: Vec<usize> = Vec::new();
    let initial_expression = matches!(hash, PsHash::True | PsHash::Clause);
    let initial_clause = if matches!(hash, PsHash::Clause | PsHash::Switch) {
        Some(PsClause::Member)
    } else {
        None
    };
    let mut segment = start;
    let mut word = String::new();
    let mut started = false;
    let mut word_start = start;
    let mut quote: Option<char> = None;
    let mut standalone = false;
    let mut expression = initial_expression;
    let mut clause: Option<PsClause> = initial_clause;
    let mut after: Option<PsAfter> = None;
    let mut indexable = PsIndexable::None;
    let mut member_chain_start: Option<usize> = None;
    let mut has_member_access = false;
    let mut has_file_redirect = false;
    let mut stop_parsing = false;
    let mut command_end = start;
    let mut statement_head = true;
    let mut invalid = false;
    let mut redirect_target = false;
    let mut dangling = false;
    let mut invocation = false;

    macro_rules! prev_word {
        () => {
            if started {
                word.as_str()
            } else {
                words.last().map(String::as_str).unwrap_or("")
            }
        };
    }
    macro_rules! after_member_op {
        () => {
            indexable == PsIndexable::Member && prev_word!().ends_with(['.', ':'])
        };
    }
    macro_rules! reset_member {
        () => {
            indexable = PsIndexable::None;
            member_chain_start = None;
            has_member_access = false;
        };
    }
    macro_rules! finish_word {
        ($end:expr) => {{
            let end_pos: usize = $end;
            if started {
                if word == "--%"
                    && !words.is_empty()
                    && !expression
                    && clause.is_none()
                    && !redirect_target
                    && !matches!(input.char_at(word_start), Some('\'' | '"'))
                    && !raw_words.last().is_some_and(|w| w.ends_with(','))
                    && !re_is_match(
                        re_ps_parameter_colon(),
                        raw_words.last().map(String::as_str).unwrap_or(""),
                    )
                {
                    stop_parsing = true;
                }
                if !redirect_target {
                    if words.is_empty() && !invocation {
                        segment = word_start;
                    }
                    words.push(word.clone());
                    raw_words.push(input.slice(word_start, end_pos));
                    word_ends.push(end_pos);
                    dangling = false;
                }
                command_end = end_pos;
                redirect_target = false;
                word.clear();
                started = false;
            }
        }};
    }
    macro_rules! finish_command {
        ($end:expr, $required:expr) => {{
            let end_pos: usize = $end;
            let required: bool = $required;
            finish_word!(end_pos);
            if !words.is_empty() && ((!expression && clause.is_none()) || has_file_redirect) {
                let res = input
                    .slice(segment, command_end)
                    .trim_end_matches(is_js_ws)
                    .to_owned();
                commands.push(Command {
                    resource: res,
                    words: words.clone(),
                    raw_words: raw_words.clone(),
                    word_ends: Some(word_ends.iter().map(|&v| v - segment).collect()),
                    statement_head: statement_head
                        && !invocation
                        && !expression
                        && clause.is_none(),
                    declaration: false,
                    redirect_word_count: None,
                    redirect_prefix_end: None,
                });
            } else if (!expression && clause.is_none() && invocation)
                || (required && words.is_empty() && nested_commands.is_empty())
                || (clause.is_some() && clause != Some(PsClause::Member))
            {
                invalid = true;
            }
            if redirect_target {
                invalid = true;
            }
            commands.append(&mut nested_commands);
            words.clear();
            raw_words.clear();
            word_ends.clear();
            redirect_target = false;
            has_file_redirect = false;
            invocation = false;
            expression = initial_expression;
            clause = initial_clause;
            after = None;
            reset_member!();
            stop_parsing = false;
        }};
    }

    let mut index = start;
    while index < input.len() {
        *budget -= 1;
        if *budget < 0 {
            return BashResult::Opaque("invalid-structure");
        }
        if skipped.is_some_and(|s| s.contains(&index)) {
            index += 1;
            continue;
        }
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        let in_expression = expression && !redirect_target;
        let at_boundary = !started || (!in_expression && word.ends_with(','));
        if !started {
            word_start = index;
        }
        if stop_parsing {
            let stop = power_shell_stop_parsing(input, index, skipped);
            let slice = input.slice(index, stop);
            let trimmed = slice.trim_matches(is_js_ws);
            if !trimmed.is_empty() {
                let leading_bytes = slice.len() - slice.trim_start_matches(is_js_ws).len();
                let leading_u16 = slice[..leading_bytes].encode_utf16().count();
                word_start = index + leading_u16;
                word = trimmed.to_owned();
                started = true;
                let text_u16 = trimmed.encode_utf16().count();
                finish_word!(word_start + text_u16);
            }
            stop_parsing = false;
            index = stop;
            continue;
        }
        if let Some(q) = quote {
            let mut next_quote = index + 1;
            while skipped.is_some_and(|s| s.contains(&next_quote)) {
                next_quote += 1;
            }
            if ch == q && input.char_at(next_quote) == Some(q) {
                word.push(q);
                index = next_quote + 1;
            } else if ch == q {
                quote = None;
                if standalone {
                    finish_word!(index + 1);
                    indexable = PsIndexable::Closed;
                }
                index += 1;
            } else if q == '"' && ch == '`' {
                let Some((val, end)) = power_shell_escape(input, index, false, skipped) else {
                    return BashResult::Opaque("unterminated-escape");
                };
                word.push_str(&val);
                index = end + 1;
            } else if q == '"' && ch == '$' && input.char_at(index + 1) == Some('{') {
                let Some(end) = power_shell_braced_variable(input, index, skipped) else {
                    return BashResult::Opaque("invalid-structure");
                };
                word.push_str(&input.slice(index, end + 1));
                index = end + 1;
            } else if q == '"' && ch == '$' && input.char_at(index + 1) == Some('(') {
                let Some((sub_skipped, sub_raw_end)) =
                    power_shell_sub_expression(input, index + 2, false, budget, skipped)
                else {
                    return BashResult::Opaque("invalid-structure");
                };
                let res = scan_power_shell_list(
                    input,
                    index + 2,
                    depth + 1,
                    budget,
                    Some(')'),
                    PsHash::False,
                    Some(&sub_skipped),
                );
                let (sub_cmds, sub_end) = match res {
                    BashResult::Opaque(r) => return BashResult::Opaque(r),
                    BashResult::Scanned { commands, end } => (commands, end),
                };
                nested_commands.extend(sub_cmds);
                let end = sub_raw_end.filter(|&r| r > sub_end).unwrap_or(sub_end);
                word.push_str(&input.slice(index, end + 1));
                index = end + 1;
            } else {
                word.push(ch);
                let step = ch.len_utf16();
                if step > 1 {
                    *budget -= (step - 1) as i64;
                }
                index += step;
            }
            continue;
        }
        if ch == '\'' || ch == '"' {
            if !started && words.is_empty() && !invocation {
                expression = true;
            }
            quote = Some(ch);
            let dynamic_member = after_member_op!();
            standalone = at_boundary || (expression && !redirect_target) || dynamic_member;
            if dynamic_member {
                has_member_access = true;
            } else if standalone {
                member_chain_start = Some(index);
                has_member_access = false;
            } else {
                reset_member!();
            }
            started = true;
            index += 1;
            continue;
        }
        if ch == '`' {
            let Some((val, end)) =
                power_shell_escape(input, index, at_boundary || in_expression, skipped)
            else {
                return BashResult::Opaque("unterminated-escape");
            };
            let raw_space = input.char_at(index + 1).is_some_and(is_js_ws);
            if (in_expression || at_boundary) && started && raw_space {
                finish_word!(index);
            } else if !at_boundary || !raw_space {
                started = true;
                if !(indexable == PsIndexable::Member && is_ps_member_char(&val)) {
                    reset_member!();
                }
                word.push_str(&val);
            }
            index = end + 1;
            continue;
        }
        if !started
            && !words.is_empty()
            && !expression
            && clause.is_none()
            && !redirect_target
            && input.test_at(re_ps_stop_parsing(), index).is_some()
        {
            word = "--%".to_owned();
            started = true;
            finish_word!(index + 3);
            index += 3;
            continue;
        }
        if ch == '<'
            && input.char_at(index + 1) == Some('#')
            && (at_boundary || in_expression || indexable == PsIndexable::Member)
        {
            let member_op = after_member_op!();
            if started {
                finish_word!(index);
            }
            let Some(end) = input.index_of("#>", index + 2) else {
                return BashResult::Opaque("invalid-structure");
            };
            if !member_op {
                reset_member!();
            }
            index = end + 2;
            continue;
        }
        if ch == '#'
            && (at_boundary
                || indexable == PsIndexable::Member
                || (in_expression
                    && !(close == Some(']') && re_is_match(re_ps_bracket_type(), &word))))
        {
            let prev_comma = prev_word!().ends_with(',');
            let member_op = after_member_op!();
            if (clause.is_some() && clause != Some(PsClause::Member)) || prev_comma || member_op {
                finish_word!(index);
            } else if !words.is_empty() || started || invocation {
                finish_command!(index, false);
            }
            statement_head = !dangling;
            let nl = match (input.index_of("\n", index), input.index_of("\r", index)) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            let Some(newline) = nl else {
                index = input.len();
                break;
            };
            index = if input.char_at(newline) == Some('\r')
                && input.char_at(newline + 1) == Some('\n')
            {
                newline + 2
            } else {
                newline + 1
            };
            continue;
        }
        if in_expression
            && started
            && (ch == '>' || (ch == '*' && input.char_at(index + 1) == Some('>')))
        {
            finish_word!(index);
        }
        let redirect = if !started
            && (ch == '>'
                || ch == '*'
                || (ch.is_ascii_digit()
                    && (!words.is_empty()
                        || input.test_at(re_ps_merge_redirect(), index).is_some())))
        {
            power_shell_redirect(input, index)
        } else {
            PsRedir::None
        };
        match redirect {
            PsRedir::Invalid => return BashResult::Opaque("invalid-redirect"),
            PsRedir::Valid(redir_str) => {
                if redirect_target
                    || words.is_empty()
                    || (clause.is_some() && clause != Some(PsClause::Member))
                {
                    return BashResult::Opaque("invalid-redirect");
                }
                redirect_target = !redir_str.contains('&');
                if redirect_target {
                    has_file_redirect = true;
                }
                reset_member!();
                index += redir_str.len();
                command_end = index;
                continue;
            }
            PsRedir::None => {}
        }
        if !started
            && words.is_empty()
            && !invocation
            && !expression
            && clause.is_none()
            && ch == ':'
            && let Some((_, end)) = input.match_at(re_ps_label(), index)
        {
            index = end;
            continue;
        }
        if !started
            && !invocation
            && clause.is_none()
            && (if words.is_empty() {
                !expression
            } else {
                words.iter().all(|item| item.starts_with('['))
            })
            && ch.is_ascii_alphabetic()
            && let Some((kw_raw, kw_end)) = input.match_at(re_ps_keyword(), index)
        {
            let kw = kw_raw.to_ascii_lowercase();
            let is_clause_kw = if !words.is_empty() {
                (kw == "param" && input.test_at(re_ps_param(), index).is_some())
                    || matches!(kw.as_str(), "class" | "enum")
            } else {
                (kw == "param" && input.test_at(re_ps_param(), index).is_some())
                    || (kw == "foreach" && input.test_at(re_ps_foreach(), index).is_some())
                    || (kw == "until" && after == Some(PsAfter::Do))
                    || (matches!(kw.as_str(), "else" | "elseif") && after == Some(PsAfter::If))
                    || (matches!(kw.as_str(), "catch" | "finally") && after == Some(PsAfter::Try))
                    || matches!(
                        kw.as_str(),
                        "if" | "for"
                            | "while"
                            | "do"
                            | "switch"
                            | "function"
                            | "filter"
                            | "workflow"
                            | "parallel"
                            | "sequence"
                            | "configuration"
                            | "try"
                            | "begin"
                            | "process"
                            | "end"
                            | "clean"
                            | "trap"
                            | "class"
                            | "enum"
                            | "data"
                            | "dynamicparam"
                            | "using"
                            | "break"
                            | "continue"
                    )
            };
            if is_clause_kw {
                expression = matches!(kw.as_str(), "class" | "enum" | "break" | "continue");
                clause = Some(match kw.as_str() {
                    "using" | "break" | "continue" => PsClause::Member,
                    "param" | "until" => PsClause::Paren,
                    "while" if after == Some(PsAfter::Do) => PsClause::Paren,
                    "do" => PsClause::Do,
                    "if" | "elseif" => PsClause::If,
                    "try" | "catch" => PsClause::Try,
                    "switch" => PsClause::Switch,
                    "class" | "enum" => PsClause::Clause,
                    _ => PsClause::Block,
                });
                after = None;
                index = kw_end;
                continue;
            }
            if words.is_empty() && matches!(kw.as_str(), "return" | "throw" | "exit") {
                after = None;
                index = kw_end;
                continue;
            }
        }
        let assign = in_expression
            && clause.is_none()
            && (ch == '='
                || (matches!(ch, '-' | '+' | '*' | '/' | '%')
                    && input.char_at(index + 1) == Some('=')));
        if assign
            || (in_expression
                && close == Some(')')
                && !started
                && input.test_at(re_ps_in(), index).is_some())
        {
            if assign {
                finish_word!(index);
            }
            words.clear();
            raw_words.clear();
            word_ends.clear();
            expression = false;
            has_file_redirect = false;
            reset_member!();
            index += if !assign || ch != '=' { 2 } else { 1 };
            continue;
        }
        if at_boundary && ch == '@' && input.test_at(re_ps_at_opener(), index + 1).is_none() {
            return BashResult::Opaque("invalid-structure");
        }
        if at_boundary && ch == '@' && matches!(input.char_at(index + 1), Some('\'' | '"')) {
            if started {
                finish_word!(index);
            }
            word_start = index;
            match power_shell_here_string(input, index, depth, budget, skipped) {
                Err(r) => return BashResult::Opaque(r),
                Ok((hs_cmds, hs_source, hs_end)) => {
                    if words.is_empty() && !invocation {
                        expression = true;
                    }
                    nested_commands.extend(hs_cmds);
                    word = hs_source;
                    started = true;
                    index = hs_end + 1;
                    finish_word!(index);
                    member_chain_start = Some(word_start);
                    has_member_access = false;
                    indexable = PsIndexable::Closed;
                    continue;
                }
            }
        }
        if ch == '$' && input.char_at(index + 1) == Some('{') {
            let Some(end) = power_shell_braced_variable(input, index, skipped) else {
                return BashResult::Opaque("invalid-structure");
            };
            if !started && words.is_empty() && !invocation && hash != PsHash::Switch {
                expression = true;
            }
            let dynamic_member = after_member_op!();
            if dynamic_member {
                indexable = PsIndexable::Closed;
                has_member_access = true;
            } else if at_boundary {
                member_chain_start = Some(index);
                has_member_access = false;
                indexable = PsIndexable::Closed;
            } else {
                reset_member!();
            }
            word.push_str(&input.slice(index, end + 1));
            started = true;
            index = end + 1;
            if expression && !redirect_target && input.char_at(index) != Some('[') {
                finish_word!(index);
            }
            continue;
        }
        let opener: Option<usize> = if ((ch == '$' || (at_boundary && ch == '@'))
            && input.char_at(index + 1) == Some('('))
            || (at_boundary && ch == '@' && input.char_at(index + 1) == Some('{'))
        {
            Some(index + 1)
        } else if ch == '('
            || ch == '{'
            || (ch == '['
                && (in_expression
                    || indexable != PsIndexable::None
                    || (!started
                        && !invocation
                        && (words.is_empty()
                            || matches!(clause, Some(PsClause::Block | PsClause::Try))))))
        {
            Some(index)
        } else {
            None
        };
        if let Some(op_idx) = opener {
            let token_index = index;
            let open_char = input.char_at(op_idx).unwrap_or('(');
            let dynamic_member_opener = after_member_op!();
            let prior_indexable = indexable != PsIndexable::None;
            let is_method_call = ch == '('
                && op_idx == token_index
                && member_chain_start.is_some()
                && ((indexable == PsIndexable::Member && started && !word.ends_with(['.', ':']))
                    || (indexable == PsIndexable::Closed && !started && has_member_access));
            let standalone_block = at_boundary || in_expression || ch == '(' || open_char == '{';
            let block_close = match open_char {
                '(' => ')',
                '[' => ']',
                _ => '}',
            };
            let block_hash = if open_char == '[' || (ch == '@' && open_char == '{') {
                PsHash::True
            } else if clause == Some(PsClause::Switch) && open_char == '{' {
                PsHash::Switch
            } else if (clause == Some(PsClause::Clause) && open_char == '{')
                || (close == Some(']') && ch == '(' && started)
            {
                PsHash::Clause
            } else {
                PsHash::False
            };
            if started && (ch == '{' || ch == '(' || (ch == '@' && at_boundary)) {
                finish_word!(index);
                if stop_parsing {
                    continue;
                }
                word_start = index;
            }
            if !started && words.is_empty() && !invocation {
                expression = true;
            }
            let (res_cmds, res_end) = match scan_power_shell_list(
                input,
                op_idx + 1,
                depth + 1,
                budget,
                Some(block_close),
                block_hash,
                skipped,
            ) {
                BashResult::Opaque(r) => return BashResult::Opaque(r),
                BashResult::Scanned { commands, end } => (commands, end),
            };
            nested_commands.extend(res_cmds);
            started = true;
            word.push_str(&input.slice(index, res_end + 1));
            index = res_end + 1;
            if is_method_call && let Some(chain_start) = member_chain_start {
                finish_word!(index);
                let call_resource = input.slice(chain_start, res_end + 1);
                let head = input.slice(chain_start, op_idx);
                let args = input.slice(op_idx, res_end + 1);
                let head_u16 = head.encode_utf16().count();
                let res_u16 = call_resource.encode_utf16().count();
                nested_commands.push(Command {
                    resource: call_resource,
                    words: vec![head.clone(), args.clone()],
                    raw_words: vec![head, args],
                    word_ends: Some(vec![head_u16, res_u16]),
                    statement_head: false,
                    declaration: false,
                    redirect_word_count: None,
                    redirect_prefix_end: None,
                });
                indexable = PsIndexable::Closed;
                has_member_access = false;
            } else if open_char == '[' {
                indexable = PsIndexable::Closed;
                if !prior_indexable {
                    member_chain_start = Some(token_index);
                }
                if input.char_at(index) != Some('[') {
                    finish_word!(index);
                }
            } else if standalone_block {
                finish_word!(index);
                indexable = PsIndexable::Closed;
                if !dynamic_member_opener {
                    member_chain_start = Some(token_index);
                }
                has_member_access = dynamic_member_opener;
            }
            if (clause == Some(PsClause::Paren) && ch == '(')
                || (clause.is_some() && clause != Some(PsClause::Paren) && ch == '{')
            {
                let completed = match clause {
                    Some(PsClause::Do) => Some(PsAfter::Do),
                    Some(PsClause::If) => Some(PsAfter::If),
                    Some(PsClause::Try) => Some(PsAfter::Try),
                    _ => None,
                };
                clause = Some(PsClause::Member);
                finish_command!(index, false);
                after = completed;
            }
            continue;
        }
        if close == Some(ch) {
            break;
        }
        if ch == '}' || ch == ')' || (ch == ']' && in_expression) {
            return BashResult::Opaque("invalid-structure");
        }
        if !started
            && words.is_empty()
            && ((ch == '&' && input.char_at(index + 1) != Some('&'))
                || (ch == '.'
                    && input.char_at(index + 1).is_none_or(|nc| {
                        is_js_ws(nc)
                            || matches!(
                                nc,
                                '"' | '\'' | '$' | '(' | ')' | ',' | ';' | '{' | '|' | '}' | '&'
                            )
                    })))
        {
            if invocation {
                return BashResult::Opaque("invalid-structure");
            }
            segment = index;
            invocation = true;
            after = None;
            index += 1;
            continue;
        }
        if is_js_ws(ch) && ch != '\n' && ch != '\r' {
            let member_op = after_member_op!();
            finish_word!(index);
            if !member_op {
                reset_member!();
            }
            index += 1;
            continue;
        }
        let next = input.char_at(index + 1);
        let sep: Option<&str> = if ch == '\r' && next == Some('\n') {
            Some("\r\n")
        } else if ch == '&' && next == Some('&') {
            Some("&&")
        } else if ch == '|' && next == Some('|') {
            Some("||")
        } else if ch == ';' {
            Some(";")
        } else if ch == '|' {
            Some("|")
        } else if ch == '&' {
            Some("&")
        } else if ch == '\n' {
            Some("\n")
        } else if ch == '\r' {
            Some("\r")
        } else {
            None
        };
        if let Some(separator) = sep {
            if close == Some(']') && matches!(separator, ";" | "|" | "||" | "&&" | "&") {
                return BashResult::Opaque("invalid-structure");
            }
            if matches!(separator, "\n" | "\r" | "\r\n") {
                let prev_comma = prev_word!().ends_with(',');
                let member_op = after_member_op!();
                if (clause.is_some() && clause != Some(PsClause::Member)) || prev_comma || member_op
                {
                    finish_word!(index);
                    index += separator.len();
                    if !member_op {
                        reset_member!();
                    }
                    continue;
                }
                if !started && words.is_empty() && !invocation {
                    index += separator.len();
                    reset_member!();
                    continue;
                }
            }
            finish_command!(
                index,
                dangling || !matches!(separator, ";" | "\n" | "\r" | "\r\n")
            );
            dangling = !matches!(separator, ";" | "&" | "\n" | "\r" | "\r\n");
            statement_head = !dangling;
            index += separator.len();
            continue;
        }
        if !started
            && words.is_empty()
            && !invocation
            && hash != PsHash::Switch
            && input.test_at(re_ps_expression(), index).is_some()
        {
            expression = true;
        }
        if (at_boundary || after_member_op!()) && ch == '$' {
            if input.test_at(re_ps_indexable_var(), index + 1).is_some() {
                if after_member_op!() {
                    has_member_access = true;
                } else {
                    member_chain_start = Some(index);
                    has_member_access = false;
                }
                indexable = PsIndexable::Variable;
            } else {
                reset_member!();
            }
        } else if indexable == PsIndexable::Closed {
            let next1 = input.char_at(index + 1);
            let next2 = input.char_at(index + 2);
            indexable = if (ch == '.'
                && next1 != Some('.')
                && (!next1.is_some_and(is_js_ws) || in_expression))
                || (!started && ch == ':' && next1 == Some(':'))
                || (!started
                    && ch == '?'
                    && next1 == Some('.')
                    && next2 != Some('.')
                    && (!next2.is_some_and(is_js_ws) || in_expression))
            {
                PsIndexable::Member
            } else if !started && ch == '?' && next1 == Some('[') {
                PsIndexable::Closed
            } else {
                PsIndexable::None
            };
            if indexable == PsIndexable::Member {
                has_member_access = true;
            } else if indexable == PsIndexable::None {
                reset_member!();
            }
        } else if indexable == PsIndexable::Variable {
            let next1 = input.char_at(index + 1);
            indexable = if (ch == '.'
                && next1 != Some('.')
                && (!next1.is_some_and(is_js_ws) || in_expression))
                || (ch == ':' && next1 == Some(':'))
            {
                PsIndexable::Member
            } else if (ch == '.' && next1 == Some('.')) || !is_ps_var_char(ch) {
                PsIndexable::None
            } else {
                PsIndexable::Variable
            };
            if indexable == PsIndexable::Member {
                has_member_access = true;
            } else if indexable == PsIndexable::None {
                reset_member!();
            }
        } else if indexable == PsIndexable::Member {
            let next1 = input.char_at(index + 1);
            let next2 = input.char_at(index + 2);
            let prev1 = index.checked_sub(1).and_then(|i| input.char_at(i));
            indexable = if ch == '.' && next1 == Some('.') {
                PsIndexable::None
            } else if (ch == '.' && (!next1.is_some_and(is_js_ws) || in_expression))
                || (ch == ':' && (next1 == Some(':') || prev1 == Some(':')))
                || (ch == '?' && next1 == Some('.') && next2 != Some('.'))
                || is_ps_member_single(ch)
            {
                PsIndexable::Member
            } else {
                PsIndexable::None
            };
            if indexable == PsIndexable::None {
                reset_member!();
            }
        }
        after = None;
        started = true;
        dangling = false;
        word.push(ch);
        let step = ch.len_utf16();
        if step > 1 {
            *budget -= (step - 1) as i64;
        }
        index += step;
    }

    if close.is_some() && input.char_at(index) != close {
        return BashResult::Opaque("invalid-structure");
    }
    if quote.is_some() {
        return BashResult::Opaque("unterminated-quote");
    }
    finish_command!(index, false);
    if redirect_target || invalid || dangling {
        return BashResult::Opaque("invalid-structure");
    }
    if commands
        .iter()
        .any(|c| c.words.first().is_none_or(String::is_empty))
    {
        return BashResult::Opaque("dynamic-command-name");
    }
    BashResult::Scanned {
        commands,
        end: index,
    }
}

fn power_shell_escape(
    input: &JsText<'_>,
    start: usize,
    line_continuation: bool,
    skipped: Option<&HashSet<usize>>,
) -> Option<(String, usize)> {
    let mut next = start + 1;
    while skipped.is_some_and(|s| s.contains(&next)) {
        next += 1;
    }
    let ch = input.char_at(next)?;
    if ch == '\r' || ch == '\n' {
        let crlf = line_continuation && ch == '\r' && input.char_at(next + 1) == Some('\n');
        return Some((
            if crlf {
                "\r\n".to_owned()
            } else {
                ch.to_string()
            },
            next + usize::from(crlf),
        ));
    }
    if ch == 'u' && input.char_at(next + 1) == Some('{') {
        let (groups, end_u16) = input.captures_at(re_ps_unicode_escape(), next)?;
        let hex = groups.get(1).and_then(Option::as_deref)?;
        let cp = u32::from_str_radix(hex, 16).ok()?;
        if cp > 0x10ffff {
            return None;
        }
        let c = char::from_u32(cp)?;
        return Some((c.to_string(), end_u16 - 1));
    }
    let step = ch.len_utf16();
    Some((ps_escape_char(ch).to_string(), next + step - 1))
}

fn power_shell_braced_variable(
    input: &JsText<'_>,
    start: usize,
    skipped: Option<&HashSet<usize>>,
) -> Option<usize> {
    let mut index = start + 2;
    while index < input.len() {
        if skipped.is_some_and(|s| s.contains(&index)) {
            index += 1;
            continue;
        }
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if ch == '`' {
            let (_, end) = power_shell_escape(input, index, false, skipped)?;
            index = end + 1;
            continue;
        }
        if ch == '}' {
            return (index > start + 2).then_some(index);
        }
        index += ch.len_utf16();
    }
    None
}

fn power_shell_sub_expression(
    input: &JsText<'_>,
    start: usize,
    here_string: bool,
    budget: &mut i64,
    skipped: Option<&HashSet<usize>>,
) -> Option<(HashSet<usize>, Option<usize>)> {
    let mut next_skipped = skipped.cloned().unwrap_or_default();
    let mut depth: i32 = 1;
    let mut raw_end: Option<usize> = None;
    let mut index = start;
    while index < input.len() {
        *budget -= 1;
        if *budget < 0 {
            return None;
        }
        if next_skipped.contains(&index) {
            index += 1;
            continue;
        }
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if ch == '(' {
            depth += 1;
            index += 1;
        } else if ch == ')' {
            depth -= 1;
            if depth == 0 && raw_end.is_none() {
                raw_end = Some(index);
            }
            index += 1;
        } else if !here_string && (ch == '"' || ch == '`') {
            let mut next = index + 1;
            while next_skipped.contains(&next) {
                next += 1;
            }
            if input.char_at(next) == Some('"') {
                next_skipped.insert(index);
                index = next + 1;
            } else {
                index += 1;
            }
        } else {
            let step = ch.len_utf16();
            if step > 1 {
                *budget -= (step - 1) as i64;
            }
            index += step;
        }
    }
    Some((next_skipped, raw_end))
}

fn power_shell_stop_parsing(
    input: &JsText<'_>,
    start: usize,
    skipped: Option<&HashSet<usize>>,
) -> usize {
    let mut quoted = false;
    let mut index = start;
    while index < input.len() {
        if skipped.is_some_and(|s| s.contains(&index)) {
            index += 1;
            continue;
        }
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if ch == '"' {
            quoted = !quoted;
        }
        if ch == '\r'
            || ch == '\n'
            || ((ch == '|' || (ch == '&' && input.char_at(index + 1) == Some('&'))) && !quoted)
        {
            return index;
        }
        index += ch.len_utf16();
    }
    input.len()
}

fn power_shell_here_string(
    input: &JsText<'_>,
    start: usize,
    depth: usize,
    budget: &mut i64,
    skipped: Option<&HashSet<usize>>,
) -> Result<(Vec<Command>, String, usize), &'static str> {
    let Some((_, body)) = input.match_at(re_ps_here_header(), start) else {
        return Err("unterminated-quote");
    };
    let quote = input.char_at(start + 1).unwrap_or('\'');
    let mut commands = Vec::new();
    let mut line_start = true;
    let mut index = body;
    while index < input.len() {
        *budget -= 1;
        if *budget < 0 {
            return Err("invalid-structure");
        }
        if skipped.is_some_and(|s| s.contains(&index)) {
            index += 1;
            continue;
        }
        let Some(ch) = input.char_at(index) else {
            index += 1;
            continue;
        };
        if line_start && ch == quote && input.char_at(index + 1) == Some('@') {
            let end = if index > body
                && input.char_at(index - 1) == Some('\n')
                && index >= 2
                && input.char_at(index - 2) == Some('\r')
            {
                index - 2
            } else if index > body {
                index - 1
            } else {
                index
            };
            return Ok((commands, input.slice(body, end), index + 1));
        }
        if quote == '"' {
            if ch == '`' {
                let Some((_, end)) = power_shell_escape(input, index, false, skipped) else {
                    return Err("unterminated-escape");
                };
                index = end + 1;
                line_start = false;
                continue;
            }
            if ch == '$' && input.char_at(index + 1) == Some('{') {
                let Some(end) = power_shell_braced_variable(input, index, skipped) else {
                    return Err("invalid-structure");
                };
                index = end + 1;
                line_start = false;
                continue;
            }
            if ch == '$' && input.char_at(index + 1) == Some('(') {
                let Some((sub_skipped, sub_raw_end)) =
                    power_shell_sub_expression(input, index + 2, true, budget, skipped)
                else {
                    return Err("invalid-structure");
                };
                match scan_power_shell_list(
                    input,
                    index + 2,
                    depth + 1,
                    budget,
                    Some(')'),
                    PsHash::False,
                    Some(&sub_skipped),
                ) {
                    BashResult::Opaque(r) => return Err(r),
                    BashResult::Scanned {
                        commands: sub_cmds,
                        end: sub_end,
                    } => {
                        commands.extend(sub_cmds);
                        let end = sub_raw_end.filter(|&r| r > sub_end).unwrap_or(sub_end);
                        index = end + 1;
                        line_start = false;
                        continue;
                    }
                }
            }
        }
        line_start = ch == '\r' || ch == '\n';
        let step = ch.len_utf16();
        if step > 1 {
            *budget -= (step - 1) as i64;
        }
        index += step;
    }
    Err("unterminated-quote")
}

enum PsRedir {
    None,
    Invalid,
    Valid(String),
}

fn power_shell_redirect(input: &JsText<'_>, index: usize) -> PsRedir {
    let mut cursor = index;
    if input.char_at(cursor) == Some('*') {
        cursor += 1;
    } else {
        while input.char_at(cursor).is_some_and(|c| c.is_ascii_digit()) {
            cursor += 1;
        }
    }
    if input.char_at(cursor) != Some('>') {
        return PsRedir::None;
    }
    cursor += 1;
    if input.char_at(cursor) == Some('>') {
        cursor += 1;
    }
    if input.char_at(cursor) == Some('&') {
        cursor += 1;
        while input.char_at(cursor).is_some_and(|c| c.is_ascii_digit()) {
            cursor += 1;
        }
    }
    let redirect = input.slice(index, cursor);
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    if re_is_match(
        re_once(&R, r"\A(?:(?:[1-6]|\*)?>>?|[2-6*]>&1)\z"),
        &redirect,
    ) {
        PsRedir::Valid(redirect)
    } else {
        PsRedir::Invalid
    }
}

// ---------------------------------------------------------------------------
// ShellSelect, Wildcard, ShellParse, and ShellPermissions
// ---------------------------------------------------------------------------

fn is_win_sep(b: u8) -> bool {
    b == b'/' || b == b'\\'
}

fn normalize_windows_path(p: &str, win32: bool) -> String {
    if !win32 {
        return p.to_owned();
    }
    let bytes = p.as_bytes();
    if bytes.len() >= 3
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && bytes[2] == b':'
        && (bytes.len() == 3 || is_win_sep(bytes[3]))
    {
        let drive = (bytes[1] as char).to_ascii_uppercase();
        let rest = if bytes.len() == 3 { "" } else { &p[4..] };
        return format!("{drive}:/{rest}");
    }
    if bytes.len() >= 2
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && (bytes.len() == 2 || bytes[2] == b'/')
    {
        let drive = (bytes[1] as char).to_ascii_uppercase();
        let rest = if bytes.len() == 2 { "" } else { &p[3..] };
        return format!("{drive}:/{rest}");
    }
    for prefix in ["/cygdrive/", "/mnt/"] {
        if let Some(after) = p.strip_prefix(prefix) {
            let ab = after.as_bytes();
            if !ab.is_empty() && ab[0].is_ascii_alphabetic() && (ab.len() == 1 || ab[1] == b'/') {
                let drive = (ab[0] as char).to_ascii_uppercase();
                let rest = if ab.len() == 1 { "" } else { &after[2..] };
                return format!("{drive}:/{rest}");
            }
        }
    }
    p.to_owned()
}

fn win32_parse_name(p: &str) -> &str {
    let b = p.as_bytes();
    let len = b.len();
    if len == 0 {
        return "";
    }
    let mut root_end = 0usize;
    if len > 1 {
        if is_win_sep(b[0]) {
            if is_win_sep(b[1]) {
                let mut j = 2;
                let mut last = j;
                while j < len && !is_win_sep(b[j]) {
                    j += 1;
                }
                if j < len && j != last {
                    last = j;
                    while j < len && is_win_sep(b[j]) {
                        j += 1;
                    }
                    if j < len && j != last {
                        last = j;
                        while j < len && !is_win_sep(b[j]) {
                            j += 1;
                        }
                        if j == len {
                            root_end = j;
                        } else if j != last {
                            root_end = j + 1;
                        }
                    }
                }
            } else {
                root_end = 1;
            }
        } else if b[0].is_ascii_alphabetic() && b[1] == b':' {
            root_end = if len > 2 && is_win_sep(b[2]) { 3 } else { 2 };
        }
    } else if is_win_sep(b[0]) {
        root_end = 1;
    }

    let mut start_dot: isize = -1;
    let mut start_part = root_end;
    let mut end: isize = -1;
    let mut matched_slash = true;
    let mut pre_dot_state: i8 = 0;

    let mut i = len;
    while i > root_end {
        i -= 1;
        let code = b[i];
        if is_win_sep(code) {
            if !matched_slash {
                start_part = i + 1;
                break;
            }
            continue;
        }
        if end == -1 {
            matched_slash = false;
            end = (i + 1) as isize;
        }
        if code == b'.' {
            if start_dot == -1 {
                start_dot = i as isize;
            } else if pre_dot_state != 1 {
                pre_dot_state = 1;
            }
        } else if start_dot != -1 {
            pre_dot_state = -1;
        }
    }

    if end == -1 {
        return "";
    }
    let end_u = end as usize;
    if start_dot == -1
        || pre_dot_state == 0
        || (pre_dot_state == 1 && start_dot == end - 1 && start_dot == (start_part as isize) + 1)
    {
        &p[start_part..end_u]
    } else {
        &p[start_part..(start_dot as usize)]
    }
}

fn posix_basename(p: &str) -> &str {
    let trimmed = p.trim_end_matches('/');
    if trimmed.is_empty() {
        return "";
    }
    match trimmed.rfind('/') {
        Some(idx) => &trimmed[idx + 1..],
        None => trimmed,
    }
}

fn posix_normalize_string(p: &str, allow_above_root: bool) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if let Some(&last) = parts.last()
                && last != ".."
            {
                parts.pop();
            } else if allow_above_root {
                parts.push("..");
            }
        } else {
            parts.push(seg);
        }
    }
    parts.join("/")
}

fn posix_normalize(p: &str) -> String {
    if p.is_empty() {
        return ".".to_owned();
    }
    let is_abs = p.starts_with('/');
    let trailing_slash = p.ends_with('/');
    let mut res = posix_normalize_string(p, !is_abs);
    if res.is_empty() {
        if is_abs {
            return "/".to_owned();
        }
        return if trailing_slash { "./" } else { "." }.to_owned();
    }
    if trailing_slash {
        res.push('/');
    }
    if is_abs { format!("/{res}") } else { res }
}

fn posix_join(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => ".".to_owned(),
        (false, true) => posix_normalize(a),
        (true, false) => posix_normalize(b),
        (false, false) => posix_normalize(&format!("{a}/{b}")),
    }
}

fn posix_dirname(p: &str) -> String {
    let b = p.as_bytes();
    if b.is_empty() {
        return ".".to_owned();
    }
    let has_root = b[0] == b'/';
    let mut end: isize = -1;
    let mut matched_slash = true;
    for i in (1..b.len()).rev() {
        if b[i] == b'/' {
            if !matched_slash {
                end = i as isize;
                break;
            }
        } else {
            matched_slash = false;
        }
    }
    if end == -1 {
        return if has_root { "/" } else { "." }.to_owned();
    }
    if has_root && end == 1 {
        return "//".to_owned();
    }
    p[..end as usize].to_owned()
}

fn win32_normalize_string(p: &str, allow_above_root: bool) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.split(['/', '\\']) {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if let Some(&last) = parts.last()
                && last != ".."
            {
                parts.pop();
            } else if allow_above_root {
                parts.push("..");
            }
        } else {
            parts.push(seg);
        }
    }
    parts.join("\\")
}

fn win32_normalize(p: &str) -> String {
    let b = p.as_bytes();
    let len = b.len();
    if len == 0 {
        return ".".to_owned();
    }
    let mut root_end = 0usize;
    let mut device: Option<String> = None;
    let mut is_abs = false;
    if len == 1 {
        return if is_win_sep(b[0]) {
            "\\".to_owned()
        } else {
            p.to_owned()
        };
    }
    if is_win_sep(b[0]) {
        is_abs = true;
        if is_win_sep(b[1]) {
            let mut j = 2;
            let mut last = j;
            while j < len && !is_win_sep(b[j]) {
                j += 1;
            }
            if j < len && j != last {
                let first_part = &p[last..j];
                last = j;
                while j < len && is_win_sep(b[j]) {
                    j += 1;
                }
                if j < len && j != last {
                    last = j;
                    while j < len && !is_win_sep(b[j]) {
                        j += 1;
                    }
                    if j == len {
                        return format!("\\\\{first_part}\\{}\\", &p[last..]);
                    }
                    if j != last {
                        device = Some(format!("\\\\{first_part}\\{}", &p[last..j]));
                        root_end = j;
                    }
                }
            }
        } else {
            root_end = 1;
        }
    } else if b[0].is_ascii_alphabetic() && b[1] == b':' {
        device = Some(p[..2].to_owned());
        root_end = 2;
        if len > 2 && is_win_sep(b[2]) {
            is_abs = true;
            root_end = 3;
        }
    }

    let tail = if root_end < len {
        win32_normalize_string(&p[root_end..], !is_abs)
    } else {
        String::new()
    };
    let trailing_sep = is_win_sep(b[len - 1]);
    let mut tail = tail;
    if tail.is_empty() && !is_abs {
        tail.push('.');
    }
    if !tail.is_empty() && trailing_sep {
        tail.push('\\');
    }
    match device {
        None => {
            if is_abs {
                format!("\\{tail}")
            } else {
                tail
            }
        }
        Some(dev) => {
            if is_abs {
                format!("{dev}\\{tail}")
            } else {
                format!("{dev}{tail}")
            }
        }
    }
}

fn win32_join(a: &str, b: &str) -> String {
    let joined = match (a.is_empty(), b.is_empty()) {
        (true, true) => return ".".to_owned(),
        (false, true) => a.to_owned(),
        (true, false) => b.to_owned(),
        (false, false) => format!("{a}\\{b}"),
    };
    let jb = joined.as_bytes();
    let mut needs_replace = true;
    let mut slash_count = 0usize;
    if !a.is_empty() && is_win_sep(a.as_bytes()[0]) {
        slash_count += 1;
        let first_len = a.len();
        if first_len > 1 && is_win_sep(a.as_bytes()[1]) {
            slash_count += 1;
            if first_len > 2 {
                if is_win_sep(a.as_bytes()[2]) {
                    slash_count += 1;
                } else {
                    needs_replace = false;
                }
            }
        }
    }
    if needs_replace {
        while slash_count < jb.len() && is_win_sep(jb[slash_count]) {
            slash_count += 1;
        }
        if slash_count >= 2 {
            return win32_normalize(&format!("\\{}", &joined[slash_count..]));
        }
    }
    win32_normalize(&joined)
}

fn win32_dirname(p: &str) -> String {
    let b = p.as_bytes();
    let len = b.len();
    if len == 0 {
        return ".".to_owned();
    }
    let mut root_end: isize = -1;
    let mut offset = 0usize;
    if len == 1 {
        return if is_win_sep(b[0]) {
            p.to_owned()
        } else {
            ".".to_owned()
        };
    }
    if is_win_sep(b[0]) {
        root_end = 1;
        offset = 1;
        if is_win_sep(b[1]) {
            let mut j = 2;
            let mut last = j;
            while j < len && !is_win_sep(b[j]) {
                j += 1;
            }
            if j < len && j != last {
                last = j;
                while j < len && is_win_sep(b[j]) {
                    j += 1;
                }
                if j < len && j != last {
                    last = j;
                    while j < len && !is_win_sep(b[j]) {
                        j += 1;
                    }
                    if j == len {
                        return p.to_owned();
                    }
                    if j != last {
                        root_end = (j + 1) as isize;
                        offset = j + 1;
                    }
                }
            }
        }
    } else if b[0].is_ascii_alphabetic() && b[1] == b':' {
        root_end = if len > 2 && is_win_sep(b[2]) { 3 } else { 2 };
        offset = root_end as usize;
    }

    let mut end: isize = -1;
    let mut matched_slash = true;
    for i in (offset..len).rev() {
        if is_win_sep(b[i]) {
            if !matched_slash {
                end = i as isize;
                break;
            }
        } else {
            matched_slash = false;
        }
    }
    if end == -1 {
        if root_end == -1 {
            return ".".to_owned();
        }
        end = root_end;
    }
    p[..end as usize].to_owned()
}

fn path_join(a: &str, b: &str, win32: bool) -> String {
    if win32 {
        win32_join(a, b)
    } else {
        posix_join(a, b)
    }
}

fn path_dirname(p: &str, win32: bool) -> String {
    if win32 {
        win32_dirname(p)
    } else {
        posix_dirname(p)
    }
}

fn is_win_style_shell(file: &str) -> bool {
    let b = file.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && is_win_sep(b[2]) {
        return true;
    }
    if file.contains('\\') {
        return true;
    }
    let len = b.len();
    len >= 4 && b[len - 4..].eq_ignore_ascii_case(b".exe")
}

/// Port of `shellName` (`shell/select.ts`).
pub fn shell_name(file: String, win32: Option<bool>) -> Result<String, String> {
    Ok(shell_name_impl(&file, win32.unwrap_or(false)))
}

fn shell_name_impl(file: &str, win32: bool) -> String {
    if win32 || is_win_style_shell(file) {
        let norm = normalize_windows_path(file, win32);
        return win32_parse_name(&norm).to_lowercase();
    }
    posix_basename(file).to_lowercase()
}

fn is_ps_name(name: &str) -> bool {
    matches!(name, "powershell" | "pwsh")
}

/// Port of `isPowerShell` (`shell/select.ts`).
pub fn is_power_shell(file: String, win32: Option<bool>) -> Result<bool, String> {
    Ok(is_ps_name(&shell_name_impl(&file, win32.unwrap_or(false))))
}

/// Port of `shellArgs` (`shell/select.ts`).
pub fn shell_args(
    file: String,
    command: String,
    win32: Option<bool>,
) -> Result<Vec<String>, String> {
    let n = shell_name_impl(&file, win32.unwrap_or(false));
    if n == "cmd" {
        return Ok(vec!["/c".to_owned(), command]);
    }
    if is_ps_name(&n) {
        return Ok(vec![
            "-NoLogo".to_owned(),
            "-NoProfile".to_owned(),
            "-NonInteractive".to_owned(),
            "-Command".to_owned(),
            command,
        ]);
    }
    if n == "zsh" {
        return Ok(vec![
            "+o".to_owned(),
            "nomatch".to_owned(),
            "-c".to_owned(),
            command,
        ]);
    }
    Ok(vec!["-c".to_owned(), command])
}

fn wildcard_match(input: &str, pattern: &str, ignore_case: bool) -> bool {
    let norm_input = input.replace('\\', "/");
    let norm_pattern = pattern.replace('\\', "/");
    if let Some(prefix) = norm_pattern.strip_suffix(" *")
        && glob_match(&norm_input, prefix, ignore_case)
    {
        return true;
    }
    glob_match(&norm_input, &norm_pattern, ignore_case)
}

fn glob_match(text: &str, pattern: &str, ignore_case: bool) -> bool {
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;
    while ti < t.len() {
        if pi < p.len()
            && (p[pi] == '?'
                || (p[pi] != '*'
                    && (t[ti] == p[pi]
                        || (ignore_case
                            && ((t[ti].is_ascii()
                                && p[pi].is_ascii()
                                && t[ti].eq_ignore_ascii_case(&p[pi]))
                                || (!t[ti].is_ascii()
                                    && !p[pi].is_ascii()
                                    && t[ti].to_lowercase().eq(p[pi].to_lowercase())))))))
        {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            star_ti += 1;
            ti = star_ti;
            pi = sp + 1;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn is_cwd_command(s: &str) -> bool {
    matches!(
        s,
        "cd" | "chdir" | "popd" | "pushd" | "push-location" | "set-location"
    )
}

fn is_two_word(s: &str) -> bool {
    matches!(
        s,
        "bazel"
            | "brew"
            | "bun"
            | "cargo"
            | "cdk"
            | "cf"
            | "cmake"
            | "composer"
            | "consul"
            | "crictl"
            | "deno"
            | "docker"
            | "eksctl"
            | "firebase"
            | "flyctl"
            | "git"
            | "go"
            | "gradle"
            | "helm"
            | "heroku"
            | "hugo"
            | "ip"
            | "kind"
            | "kubectl"
            | "kustomize"
            | "make"
            | "mc"
            | "minikube"
            | "mongosh"
            | "mysql"
            | "mvn"
            | "ng"
            | "npm"
            | "npx"
            | "nvm"
            | "nx"
            | "openssl"
            | "pip"
            | "pipenv"
            | "pnpm"
            | "poetry"
            | "podman"
            | "psql"
            | "pulumi"
            | "python"
            | "pyenv"
            | "rake"
            | "rbenv"
            | "redis-cli"
            | "rustup"
            | "serverless"
            | "skaffold"
            | "sls"
            | "sst"
            | "swift"
            | "systemctl"
            | "terraform"
            | "tmux"
            | "turbo"
            | "ufw"
            | "vault"
            | "vercel"
            | "volta"
            | "wp"
            | "yarn"
    )
}

fn is_three_word(s: &str) -> bool {
    matches!(s, "aws" | "az" | "doctl" | "gcloud" | "gh" | "sfdx")
}

fn is_three_pair(first: &str, second: &str) -> bool {
    matches!(
        (first, second),
        ("bun", "run" | "x")
            | ("cargo", "add" | "run")
            | ("consul", "kv")
            | ("deno", "task")
            | (
                "docker",
                "builder" | "compose" | "container" | "image" | "network" | "volume"
            )
            | ("eksctl", "create")
            | ("git", "config" | "remote" | "stash")
            | ("ip", "addr" | "link" | "netns" | "route")
            | ("kind", "create")
            | ("kubectl", "kustomize" | "rollout")
            | ("mc", "admin")
            | ("npm", "exec" | "init" | "run" | "view")
            | ("openssl", "req" | "x509")
            | ("pnpm", "dlx" | "exec" | "run")
            | ("podman", "container" | "image")
            | ("pulumi", "stack")
            | ("terraform", "workspace")
            | ("vault", "auth" | "kv")
            | ("yarn", "dlx" | "run")
    )
}

fn prefix_tokens(tokens: &[String]) -> &[String] {
    let head = tokens.first().map(String::as_str).unwrap_or("");
    if tokens.len() > 1 && is_three_pair(head, &tokens[1]) {
        return &tokens[..tokens.len().min(3)];
    }
    if is_three_word(head) {
        return &tokens[..tokens.len().min(3)];
    }
    if is_two_word(head) {
        &tokens[..tokens.len().min(2)]
    } else {
        &tokens[..tokens.len().min(1)]
    }
}

#[derive(Clone)]
struct Part {
    kind: &'static str,
    text: String,
    raw: String,
    unquoted_tilde: bool,
}

fn is_static_bash_word(raw: &str) -> bool {
    struct Seg {
        started: bool,
        leading_dot: bool,
        glob: bool,
        ansi_escape: bool,
        unquoted_glob: bool,
    }
    impl Seg {
        fn record(&mut self, ch: char, unquoted_glob: bool) -> bool {
            if unquoted_glob {
                self.unquoted_glob = true;
            }
            if self.ansi_escape && self.unquoted_glob {
                return false;
            }
            if ch == '/' {
                self.started = false;
                self.leading_dot = false;
                self.glob = false;
                return true;
            }
            if !self.started {
                self.started = true;
                self.leading_dot = ch == '.';
            }
            if unquoted_glob {
                self.glob = true;
            }
            !(self.leading_dot && self.glob)
        }
    }
    let chars: Vec<char> = raw.chars().collect();
    let mut quote: u8 = 0; // 0=none, 1=', 2=", 3=$'
    let mut seg = Seg {
        started: false,
        leading_dot: false,
        glob: false,
        ansi_escape: false,
        unquoted_glob: false,
    };
    let mut braces: Vec<bool> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied().unwrap_or('\0');
        let next_is_cont = next == '\\' && chars.get(i + 2) == Some(&'\n');
        if quote == 1 {
            if ch == '\'' {
                quote = 0;
            } else if !seg.record(ch, false) {
                return false;
            }
            i += 1;
            continue;
        }
        if quote == 3 {
            if ch == '\\' {
                seg.ansi_escape = true;
                if seg.unquoted_glob {
                    return false;
                }
                i += 2;
                continue;
            }
            if ch == '\'' {
                quote = 0;
            } else if !seg.record(ch, false) {
                return false;
            }
            i += 1;
            continue;
        }
        if quote == 2 {
            if ch == '\\' && matches!(next, '$' | '`' | '"' | '\\' | '\n') {
                i += 2;
                if next != '\n' && !seg.record(next, false) {
                    return false;
                }
                continue;
            }
            if ch == '"' {
                quote = 0;
                i += 1;
                continue;
            }
            if ch == '`'
                || (ch == '$'
                    && (next.is_ascii_alphanumeric()
                        || matches!(
                            next,
                            '_' | '@' | '*' | '#' | '?' | '$' | '!' | '(' | '{' | '[' | '-'
                        )
                        || next_is_cont))
            {
                return false;
            }
            if !seg.record(ch, false) {
                return false;
            }
            i += 1;
            continue;
        }
        if ch == '\\' {
            i += 2;
            if next != '\0' && next != '\n' && !seg.record(next, false) {
                return false;
            }
            continue;
        }
        if ch == '\'' {
            quote = 1;
            i += 1;
            continue;
        }
        if ch == '"' {
            quote = 2;
            i += 1;
            continue;
        }
        if ch == '$' && next == '\'' {
            quote = 3;
            i += 2;
            continue;
        }
        if ch == '$' && next == '"' {
            quote = 2;
            i += 2;
            continue;
        }
        if ch == '`'
            || (matches!(ch, '<' | '>' | '=') && next == '(')
            || (ch == '$'
                && (next.is_ascii_alphanumeric()
                    || matches!(
                        next,
                        '_' | '@' | '*' | '#' | '?' | '$' | '!' | '(' | '{' | '[' | '-'
                    )
                    || next_is_cont))
        {
            return false;
        }
        if ch == '{' {
            braces.push(false);
            if !seg.record(ch, false) {
                return false;
            }
            i += 1;
            continue;
        }
        if !braces.is_empty()
            && (ch == ',' || (ch == '.' && next == '.'))
            && let Some(last) = braces.last_mut()
        {
            *last = true;
        }
        if ch == '}' && !braces.is_empty() {
            if braces.pop() == Some(true) {
                return false;
            }
            if !seg.record(ch, false) {
                return false;
            }
            i += 1;
            continue;
        }
        if !seg.record(ch, matches!(ch, '*' | '?' | '[')) {
            return false;
        }
        i += 1;
    }
    quote == 0
}

fn has_power_shell_dot_wildcard(raw: &str) -> bool {
    struct Seg {
        started: bool,
        leading_dot: bool,
        glob: bool,
        quote_escape: bool,
        unquoted_glob: bool,
    }
    impl Seg {
        fn record(&mut self, ch: char, unquoted_glob: bool) -> bool {
            if unquoted_glob {
                self.unquoted_glob = true;
            }
            if self.quote_escape && self.unquoted_glob {
                return true;
            }
            if ch == '/' || ch == '\\' {
                self.started = false;
                self.leading_dot = false;
                self.glob = false;
                return false;
            }
            if !self.started {
                self.started = true;
                self.leading_dot = ch == '.';
            }
            if unquoted_glob {
                self.glob = true;
            }
            self.leading_dot && self.glob
        }
    }
    let chars: Vec<char> = raw.chars().collect();
    let mut quote: Option<char> = None;
    let mut seg = Seg {
        started: false,
        leading_dot: false,
        glob: false,
        quote_escape: false,
        unquoted_glob: false,
    };
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        if quote == Some('\'') {
            if ch == '\'' && next == Some('\'') {
                i += 2;
                if seg.record('\'', false) {
                    return true;
                }
                continue;
            }
            if ch == '\'' {
                quote = None;
            } else if seg.record(ch, false) {
                return true;
            }
            i += 1;
            continue;
        }
        if quote == Some('"') {
            if ch == '`' {
                seg.quote_escape = true;
                if seg.unquoted_glob {
                    return true;
                }
                i += 2;
                continue;
            }
            if ch == '"' && next == Some('"') {
                i += 2;
                if seg.record('"', false) {
                    return true;
                }
                continue;
            }
            if ch == '"' {
                quote = None;
            } else if seg.record(ch, false) {
                return true;
            }
            i += 1;
            continue;
        }
        if ch == '`' {
            i += 2;
            if let Some(nc) = next
                && seg.record(nc, false)
            {
                return true;
            }
            continue;
        }
        if ch == '\'' || ch == '"' {
            quote = Some(ch);
            i += 1;
            continue;
        }
        if seg.record(ch, matches!(ch, '*' | '?' | '[')) {
            return true;
        }
        i += 1;
    }
    false
}

fn unwrap_directory_command(raw_words: &[String], powershell: bool) -> Option<usize> {
    let head = raw_words.first().map(|s| {
        if powershell {
            s.to_lowercase()
        } else {
            s.clone()
        }
    });
    if head.as_deref().is_some_and(is_cwd_command) {
        return Some(0);
    }
    if powershell {
        return None;
    }
    let mut index = 0usize;
    while matches!(
        raw_words.get(index).map(String::as_str),
        Some("builtin" | "command")
    ) {
        let wrapper = raw_words[index].as_str();
        index += 1;
        while raw_words.get(index).is_some_and(|w| w.starts_with('-')) {
            let flag = raw_words[index].as_str();
            index += 1;
            if flag == "--" {
                break;
            }
            if wrapper == "command" {
                static R: OnceLock<Option<Regex>> = OnceLock::new();
                if re_is_match(re_once(&R, r"\A-p*[vV]"), flag) {
                    return None;
                }
            }
        }
    }
    if index > 0
        && raw_words
            .get(index)
            .map(String::as_str)
            .is_some_and(is_cwd_command)
    {
        Some(index)
    } else {
        None
    }
}

fn lookup_env<'a>(env: &'a HashMap<String, String>, key: &str, win32: bool) -> Option<&'a str> {
    if !win32 {
        return env.get(key).map(String::as_str);
    }
    let kl = key.to_lowercase();
    env.iter()
        .find(|(k, _)| k.to_lowercase() == kl)
        .map(|(_, v)| v.as_str())
}

#[allow(clippy::too_many_arguments)]
fn expand_known_directory(
    value: &str,
    powershell: bool,
    cwd: &str,
    unquoted_tilde: bool,
    home: Option<&str>,
    win32: bool,
    passwd_homes: &HashMap<String, String>,
) -> Option<String> {
    if value.contains('$') || value.contains('`') || (powershell && value.starts_with('(')) {
        return None;
    }
    let resolved = value.replace('\0', "$");
    if resolved.starts_with('~') {
        let Some(h) = home else {
            return Some(if unquoted_tilde || powershell {
                resolved
            } else {
                format!("./{resolved}")
            });
        };
        if resolved == "~" {
            return Some(h.to_owned());
        }
        if resolved.starts_with("~/") || (win32 && resolved.starts_with("~\\")) {
            return Some(path_join(h, &resolved[2..], win32));
        }
    }
    if unquoted_tilde && !win32 {
        if resolved == "~+" {
            return Some(cwd.to_owned());
        }
        if let Some(rest) = resolved
            .strip_prefix("~/")
            .or_else(|| resolved.strip_prefix("~+/"))
            && resolved.starts_with("~+/")
        {
            return Some(path_join(cwd, rest, false));
        }
        static RE_TILDE_NUM: OnceLock<Option<Regex>> = OnceLock::new();
        if re_is_match(
            re_once(&RE_TILDE_NUM, r"\A~(?:[-+](?:[0-9]+)?|[0-9]+)(?=\z|/)"),
            &resolved,
        ) {
            return None;
        }
        static RE_TILDE_USER: OnceLock<Option<Regex>> = OnceLock::new();
        if let Some(re) = re_once(&RE_TILDE_USER, r"\A~([A-Za-z_][A-Za-z0-9._-]*)(?=\z|/)")
            && let Some(caps) = re.captures(&resolved).ok().flatten()
            && let Some(user_m) = caps.get(1)
        {
            let user = user_m.as_str();
            let user_home = passwd_homes.get(user)?;
            return Some(path_join(user_home, &resolved[user.len() + 1..], false));
        }
    }
    Some(resolved)
}

#[allow(clippy::too_many_arguments)]
fn directory_argument(
    value: &str,
    powershell: bool,
    cwd: &str,
    shell: &str,
    unquoted_tilde: bool,
    home: Option<&str>,
    win32: bool,
    env: &HashMap<String, String>,
    passwd_homes: &HashMap<String, String>,
) -> Option<String> {
    if !powershell {
        return expand_known_directory(
            value,
            false,
            cwd,
            unquoted_tilde,
            home,
            win32,
            passwd_homes,
        );
    }
    let text = if value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        &value[1..value.len() - 1]
    } else {
        value
    };
    let Some(h) = home else {
        static RE_PWD: OnceLock<Option<Regex>> = OnceLock::new();
        let expanded = re_once(&RE_PWD, r"(?i:\$(?:\{PWD\}|PWD(?=\z|[\\/])))")
            .map(|r| {
                r.replace_all(text, |_: &fancy_regex::Captures<'_, str>| cwd)
                    .into_owned()
            })
            .unwrap_or_else(|| text.to_owned());
        return expand_known_directory(&expanded, true, cwd, false, None, win32, passwd_homes);
    };
    static RE_ENV_BRACED: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_ENV_BARE: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_AUTO: OnceLock<Option<Regex>> = OnceLock::new();
    let step1 = re_once(&RE_ENV_BRACED, r"(?i:\$\{env:([^}]+)\})")
        .map(|r| {
            r.replace_all(text, |caps: &fancy_regex::Captures<'_, str>| {
                let k = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                lookup_env(env, k, win32).unwrap_or("").to_owned()
            })
            .into_owned()
        })
        .unwrap_or_else(|| text.to_owned());
    let step2 = re_once(&RE_ENV_BARE, r"(?i:\$env:([A-Za-z_][A-Za-z0-9_]*))")
        .map(|r| {
            r.replace_all(&step1, |caps: &fancy_regex::Captures<'_, str>| {
                let k = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                lookup_env(env, k, win32).unwrap_or("").to_owned()
            })
            .into_owned()
        })
        .unwrap_or(step1);
    let step3 = re_once(
        &RE_AUTO,
        r"(?i:\$(?:\{(HOME|PWD|PSHOME)\}|(HOME|PWD|PSHOME)(?=\z|[\\/])))",
    )
    .map(|r| {
        r.replace_all(&step2, |caps: &fancy_regex::Captures<'_, str>| {
            let key = caps
                .get(1)
                .or_else(|| caps.get(2))
                .map(|m| m.as_str().to_ascii_uppercase())
                .unwrap_or_default();
            match key.as_str() {
                "HOME" => h.to_owned(),
                "PWD" => cwd.to_owned(),
                _ => path_dirname(shell, win32),
            }
        })
        .into_owned()
    })
    .unwrap_or(step2);
    expand_known_directory(&step3, true, cwd, false, Some(h), win32, passwd_homes)
}

#[allow(clippy::too_many_arguments)]
fn directory_args(
    command: &[Part],
    powershell: bool,
    cwd: &str,
    shell: &str,
    home: Option<&str>,
    win32: bool,
    env: &HashMap<String, String>,
    passwd_homes: &HashMap<String, String>,
) -> (Vec<String>, bool) {
    let head = command
        .first()
        .map(|p| p.text.to_lowercase())
        .unwrap_or_default();
    if head == "popd" || head == "pop-location" {
        return (Vec::new(), false);
    }
    if !powershell {
        let mut end_of_options = false;
        let operands: Vec<&Part> = command[1..]
            .iter()
            .filter(|part| {
                if end_of_options {
                    return true;
                }
                if part.text == "--" {
                    end_of_options = true;
                    return false;
                }
                if part.text == "-" {
                    return true;
                }
                !part.text.starts_with('-')
            })
            .collect();
        if operands.is_empty() {
            return (Vec::new(), false);
        }
        let mut directories = Vec::new();
        for part in &operands {
            if part.text != "-"
                && let Some(d) = directory_argument(
                    &part.text,
                    false,
                    cwd,
                    shell,
                    part.unquoted_tilde,
                    home,
                    win32,
                    env,
                    passwd_homes,
                )
            {
                directories.push(d);
            }
        }
        let complete = directories.len() == operands.len();
        return (directories, complete);
    }

    static RE_STACK: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_LIT: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_PATH: OnceLock<Option<Regex>> = OnceLock::new();
    let mut directories = Vec::new();
    let mut path_flag = false;
    let mut literal_flag = false;
    let mut end_of_parameters = false;
    let mut saw_operand = false;
    let mut complete = true;
    for part in &command[1..] {
        if !end_of_parameters && part.text == "--" {
            end_of_parameters = true;
            continue;
        }
        if path_flag {
            saw_operand = true;
            let val = if !literal_flag
                && (has_power_shell_dot_wildcard(&part.raw) || part.text == "-" || part.text == "+")
            {
                None
            } else {
                directory_argument(
                    &part.text,
                    true,
                    cwd,
                    shell,
                    false,
                    home,
                    win32,
                    env,
                    passwd_homes,
                )
            };
            match val {
                Some(v) if !v.is_empty() => directories.push(v),
                _ => complete = false,
            }
            path_flag = false;
            literal_flag = false;
            continue;
        }
        if !end_of_parameters && part.kind == "command_parameter" {
            if re_is_match(
                re_once(&RE_STACK, r"\A(?i:-(?:stack(?:name|nam|na|n)?|st):?)\z"),
                &part.text,
            ) {
                return (directories, false);
            }
            literal_flag = re_is_match(
                re_once(
                    &RE_LIT,
                    r"\A(?i:-(?:lp|l(?:i(?:t(?:e(?:r(?:a(?:l(?:p(?:a(?:t(?:h)?)?)?)?)?)?)?)?)?)?|psp(?:a(?:t(?:h)?)?)?):?)\z",
                ),
                &part.text,
            );
            path_flag = literal_flag
                || re_is_match(re_once(&RE_PATH, r"\A(?i:-p(?:ath|at|a)?:?)\z"), &part.text);
            continue;
        }
        saw_operand = true;
        let val = if has_power_shell_dot_wildcard(&part.raw)
            || (!end_of_parameters && (part.raw == "-" || part.raw == "+"))
        {
            None
        } else {
            directory_argument(
                &part.text,
                true,
                cwd,
                shell,
                false,
                home,
                win32,
                env,
                passwd_homes,
            )
        };
        match val {
            Some(v) if !v.is_empty() => directories.push(v),
            _ => complete = false,
        }
    }
    (directories, saw_operand && complete)
}

struct ParsedShell {
    commands: Vec<(String, String)>,
    directories: Vec<String>,
}

fn parse_shell_impl(
    command: &str,
    shell: &str,
    cwd: &str,
    options: &Value,
) -> Result<Result<ParsedShell, (&'static str, String)>, String> {
    if options.is_null() {
        return Err("TypeError: Cannot read properties of null (reading 'platform')".to_owned());
    }
    let opts = options.as_object();
    let win32 = opts.and_then(|m| m.get("platform")).and_then(Value::as_str) == Some("win32");
    let home = opts.and_then(|m| m.get("home")).and_then(|v| {
        if v.is_null() || js::is_undefined(v) {
            None
        } else {
            v.as_str()
        }
    });
    let mut env = HashMap::new();
    if let Some(Value::Object(em)) = opts.and_then(|m| m.get("env")) {
        for (k, v) in em {
            if let Some(s) = v.as_str() {
                env.insert(k.clone(), s.to_owned());
            }
        }
    }
    let mut passwd_homes = HashMap::new();
    if let Some(Value::Object(pm)) = opts.and_then(|m| m.get("passwdHomes")) {
        for (k, v) in pm {
            if let Some(s) = v.as_str() {
                passwd_homes.insert(k.clone(), s.to_owned());
            }
        }
    }

    let name = shell_name_impl(shell, win32);
    let powershell = is_ps_name(&name);
    let scanned = if powershell {
        scan_power_shell_impl(command)
    } else {
        let dialect = match name.as_str() {
            "bash" => Dialect::Bash,
            "zsh" => Dialect::Zsh,
            _ => Dialect::Posix,
        };
        scan_impl(command, dialect)
    };
    let items = match scanned {
        ScanResult::Opaque(reason) => {
            return Ok(Err((
                reason,
                format!("Portable shell scanner cannot analyze command: {reason}"),
            )));
        }
        ScanResult::Scanned(cmds) => cmds,
    };

    static RE_FOREACH_HEAD: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_PS_PARAM: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_PS_SEP: OnceLock<Option<Regex>> = OnceLock::new();

    let mut commands = Vec::new();
    let mut directories = Vec::new();

    for item in items {
        if item.declaration {
            continue;
        }
        if let Some(rpe) = item.redirect_prefix_end {
            let res_js = JsText::new(&item.resource);
            let head = res_js.slice(0, rpe);
            let next = res_js.char_at(rpe);
            let sep = if matches!(next, Some('\t' | '\n')) {
                next.unwrap_or(' ')
            } else {
                ' '
            };
            commands.push((item.resource, format!("{head}{sep}*")));
            continue;
        }
        let words: &[String] = match item.redirect_word_count {
            Some(c) => &item.raw_words[..c.min(item.raw_words.len())],
            None => &item.raw_words,
        };
        if powershell
            && item.statement_head
            && re_is_match(
                re_once(&RE_FOREACH_HEAD, r"\A(?i:foreach(?:-|\z))"),
                words.first().map(String::as_str).unwrap_or(""),
            )
            && words.len() > 1
            && words[1..].iter().all(|w| w.starts_with('{'))
        {
            continue;
        }
        let parts: Vec<Part> = if powershell {
            let mut out = Vec::new();
            for (index, raw) in words.iter().enumerate() {
                let text = if !raw.contains("`$") && raw.contains(['\'', '"', '`']) {
                    item.words
                        .get(index)
                        .cloned()
                        .unwrap_or_else(|| raw.clone())
                } else {
                    raw.replace("`$", "\0")
                };
                if !re_is_match(
                    re_once(&RE_PS_PARAM, r"\A-[A-Za-z_?][A-Za-z0-9_?-]*(?::|\z)"),
                    raw,
                ) {
                    out.push(Part {
                        kind: "word",
                        text,
                        raw: raw.clone(),
                        unquoted_tilde: false,
                    });
                    continue;
                }
                if let Some(colon) = text.find(':') {
                    let raw_colon = raw.find(':');
                    if colon + 1 < text.len() {
                        out.push(Part {
                            kind: "command_parameter",
                            text: text[..colon].to_owned(),
                            raw: raw_colon.map_or_else(|| raw.clone(), |rc| raw[..rc].to_owned()),
                            unquoted_tilde: false,
                        });
                        out.push(Part {
                            kind: "word",
                            text: text[colon + 1..].to_owned(),
                            raw: raw_colon
                                .map_or_else(|| raw.clone(), |rc| raw[rc + 1..].to_owned()),
                            unquoted_tilde: false,
                        });
                    } else {
                        out.push(Part {
                            kind: "command_parameter",
                            text: text[..colon].to_owned(),
                            raw: raw.clone(),
                            unquoted_tilde: false,
                        });
                    }
                } else {
                    out.push(Part {
                        kind: "command_parameter",
                        text,
                        raw: raw.clone(),
                        unquoted_tilde: false,
                    });
                }
            }
            out
        } else {
            item.raw_words
                .iter()
                .enumerate()
                .map(|(index, raw)| {
                    let word = item.words.get(index).map(String::as_str).unwrap_or(raw);
                    Part {
                        kind: "word",
                        text: if is_static_bash_word(raw) {
                            word.replace('$', "\0")
                        } else {
                            "$".to_owned()
                        },
                        raw: raw.clone(),
                        unquoted_tilde: raw.starts_with('~'),
                    }
                })
                .collect()
        };

        let dir_raw = if powershell { words } else { &item.raw_words };
        if let Some(dir_offset) = unwrap_directory_command(dir_raw, powershell) {
            let (dirs, complete) = directory_args(
                &parts[dir_offset..],
                powershell,
                cwd,
                shell,
                home,
                win32,
                &env,
                &passwd_homes,
            );
            directories.extend(dirs);
            if dir_offset == 0 && complete {
                continue;
            }
        }
        let selected = prefix_tokens(words);
        let conventional = format!("{} *", selected.join(" "));
        let end = selected
            .len()
            .checked_sub(1)
            .and_then(|idx| item.word_ends.as_ref().and_then(|we| we.get(idx).copied()));
        let save =
            if !powershell || end.is_none() || wildcard_match(&item.resource, &conventional, win32)
            {
                conventional
            } else {
                let end_val = end.unwrap_or(0);
                let res_js = JsText::new(&item.resource);
                if res_js.char_at(end_val) == Some('(') {
                    format!("{}(*", res_js.slice(0, end_val))
                } else {
                    let boundary = item
                        .word_ends
                        .as_ref()
                        .and_then(|we| {
                            we.iter().copied().find(|&val| {
                                val >= end_val
                                    && (val >= res_js.len()
                                        || res_js.char_at(val).is_some_and(is_js_ws))
                            })
                        })
                        .unwrap_or(end_val);
                    let sep_pat = format!(r"\A{JS_WS_CLASS}+(?:`(?:\r\n|\r|\n){JS_WS_CLASS}*)?");
                    let sep = res_js
                        .match_at(re_once(&RE_PS_SEP, &sep_pat), boundary)
                        .map(|(m, _)| m)
                        .unwrap_or_else(|| " ".to_owned());
                    format!("{}{}*", res_js.slice(0, boundary), sep)
                }
            };
        commands.push((item.resource, save));
    }

    Ok(Ok(ParsedShell {
        commands,
        directories,
    }))
}

/// Port of `parseShell` (`shell/parse.ts`).
pub fn parse_shell(
    command: String,
    shell: String,
    cwd: String,
    options: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let parsed = parse_shell_impl(&command, &shell, &cwd, &options)?;
    let mut map = Map::new();
    match parsed {
        Ok(res) => {
            map.insert("kind".to_owned(), Value::String("parsed".to_owned()));
            map.insert(
                "commands".to_owned(),
                Value::Array(
                    res.commands
                        .into_iter()
                        .map(|(resource, save)| {
                            let mut c = Map::new();
                            c.insert("resource".to_owned(), Value::String(resource));
                            c.insert("save".to_owned(), Value::String(save));
                            Value::Object(c)
                        })
                        .collect(),
                ),
            );
            map.insert(
                "directories".to_owned(),
                Value::Array(res.directories.into_iter().map(Value::String).collect()),
            );
        }
        Err((reason, message)) => {
            map.insert("kind".to_owned(), Value::String("opaque".to_owned()));
            map.insert("reason".to_owned(), Value::String(reason.to_owned()));
            map.insert("message".to_owned(), Value::String(message));
        }
    }
    Ok(Value::Object(map))
}

fn is_js_truthy(v: &Value) -> bool {
    if v.is_null() || js::is_undefined(v) {
        return false;
    }
    if let Some(b) = v.as_bool() {
        return b;
    }
    if let Some(n) = js::as_number(v) {
        return n != 0.0 && !n.is_nan();
    }
    if let Some(u) = js::string_units(v) {
        return !u.is_empty();
    }
    true
}

/// Port of `classifyShellPermissions` (`shell/permissions.ts`).
pub fn classify_shell_permissions(input: serde_json::Value) -> Result<serde_json::Value, String> {
    if input.is_null() || js::is_undefined(&input) {
        return Err("TypeError: Cannot read properties of null (reading 'command')".to_owned());
    }
    let obj = input.as_object();
    let command_val = obj.and_then(|m| m.get("command"));
    let program_val = obj.and_then(|m| m.get("program"));
    let cwd_val = obj.and_then(|m| m.get("cwd"));
    let Some(program) = program_val.and_then(Value::as_str) else {
        return Err(
            "TypeError: The \"path\" argument must be of type string. Received undefined"
                .to_owned(),
        );
    };
    let Some(command) = command_val.and_then(Value::as_str) else {
        return Err("TypeError: command must be a string".to_owned());
    };
    let cwd = cwd_val.and_then(Value::as_str).unwrap_or("");
    let options = obj
        .and_then(|m| m.get("options"))
        .cloned()
        .unwrap_or_else(js::undefined);
    let once = obj.and_then(|m| m.get("once")).is_some_and(is_js_truthy);
    let has_shell_deny = obj
        .and_then(|m| m.get("hasShellDeny"))
        .is_some_and(is_js_truthy);

    let parsed = parse_shell_impl(command, program, cwd, &options)?;
    match parsed {
        Err((reason, _)) => {
            if has_shell_deny {
                let mut map = Map::new();
                map.insert("ok".to_owned(), Value::Bool(false));
                map.insert(
                    "error".to_owned(),
                    Value::String("UnverifiableError".to_owned()),
                );
                map.insert("reason".to_owned(), Value::String(reason.to_owned()));
                map.insert(
                    "message".to_owned(),
                    Value::String(format!(
                        "Portable shell scanner cannot analyze command: {reason}. A shell deny rule is configured and the command cannot be checked against it; rewrite it without eval or other dynamic execution."
                    )),
                );
                return Ok(Value::Object(map));
            }
            let mut ext_req = Map::new();
            ext_req.insert(
                "action".to_owned(),
                Value::String("external_directory".to_owned()),
            );
            ext_req.insert(
                "resources".to_owned(),
                Value::Array(vec![Value::String("*".to_owned())]),
            );
            let mut shell_req = Map::new();
            shell_req.insert("action".to_owned(), Value::String("shell".to_owned()));
            shell_req.insert(
                "resources".to_owned(),
                Value::Array(vec![Value::String(command.to_owned())]),
            );
            let mut meta = Map::new();
            meta.insert("reason".to_owned(), Value::String(reason.to_owned()));
            shell_req.insert("metadata".to_owned(), Value::Object(meta));

            let mut map = Map::new();
            map.insert("ok".to_owned(), Value::Bool(true));
            map.insert("directories".to_owned(), Value::Array(Vec::new()));
            map.insert(
                "requests".to_owned(),
                Value::Array(vec![Value::Object(ext_req), Value::Object(shell_req)]),
            );
            Ok(Value::Object(map))
        }
        Ok(res) => {
            let mut requests = Vec::new();
            if let Some(Value::Array(ext_dirs)) = obj.and_then(|m| m.get("externalDirectories"))
                && !ext_dirs.is_empty()
            {
                let mut req = Map::new();
                req.insert(
                    "action".to_owned(),
                    Value::String("external_directory".to_owned()),
                );
                req.insert("resources".to_owned(), Value::Array(ext_dirs.clone()));
                if !once
                    && let Some(Value::Array(ext_save)) = obj.and_then(|m| m.get("externalSave"))
                {
                    req.insert("save".to_owned(), Value::Array(ext_save.clone()));
                }
                requests.push(Value::Object(req));
            }
            if !res.commands.is_empty() || once {
                let mut req = Map::new();
                req.insert("action".to_owned(), Value::String("shell".to_owned()));
                let resources = if !res.commands.is_empty() {
                    res.commands
                        .iter()
                        .map(|(r, _)| Value::String(r.clone()))
                        .collect()
                } else {
                    vec![Value::String(command.to_owned())]
                };
                req.insert("resources".to_owned(), Value::Array(resources));
                if !once {
                    req.insert(
                        "save".to_owned(),
                        Value::Array(
                            res.commands
                                .iter()
                                .map(|(_, s)| Value::String(s.clone()))
                                .collect(),
                        ),
                    );
                }
                requests.push(Value::Object(req));
            }
            let mut map = Map::new();
            map.insert("ok".to_owned(), Value::Bool(true));
            map.insert(
                "directories".to_owned(),
                Value::Array(res.directories.into_iter().map(Value::String).collect()),
            );
            map.insert("requests".to_owned(), Value::Array(requests));
            Ok(Value::Object(map))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scans_bash_pipelines_heredocs_substitutions_and_rejects_dynamic_execution() {
        assert_eq!(
            parse_shell(
                "git status && npm run test -- --watch".into(),
                "/bin/bash".into(),
                "/workspace".into(),
                js::undefined()
            ),
            Ok(json!({
                "kind": "parsed",
                "commands": [
                    {"resource": "git status", "save": "git status *"},
                    {"resource": "npm run test -- --watch", "save": "npm run test *"}
                ],
                "directories": []
            }))
        );

        assert_eq!(
            scan("x=\"a$(printf '\\x5b')\\$(touch pwn)]\"; echo $((x))".into(), Some("bash".into())),
            Ok(json!({"kind": "opaque", "reason": "dynamic-execution"}))
        );
        assert_eq!(
            scan("echo *(e:'rm -rf /':)".into(), Some("zsh".into())),
            Ok(json!({"kind": "opaque", "reason": "dynamic-execution"}))
        );
        assert_eq!(
            scan("echo \"unterminated".into(), Some("bash".into())),
            Ok(json!({"kind": "opaque", "reason": "unterminated-quote"}))
        );
    }

    #[test]
    fn scans_powershell_cmdlets_methods_herestrings_and_directories() {
        assert_eq!(
            parse_shell(
                "Set-Location -LiteralPath '..\\outside'; Get-ChildItem".into(),
                "C:\\Program Files\\PowerShell\\7\\pwsh.exe".into(),
                "C:\\workspace".into(),
                json!({"home": "C:\\Users\\dev", "platform": "win32"})
            ),
            Ok(json!({
                "kind": "parsed",
                "commands": [{"resource": "Get-ChildItem", "save": "Get-ChildItem *"}],
                "directories": ["..\\outside"]
            }))
        );

        assert_eq!(
            parse_shell(
                "[IO.File]::Delete(\"C:\\victim\"); $proc.Kill()".into(),
                "pwsh".into(),
                "C:\\workspace".into(),
                json!({"home": "C:\\Users\\dev", "platform": "win32"})
            ),
            Ok(json!({
                "kind": "parsed",
                "commands": [
                    {"resource": "[IO.File]::Delete(\"C:\\victim\")", "save": "[IO.File]::Delete(*"},
                    {"resource": "$proc.Kill()", "save": "$proc.Kill(*"}
                ],
                "directories": []
            }))
        );
    }

    #[test]
    fn classifies_shell_permissions_for_scanned_once_and_opaque_deny() {
        assert_eq!(
            classify_shell_permissions(json!({
                "command": "echo \"unterminated",
                "program": "/bin/bash",
                "cwd": "/workspace",
                "hasShellDeny": true
            })),
            Ok(json!({
                "ok": false,
                "error": "UnverifiableError",
                "reason": "unterminated-quote",
                "message": "Portable shell scanner cannot analyze command: unterminated-quote. A shell deny rule is configured and the command cannot be checked against it; rewrite it without eval or other dynamic execution."
            }))
        );

        assert_eq!(
            classify_shell_permissions(json!({
                "command": "cd /outside && git status",
                "program": "/bin/bash",
                "cwd": "/workspace",
                "externalDirectories": ["/outside"],
                "externalSave": ["/outside/*"],
                "options": {"home": "/home/dev"}
            })),
            Ok(json!({
                "ok": true,
                "directories": ["/outside"],
                "requests": [
                    {"action": "external_directory", "resources": ["/outside"], "save": ["/outside/*"]},
                    {"action": "shell", "resources": ["git status"], "save": ["git status *"]}
                ]
            }))
        );
    }
}
