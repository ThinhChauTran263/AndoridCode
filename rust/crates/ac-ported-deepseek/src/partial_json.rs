//! Pure safe Rust port of `PartialArguments` (`packages/util/values/src/partial-json.ts`).

#![forbid(unsafe_code)]

use std::collections::HashMap;

use serde_json::{Map, Value, json};

type Utf16 = Vec<u16>;

const MARKERS: [&str; 10] = [
    "$undefined",
    "$utf16",
    "$num",
    "$bigint",
    "$date",
    "$bytes",
    "$buffer",
    "$map",
    "$set",
    "$object",
];

fn u16s(s: &str) -> Utf16 {
    s.encode_utf16().collect()
}

fn is_ws(c: u16) -> bool {
    matches!(c, 0x20 | 0x0A | 0x0D | 0x09)
}

fn hex_val(c: u16) -> Option<u16> {
    match c {
        0x30..=0x39 => Some(c - 0x30),
        0x61..=0x66 => Some(c - 0x61 + 10),
        0x41..=0x46 => Some(c - 0x41 + 10),
        _ => None,
    }
}

fn parse_hex4(u: &[u16]) -> Option<u16> {
    if u.len() != 4 {
        return None;
    }
    Some((hex_val(u[0])? << 12) | (hex_val(u[1])? << 8) | (hex_val(u[2])? << 4) | hex_val(u[3])?)
}

fn simple_esc(c: u16) -> Option<u16> {
    match c {
        0x22 | 0x5C | 0x2F => Some(c),
        0x62 => Some(0x08),
        0x66 => Some(0x0C),
        0x6E => Some(0x0A),
        0x72 => Some(0x0D),
        0x74 => Some(0x09),
        _ => None,
    }
}

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_positive() || b.is_sign_positive() {
            0.0
        } else {
            -0.0
        }
    } else if a > b {
        a
    } else {
        b
    }
}

fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_negative() || b.is_sign_negative() {
            -0.0
        } else {
            0.0
        }
    } else if a < b {
        a
    } else {
        b
    }
}

fn same_f64(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || (a == b && a.is_sign_positive() == b.is_sign_positive())
}

fn f64_key(x: f64) -> u64 {
    if x.is_nan() {
        f64::NAN.to_bits()
    } else if x == 0.0 {
        0.0_f64.to_bits()
    } else {
        x.to_bits()
    }
}

fn decode_json_str(raw: &[u16]) -> Option<Utf16> {
    let (mut out, mut i) = (Vec::with_capacity(raw.len()), 0);
    while i < raw.len() {
        let c = raw[i];
        if c < 0x20 || c == 0x22 {
            return None;
        }
        if c == 0x5C {
            let esc = *raw.get(i + 1)?;
            if esc == 0x75 {
                out.push(parse_hex4(raw.get(i + 2..i + 6)?)?);
                i += 6;
            } else {
                out.push(simple_esc(esc)?);
                i += 2;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    Some(out)
}

fn parse_js_json(units: &[u16]) -> Option<Value> {
    fn ws(u: &[u16], p: &mut usize) {
        while u.get(*p).is_some_and(|&c| is_ws(c)) {
            *p += 1;
        }
    }
    fn parse_str(u: &[u16], p: &mut usize) -> Option<Utf16> {
        if u.get(*p) != Some(&0x22) {
            return None;
        }
        *p += 1;
        let mut out = Vec::new();
        while let Some(&c) = u.get(*p) {
            if c == 0x22 {
                *p += 1;
                return Some(out);
            }
            if c < 0x20 {
                return None;
            }
            if c == 0x5C {
                let esc = *u.get(*p + 1)?;
                if esc == 0x75 {
                    out.push(parse_hex4(u.get(*p + 2..*p + 6)?)?);
                    *p += 6;
                } else {
                    out.push(simple_esc(esc)?);
                    *p += 2;
                }
            } else {
                out.push(c);
                *p += 1;
            }
        }
        None
    }
    fn parse_num(u: &[u16], p: &mut usize) -> Option<Value> {
        let start = *p;
        if u.get(*p) == Some(&0x2D) {
            *p += 1;
        }
        match u.get(*p) {
            Some(&0x30) => *p += 1,
            Some(0x31..=0x39) => {
                *p += 1;
                while matches!(u.get(*p), Some(0x30..=0x39)) {
                    *p += 1;
                }
            }
            _ => return None,
        }
        if u.get(*p) == Some(&0x2E) {
            *p += 1;
            if !matches!(u.get(*p), Some(0x30..=0x39)) {
                return None;
            }
            while matches!(u.get(*p), Some(0x30..=0x39)) {
                *p += 1;
            }
        }
        if matches!(u.get(*p), Some(0x65 | 0x45)) {
            *p += 1;
            if matches!(u.get(*p), Some(0x2B | 0x2D)) {
                *p += 1;
            }
            if !matches!(u.get(*p), Some(0x30..=0x39)) {
                return None;
            }
            while matches!(u.get(*p), Some(0x30..=0x39)) {
                *p += 1;
            }
        }
        let s: String = u[start..*p].iter().map(|&c| c as u8 as char).collect();
        Some(crate::js::number(s.parse::<f64>().ok()?))
    }
    fn arr_idx(k: &str) -> Option<u32> {
        if k.is_empty()
            || (k.len() > 1 && k.starts_with('0'))
            || !k.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        k.parse::<u32>().ok().filter(|&n| n < u32::MAX)
    }
    fn parse_val(u: &[u16], p: &mut usize) -> Option<Value> {
        ws(u, p);
        match *u.get(*p)? {
            0x22 => Some(crate::js::utf16_string(&parse_str(u, p)?)),
            0x74 if u.get(*p..*p + 4) == Some(&[0x74, 0x72, 0x75, 0x65]) => {
                *p += 4;
                Some(Value::Bool(true))
            }
            0x66 if u.get(*p..*p + 5) == Some(&[0x66, 0x61, 0x6C, 0x73, 0x65]) => {
                *p += 5;
                Some(Value::Bool(false))
            }
            0x6E if u.get(*p..*p + 4) == Some(&[0x6E, 0x75, 0x6C, 0x6C]) => {
                *p += 4;
                Some(Value::Null)
            }
            0x2D | 0x30..=0x39 => parse_num(u, p),
            0x5B => {
                *p += 1;
                ws(u, p);
                let mut items = Vec::new();
                if u.get(*p) == Some(&0x5D) {
                    *p += 1;
                    return Some(Value::Array(items));
                }
                loop {
                    items.push(parse_val(u, p)?);
                    ws(u, p);
                    match u.get(*p) {
                        Some(&0x2C) => *p += 1,
                        Some(&0x5D) => {
                            *p += 1;
                            return Some(Value::Array(items));
                        }
                        _ => return None,
                    }
                }
            }
            0x7B => {
                *p += 1;
                ws(u, p);
                if u.get(*p) == Some(&0x7D) {
                    *p += 1;
                    return Some(Value::Object(Map::new()));
                }
                let (mut entries, mut pos_map): (Vec<(String, Value)>, HashMap<String, usize>) =
                    (Vec::new(), HashMap::new());
                loop {
                    ws(u, p);
                    let k = String::from_utf16(&parse_str(u, p)?).ok()?;
                    ws(u, p);
                    if u.get(*p) != Some(&0x3A) {
                        return None;
                    }
                    *p += 1;
                    let v = parse_val(u, p)?;
                    if let Some(&idx) = pos_map.get(&k) {
                        entries[idx].1 = v;
                    } else {
                        pos_map.insert(k.clone(), entries.len());
                        entries.push((k, v));
                    }
                    ws(u, p);
                    match u.get(*p) {
                        Some(&0x2C) => *p += 1,
                        Some(&0x7D) => {
                            *p += 1;
                            break;
                        }
                        _ => return None,
                    }
                }
                let (mut idxs, mut strs) = (Vec::new(), Vec::new());
                for (k, v) in entries {
                    if let Some(n) = arr_idx(&k) {
                        idxs.push((n, k, v));
                    } else {
                        strs.push((k, v));
                    }
                }
                idxs.sort_by_key(|(n, _, _)| *n);
                let mut map = Map::new();
                for (_, k, v) in idxs {
                    map.insert(k, v);
                }
                for (k, v) in strs {
                    map.insert(k, v);
                }
                if map.len() == 1
                    && map
                        .keys()
                        .next()
                        .is_some_and(|k| MARKERS.contains(&k.as_str()))
                {
                    Some(json!({ "$object": Value::Object(map) }))
                } else {
                    Some(Value::Object(map))
                }
            }
            _ => None,
        }
    }
    let mut p = 0;
    let val = parse_val(units, &mut p)?;
    ws(units, &mut p);
    (p == units.len()).then_some(val)
}

fn object_entries_from_js(value: Value) -> Vec<(Utf16, Value)> {
    let Value::Object(mut map) = value else {
        return Vec::new();
    };
    if map.len() == 1 {
        if [
            "$undefined",
            "$utf16",
            "$num",
            "$bigint",
            "$date",
            "$map",
            "$set",
        ]
        .iter()
        .any(|k| map.contains_key(*k))
        {
            return Vec::new();
        }
        if let Some(Value::Array(bs)) = map.remove("$bytes").or_else(|| map.remove("$buffer")) {
            return bs
                .into_iter()
                .enumerate()
                .map(|(i, b)| (u16s(&i.to_string()), b))
                .collect();
        }
        if let Some(Value::Object(inner)) = map.remove("$object") {
            return inner.into_iter().map(|(k, v)| (u16s(&k), v)).collect();
        }
    }
    map.into_iter().map(|(k, v)| (u16s(&k), v)).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    #[default]
    Root,
    KeyOrEnd,
    KeyOnly,
    Key,
    Colon,
    Value,
    String,
    Scalar,
    Nested,
    CommaOrEnd,
    Closed,
    Invalid,
}

#[derive(Clone)]
struct StrRead {
    at: f64,
    len: f64,
    text: Utf16,
}

impl StrRead {
    fn at_start(start: usize) -> Self {
        Self {
            at: start as f64,
            len: 0.0,
            text: Vec::new(),
        }
    }
}

struct StrEntry {
    start: usize,
    end: Option<usize>,
    needs_decoding: bool,
    invalid_at: Option<usize>,
    length: Option<StrRead>,
    text: Option<StrRead>,
    prefixes: HashMap<u64, StrRead>,
}

enum Entry {
    Str(StrEntry),
    Val {
        start: usize,
        end: Option<usize>,
        parsed: Option<Value>,
        invalid: bool,
    },
}

#[derive(Clone)]
enum ReadSpec {
    Closed,
    Keys,
    Has(Utf16),
    Complete(Utf16),
    Length(Utf16, f64, f64),
    Exceeds(Utf16, f64),
    Text(Utf16),
    Prefix(Utf16, f64),
    Value(Utf16),
}

#[derive(Clone)]
enum Answer {
    Bool(bool),
    Num(f64),
    OptNum(Option<f64>),
    OptUnits(Option<Utf16>),
    Val(ValId),
}

#[derive(Clone)]
enum ValId {
    Undef,
    Null,
    Bool(bool),
    Num(f64),
    Units(Utf16),
    Obj(usize),
}

impl Answer {
    fn same(&self, o: &Self) -> bool {
        match (self, o) {
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Num(a), Self::Num(b)) => same_f64(*a, *b),
            (Self::OptNum(Some(a)), Self::OptNum(Some(b))) => same_f64(*a, *b),
            (Self::OptNum(None), Self::OptNum(None)) => true,
            (Self::OptUnits(a), Self::OptUnits(b)) => a == b,
            (Self::Val(a), Self::Val(b)) => match (a, b) {
                (ValId::Undef, ValId::Undef) | (ValId::Null, ValId::Null) => true,
                (ValId::Bool(x), ValId::Bool(y)) => x == y,
                (ValId::Num(x), ValId::Num(y)) => same_f64(*x, *y),
                (ValId::Units(x), ValId::Units(y)) => x == y,
                (ValId::Obj(x), ValId::Obj(y)) => x == y,
                _ => false,
            },
            _ => false,
        }
    }
}

fn val_id(v: &Value, slot: usize) -> ValId {
    if crate::js::is_undefined(v) {
        ValId::Undef
    } else if v.is_null() {
        ValId::Null
    } else if let Some(b) = v.as_bool() {
        ValId::Bool(b)
    } else if let Some(n) = crate::js::as_number(v) {
        ValId::Num(n)
    } else if let Some(u) = crate::js::string_units(v) {
        ValId::Units(u)
    } else {
        ValId::Obj(slot)
    }
}

#[derive(Default)]
struct PartialArguments {
    chunks: Vec<Utf16>,
    object: Option<Vec<(Utf16, Value)>>,
    object_idx: HashMap<Utf16, usize>,
    sealed: bool,
    ends: Vec<usize>,
    size: usize,
    consumed: usize,
    mode: Mode,
    escape: bool,
    key_start: usize,
    key_escaped: bool,
    key: Utf16,
    current: Option<usize>,
    nested_ends: Vec<u16>,
    nested_in_str: bool,
    invalid_at: Option<usize>,
    invalid_val: bool,
    slab: Vec<Entry>,
    entries: HashMap<Utf16, usize>,
    order: Vec<Utf16>,
    reads: Vec<(bool, ReadSpec, Answer)>,
    read_ids: HashMap<(u8, u64, u64, Utf16), usize>,
}

impl PartialArguments {
    fn from_text(text: &str) -> Self {
        let mut v = Self::default();
        let _ = v.append(text);
        v.sealed = true;
        v
    }

    fn from_object(value: Value) -> Self {
        let pairs = object_entries_from_js(value);
        let object_idx = pairs
            .iter()
            .enumerate()
            .map(|(i, (k, _))| (k.clone(), i))
            .collect();
        Self {
            object: Some(pairs),
            object_idx,
            sealed: true,
            ..Self::default()
        }
    }

    fn invalid(&mut self) -> bool {
        self.scan();
        self.mode == Mode::Invalid || self.invalid_val
    }

    fn append(&mut self, fragment: &str) -> Result<(), String> {
        if self.sealed {
            return Err("PartialArguments: cannot append to a sealed view".into());
        }
        if !fragment.is_empty() {
            let units = u16s(fragment);
            self.size += units.len();
            self.chunks.push(units);
            self.ends.push(self.size);
        }
        Ok(())
    }

    fn settle_in_place(&mut self, text: &str) -> Option<Self> {
        let units = u16s(text);
        if self.object.is_some() || units.len() != self.size {
            return Some(Self::from_text(text));
        }
        let mut off = 0;
        for c in &self.chunks {
            if !units[off..].starts_with(c) {
                return Some(Self::from_text(text));
            }
            off += c.len();
        }
        if units.is_empty() {
            self.chunks.clear();
            self.ends.clear();
        } else {
            self.ends = vec![units.len()];
            self.chunks = vec![units];
        }
        self.sealed = true;
        None
    }

    fn eval(&mut self, spec: &ReadSpec) -> Result<Answer, String> {
        Ok(match spec {
            ReadSpec::Closed => {
                Answer::Bool(self.sealed || matches!(self.mode, Mode::Closed | Mode::Invalid))
            }
            ReadSpec::Keys => {
                Answer::Num(self.object.as_ref().map_or(self.order.len(), Vec::len) as f64)
            }
            ReadSpec::Has(k) => Answer::Bool(if self.object.is_some() {
                self.object_idx.contains_key(k)
            } else {
                self.entries.contains_key(k)
            }),
            ReadSpec::Complete(k) => Answer::Bool(self.complete_now(k)),
            ReadSpec::Length(k, step, off) => Answer::OptNum(
                self.length_now(k, f64::INFINITY)?
                    .map(|l| ((l + *off) / *step).ceil()),
            ),
            ReadSpec::Exceeds(k, lim) => {
                Answer::Bool(self.length_now(k, *lim + 1.0)?.unwrap_or(0.0) > *lim)
            }
            ReadSpec::Text(k) => Answer::OptUnits(self.text_now(k)?),
            ReadSpec::Prefix(k, lim) => Answer::OptUnits(self.prefix_now(k, *lim)?),
            ReadSpec::Value(k) => Answer::Val(self.value_now(k).1),
        })
    }

    fn refresh(&mut self) -> Result<bool, String> {
        if self.reads.is_empty() {
            return Ok(false);
        }
        self.scan();
        let (mut changed, mut has_comp) = (false, false);
        for pass in 0..2 {
            if pass == 1 && !has_comp {
                break;
            }
            for i in 0..self.reads.len() {
                let comp = self.reads[i].0;
                if (pass == 0) == comp {
                    has_comp |= comp;
                    continue;
                }
                let spec = self.reads[i].1.clone();
                let now = self.eval(&spec)?;
                if !now.same(&self.reads[i].2) {
                    self.reads[i].2 = now;
                    changed = true;
                }
            }
        }
        if self.sealed {
            self.reads.clear();
            self.read_ids.clear();
        }
        Ok(changed)
    }

    fn reg(&mut self, id: (u8, u64, u64, Utf16), comp: bool, spec: ReadSpec, ans: Answer) {
        if !self.sealed && !self.read_ids.contains_key(&id) {
            self.read_ids.insert(id, self.reads.len());
            self.reads.push((comp, spec, ans));
        }
    }

    fn closed(&mut self) -> bool {
        self.scan();
        let r = self.sealed || matches!(self.mode, Mode::Closed | Mode::Invalid);
        self.reg(
            (0, 0, 0, Vec::new()),
            false,
            ReadSpec::Closed,
            Answer::Bool(r),
        );
        r
    }

    fn keys(&mut self) -> Vec<Utf16> {
        self.scan();
        let r = match &self.object {
            Some(p) => p.iter().map(|(k, _)| k.clone()).collect(),
            None => self.order.clone(),
        };
        self.reg(
            (1, 0, 0, Vec::new()),
            false,
            ReadSpec::Keys,
            Answer::Num(r.len() as f64),
        );
        r
    }

    fn has(&mut self, key: &[u16]) -> bool {
        self.scan();
        let r = if self.object.is_some() {
            self.object_idx.contains_key(key)
        } else {
            self.entries.contains_key(key)
        };
        self.reg(
            (2, 0, 0, key.to_vec()),
            false,
            ReadSpec::Has(key.to_vec()),
            Answer::Bool(r),
        );
        r
    }

    fn complete(&mut self, key: &[u16]) -> bool {
        self.scan();
        let r = self.complete_now(key);
        self.reg(
            (3, 0, 0, key.to_vec()),
            true,
            ReadSpec::Complete(key.to_vec()),
            Answer::Bool(r),
        );
        r
    }

    fn string_length(
        &mut self,
        key: &[u16],
        step: f64,
        offset: f64,
    ) -> Result<Option<f64>, String> {
        let step = js_max(1.0, step.floor());
        self.scan();
        let r = self.length_now(key, f64::INFINITY)?;
        let cmp = r.map(|l| ((l + offset) / step).ceil());
        self.reg(
            (4, f64_key(step), f64_key(offset), key.to_vec()),
            false,
            ReadSpec::Length(key.to_vec(), step, offset),
            Answer::OptNum(cmp),
        );
        Ok(r)
    }

    fn string_exceeds(&mut self, key: &[u16], max_len: f64) -> Result<bool, String> {
        let lim = js_max(0.0, max_len.floor());
        self.scan();
        let r = self.length_now(key, lim + 1.0)?.unwrap_or(0.0) > lim;
        self.reg(
            (5, f64_key(lim), 0, key.to_vec()),
            false,
            ReadSpec::Exceeds(key.to_vec(), lim),
            Answer::Bool(r),
        );
        Ok(r)
    }

    fn text(&mut self, key: &[u16]) -> Result<Option<Utf16>, String> {
        self.scan();
        let r = self.text_now(key)?;
        self.reg(
            (6, 0, 0, key.to_vec()),
            false,
            ReadSpec::Text(key.to_vec()),
            Answer::OptUnits(r.clone()),
        );
        Ok(r)
    }

    fn text_prefix(&mut self, key: &[u16], max_len: f64) -> Result<Option<Utf16>, String> {
        let lim = js_max(1.0, max_len.floor());
        self.scan();
        let r = self.prefix_now(key, lim)?;
        self.reg(
            (7, f64_key(lim), 0, key.to_vec()),
            false,
            ReadSpec::Prefix(key.to_vec(), lim),
            Answer::OptUnits(r.clone()),
        );
        Ok(r)
    }

    fn value(&mut self, key: &[u16]) -> Value {
        self.scan();
        let (r, id) = self.value_now(key);
        self.reg(
            (8, 0, 0, key.to_vec()),
            false,
            ReadSpec::Value(key.to_vec()),
            Answer::Val(id),
        );
        r
    }

    fn complete_now(&self, key: &[u16]) -> bool {
        if self.object.is_some() {
            return self.object_idx.contains_key(key);
        }
        self.entries.get(key).is_some_and(|&i| match &self.slab[i] {
            Entry::Str(e) => e.end.is_some() && e.invalid_at.is_none(),
            Entry::Val { end, invalid, .. } => end.is_some() && !invalid,
        })
    }

    fn run_str_read<F>(
        &mut self,
        idx: usize,
        limit: f64,
        mat: bool,
        take: F,
    ) -> Result<(f64, Utf16), String>
    where
        F: FnOnce(&mut StrEntry) -> (StrRead, Box<dyn FnOnce(&mut StrEntry, StrRead)>),
    {
        let Entry::Str(e) = &mut self.slab[idx] else {
            return Err(format!("partial_json: slab entry {idx} is not a string"));
        };
        let (end, needs_dec, mut inv) = (e.end, e.needs_decoding, e.invalid_at);
        let (mut read, put_back) = take(e);
        let res = self.read_string(end, needs_dec, &mut inv, &mut read, limit, mat);
        let out = (read.len, if mat { read.text.clone() } else { Vec::new() });
        if let Entry::Str(e) = &mut self.slab[idx] {
            e.invalid_at = inv;
            put_back(e, read);
        }
        res?;
        Ok(out)
    }

    fn length_now(&mut self, key: &[u16], limit: f64) -> Result<Option<f64>, String> {
        if let Some(p) = &self.object {
            return Ok(self
                .object_idx
                .get(key)
                .and_then(|&i| crate::js::string_units(&p[i].1))
                .map(|u| u.len() as f64));
        }
        let Some(&idx) = self.entries.get(key) else {
            return Ok(None);
        };
        let Entry::Str(e) = &self.slab[idx] else {
            return Ok(None);
        };
        if let (Some(t), Some(end)) = (&e.text, e.end)
            && t.at == end as f64
        {
            return Ok(Some(t.len));
        }
        Ok(Some(
            self.run_str_read(idx, limit, false, |e| {
                let r = e
                    .length
                    .take()
                    .unwrap_or_else(|| StrRead::at_start(e.start));
                (r, Box::new(|e, r| e.length = Some(r)))
            })?
            .0,
        ))
    }

    fn text_now(&mut self, key: &[u16]) -> Result<Option<Utf16>, String> {
        if let Some(p) = &self.object {
            return Ok(self
                .object_idx
                .get(key)
                .and_then(|&i| crate::js::string_units(&p[i].1)));
        }
        let Some(&idx) = self.entries.get(key) else {
            return Ok(None);
        };
        let fast = match &self.slab[idx] {
            Entry::Str(e) if e.text.is_none() && e.needs_decoding && e.invalid_at.is_none() => {
                e.end.map(|end| (e.start, end))
            }
            Entry::Str(_) => None,
            Entry::Val { .. } => return Ok(None),
        };
        if let Some((start, end)) = fast
            && let Some(dec) = decode_json_str(&self.slice_units(start, end))
            && let Entry::Str(e) = &mut self.slab[idx]
        {
            e.text = Some(StrRead {
                at: end as f64,
                len: dec.len() as f64,
                text: dec,
            });
        }
        Ok(Some(
            self.run_str_read(idx, f64::INFINITY, true, |e| {
                let r = e.text.take().unwrap_or_else(|| StrRead::at_start(e.start));
                (r, Box::new(|e, r| e.text = Some(r)))
            })?
            .1,
        ))
    }

    fn prefix_now(&mut self, key: &[u16], max_len: f64) -> Result<Option<Utf16>, String> {
        if let Some(p) = &self.object {
            let Some(u) = self
                .object_idx
                .get(key)
                .and_then(|&i| crate::js::string_units(&p[i].1))
            else {
                return Ok(None);
            };
            let n = if max_len.is_nan() || max_len <= 0.0 {
                0
            } else if max_len.is_infinite() {
                u.len()
            } else {
                u.len().min(max_len as usize)
            };
            return Ok(Some(u[..n].to_vec()));
        }
        let Some(&idx) = self.entries.get(key) else {
            return Ok(None);
        };
        if !matches!(self.slab[idx], Entry::Str(_)) {
            return Ok(None);
        }
        let pk = f64_key(max_len);
        Ok(Some(
            self.run_str_read(idx, max_len, true, move |e| {
                let r = e
                    .prefixes
                    .remove(&pk)
                    .unwrap_or_else(|| StrRead::at_start(e.start));
                (
                    r,
                    Box::new(move |e, r| {
                        e.prefixes.insert(pk, r);
                    }),
                )
            })?
            .1,
        ))
    }

    fn value_now(&mut self, key: &[u16]) -> (Value, ValId) {
        if let Some(p) = &self.object {
            let Some(&i) = self.object_idx.get(key) else {
                return (crate::js::undefined(), ValId::Undef);
            };
            let f = &p[i].1;
            return if crate::js::string_units(f).is_some() {
                (crate::js::undefined(), ValId::Undef)
            } else {
                (f.clone(), val_id(f, i))
            };
        }
        let Some(&idx) = self.entries.get(key) else {
            return (crate::js::undefined(), ValId::Undef);
        };
        let (start, end) = match &self.slab[idx] {
            Entry::Val {
                start,
                end: Some(e),
                parsed,
                invalid,
            } if !invalid => {
                if let Some(v) = parsed {
                    return (v.clone(), val_id(v, idx));
                }
                (*start, *e)
            }
            _ => return (crate::js::undefined(), ValId::Undef),
        };
        if let Some(v) = parse_js_json(&self.slice_units(start, end)) {
            let id = val_id(&v, idx);
            if let Entry::Val { parsed, .. } = &mut self.slab[idx] {
                *parsed = Some(v.clone());
            }
            (v, id)
        } else {
            if let Entry::Val { invalid, .. } = &mut self.slab[idx] {
                *invalid = true;
            }
            self.invalid_val = true;
            (crate::js::undefined(), ValId::Undef)
        }
    }

    fn chunk_at(&self, at: f64) -> usize {
        let (mut lo, mut hi) = (0, self.ends.len());
        while lo < hi {
            let mid = (lo + hi) >> 1;
            if (self.ends[mid] as f64) <= at {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }

    fn slice_units(&self, start: usize, end: usize) -> Utf16 {
        if start >= end {
            return Vec::new();
        }
        let (first, last) = (self.chunk_at(start as f64), self.chunk_at((end - 1) as f64));
        let base = if first == 0 { 0 } else { self.ends[first - 1] };
        if first == last {
            return self.chunks[first][start - base..end - base].to_vec();
        }
        let mut out = Vec::with_capacity(end - start);
        out.extend_from_slice(&self.chunks[first][start - base..]);
        for c in &self.chunks[first + 1..last] {
            out.extend_from_slice(c);
        }
        out.extend_from_slice(&self.chunks[last][..end - self.ends[last - 1]]);
        out
    }

    fn slice_f64(&self, start: f64, end: f64) -> Result<Utf16, String> {
        if start >= end {
            return Ok(Vec::new());
        }
        let js_slice = |c: &[u16], s: f64, e: Option<f64>| -> Utf16 {
            let idx = |v: f64| -> usize {
                if v.is_nan() {
                    0
                } else if v.is_infinite() {
                    if v > 0.0 { c.len() } else { 0 }
                } else {
                    let t = v.trunc() as isize;
                    if t < 0 {
                        (c.len() as isize + t).max(0) as usize
                    } else {
                        (t as usize).min(c.len())
                    }
                }
            };
            let (a, b) = (idx(s), e.map_or(c.len(), idx));
            if a >= b { Vec::new() } else { c[a..b].to_vec() }
        };
        let (first, last) = (self.chunk_at(start), self.chunk_at(end - 1.0));
        let base = if first == 0 {
            0.0
        } else {
            self.ends[first - 1] as f64
        };
        let err = || "TypeError: Cannot read properties of undefined (reading 'slice')".to_string();
        let fc = self.chunks.get(first).ok_or_else(err)?;
        if first == last {
            return Ok(js_slice(fc, start - base, Some(end - base)));
        }
        let mut out = js_slice(fc, start - base, None);
        for c in &self.chunks[first + 1..last] {
            out.extend_from_slice(c);
        }
        let lc = self.chunks.get(last).ok_or_else(err)?;
        let lbase = if last == 0 {
            f64::NAN
        } else {
            self.ends[last - 1] as f64
        };
        out.extend_from_slice(&js_slice(lc, 0.0, Some(end - lbase)));
        Ok(out)
    }

    fn read_string(
        &mut self,
        entry_end: Option<usize>,
        needs_dec: bool,
        inv: &mut Option<usize>,
        read: &mut StrRead,
        limit: f64,
        mat: bool,
    ) -> Result<(), String> {
        let end = entry_end
            .unwrap_or(self.consumed)
            .min(inv.unwrap_or(usize::MAX))
            .min(self.invalid_at.unwrap_or(usize::MAX));
        if !needs_dec {
            let len = js_min(end as f64 - read.at, limit - read.len);
            if len <= 0.0 {
                return Ok(());
            }
            if mat {
                read.text
                    .extend_from_slice(&self.slice_f64(read.at, read.at + len)?);
            }
            read.at += len;
            read.len += len;
            return Ok(());
        }
        let mut ci = self.chunk_at(read.at);
        while read.at < end as f64 && read.len < limit {
            let at = read.at as usize;
            let base = if ci == 0 { 0 } else { self.ends[ci - 1] };
            let chunk = &self.chunks[ci];
            let rem = &chunk[at - base..chunk.len().min(end - base)];
            let bound = rem.iter().position(|&c| c == 0x5C || c <= 0x1F);
            let len = js_min(bound.unwrap_or(rem.len()) as f64, limit - read.len);
            if len > 0.0 {
                if mat {
                    read.text.extend_from_slice(&rem[..len as usize]);
                }
                read.at += len;
                read.len += len;
                if read.at as usize == base + chunk.len() {
                    ci += 1;
                }
                continue;
            }
            let ty = rem
                .get(1)
                .copied()
                .or_else(|| (at + 1 < end).then(|| self.chunks[ci + 1][0]));
            if rem[0] == 0x5C && ty.is_none() && entry_end.is_none() {
                return Ok(());
            }
            let (mut dec, mut w) = (None, 2usize);
            if rem[0] == 0x5C && ty == Some(0x75) {
                let hex = self.slice_units(at + 2, end.min(at + 6));
                if hex.iter().all(|&c| hex_val(c).is_some()) {
                    if hex.len() < 4 && entry_end.is_none() {
                        return Ok(());
                    }
                    dec = parse_hex4(&hex);
                }
                w = 6;
            } else if rem[0] == 0x5C
                && let Some(t) = ty
            {
                dec = simple_esc(t);
            }
            let Some(ch) = dec else {
                *inv = Some(at);
                self.invalid_val = true;
                return Ok(());
            };
            if mat {
                read.text.push(ch);
            }
            read.len += 1.0;
            read.at += w as f64;
            while ci < self.chunks.len() && read.at as usize >= self.ends[ci] {
                ci += 1;
            }
        }
        Ok(())
    }

    fn scan(&mut self) {
        if self.object.is_some() || self.consumed == self.size {
            return;
        }
        let mut i = self.chunk_at(self.consumed as f64);
        while i < self.chunks.len() && self.invalid_at.is_none() {
            let base = if i == 0 { 0 } else { self.ends[i - 1] };
            let len = self.chunks[i].len();
            let mut idx = self.consumed - base;
            while idx < len && self.mode != Mode::Invalid {
                if self.mode == Mode::String || (self.mode == Mode::Nested && self.nested_in_str) {
                    let end = self.string_boundary(i, idx);
                    self.consumed += end - idx;
                    idx = end;
                    if idx == len {
                        break;
                    }
                }
                let c = self.chunks[i][idx];
                self.step(c, self.consumed);
                self.consumed += 1;
                idx += 1;
            }
            i += 1;
        }
    }

    fn string_boundary(&mut self, ci: usize, start: usize) -> usize {
        let (mut at, len) = (start, self.chunks[ci].len());
        loop {
            let quote = self.chunks[ci][at..]
                .iter()
                .position(|&c| c == 0x22)
                .map(|p| at + p);
            let end = quote.unwrap_or(len);
            if self.mode == Mode::String
                && let Some(ei) = self.current
                && let Entry::Str(e) = &mut self.slab[ei]
                && !e.needs_decoding
                && self.chunks[ci][at..end]
                    .iter()
                    .any(|&c| c == 0x5C || c <= 0x1F)
            {
                e.needs_decoding = true;
            }
            let mut ss = end;
            while ss > at && self.chunks[ci][ss - 1] == 0x5C {
                ss -= 1;
            }
            let esc = ((end - ss) % 2 == 1) != (ss == at && self.escape);
            self.escape = quote.is_none() && esc;
            if quote.is_none() || !esc {
                return end;
            }
            at = quote.unwrap_or(len) + 1;
        }
    }

    fn fail(&mut self) {
        self.invalid_at = Some(self.consumed);
        self.mode = Mode::Invalid;
        self.current = None;
    }

    fn open(&mut self, entry: Entry) {
        if !self.entries.contains_key(&self.key) {
            self.order.push(self.key.clone());
        }
        let idx = self.slab.len();
        self.slab.push(entry);
        self.entries.insert(self.key.clone(), idx);
        self.current = Some(idx);
    }

    fn step(&mut self, c: u16, at: usize) {
        match self.mode {
            Mode::Root => {
                if is_ws(c) {
                } else if c == 0x7B {
                    self.mode = Mode::KeyOrEnd;
                } else {
                    self.fail();
                }
            }
            Mode::KeyOrEnd => {
                if is_ws(c) {
                } else if c == 0x7D {
                    self.mode = Mode::Closed;
                } else if c == 0x22 {
                    self.begin_key(at);
                } else {
                    self.fail();
                }
            }
            Mode::KeyOnly => {
                if is_ws(c) {
                } else if c == 0x22 {
                    self.begin_key(at);
                } else {
                    self.fail();
                }
            }
            Mode::Key => {
                if c < 0x20 {
                    self.fail();
                } else if self.escape {
                    self.escape = false;
                } else if c == 0x5C {
                    self.escape = true;
                    self.key_escaped = true;
                } else if c == 0x22 {
                    let raw = self.slice_units(self.key_start, at);
                    if self.key_escaped {
                        match decode_json_str(&raw) {
                            Some(k) => self.key = k,
                            None => {
                                self.fail();
                                return;
                            }
                        }
                    } else {
                        self.key = raw;
                    }
                    self.mode = Mode::Colon;
                }
            }
            Mode::Colon => {
                if is_ws(c) {
                } else if c == 0x3A {
                    self.mode = Mode::Value;
                } else {
                    self.fail();
                }
            }
            Mode::Value => {
                if is_ws(c) {
                    return;
                }
                if c == 0x22 {
                    self.open(Entry::Str(StrEntry {
                        start: at + 1,
                        end: None,
                        needs_decoding: false,
                        invalid_at: None,
                        length: None,
                        text: None,
                        prefixes: HashMap::new(),
                    }));
                    self.escape = false;
                    self.mode = Mode::String;
                } else if matches!(c, 0x7D | 0x2C | 0x3A | 0x5D) {
                    self.fail();
                } else {
                    self.open(Entry::Val {
                        start: at,
                        end: None,
                        parsed: None,
                        invalid: false,
                    });
                    if c == 0x7B || c == 0x5B {
                        self.mode = Mode::Nested;
                        self.nested_ends = vec![if c == 0x7B { 0x7D } else { 0x5D }];
                        self.nested_in_str = false;
                        self.escape = false;
                    } else {
                        self.mode = Mode::Scalar;
                    }
                }
            }
            Mode::String => {
                if let Some(ei) = self.current
                    && let Entry::Str(e) = &mut self.slab[ei]
                {
                    e.end = Some(at);
                }
                self.current = None;
                self.mode = Mode::CommaOrEnd;
            }
            Mode::Scalar => {
                if c == 0x2C || c == 0x7D || is_ws(c) {
                    if let Some(ei) = self.current
                        && let Entry::Val { end, .. } = &mut self.slab[ei]
                    {
                        *end = Some(at);
                    }
                    self.current = None;
                    self.mode = if c == 0x2C {
                        Mode::KeyOnly
                    } else if c == 0x7D {
                        Mode::Closed
                    } else {
                        Mode::CommaOrEnd
                    };
                }
            }
            Mode::Nested => {
                if self.nested_in_str {
                    self.nested_in_str = false;
                } else if c == 0x22 {
                    self.nested_in_str = true;
                } else if c == 0x7B || c == 0x5B {
                    self.nested_ends.push(if c == 0x7B { 0x7D } else { 0x5D });
                } else if c == 0x7D || c == 0x5D {
                    if self.nested_ends.pop() != Some(c) {
                        self.fail();
                        return;
                    }
                    if self.nested_ends.is_empty() {
                        if let Some(ei) = self.current
                            && let Entry::Val { end, .. } = &mut self.slab[ei]
                        {
                            *end = Some(at + 1);
                        }
                        self.current = None;
                        self.mode = Mode::CommaOrEnd;
                    }
                }
            }
            Mode::CommaOrEnd => {
                if is_ws(c) {
                } else if c == 0x2C {
                    self.mode = Mode::KeyOnly;
                } else if c == 0x7D {
                    self.mode = Mode::Closed;
                } else {
                    self.fail();
                }
            }
            Mode::Closed => {
                if !is_ws(c) {
                    self.fail();
                }
            }
            Mode::Invalid => {}
        }
    }

    fn begin_key(&mut self, at: usize) {
        self.mode = Mode::Key;
        self.key_start = at + 1;
        self.key_escaped = false;
        self.escape = false;
    }
}

fn opt_num(v: Option<f64>) -> Value {
    v.map_or_else(crate::js::undefined, crate::js::number)
}

fn opt_u16(v: Option<Utf16>) -> Value {
    v.map_or_else(crate::js::undefined, |u| crate::js::utf16_string(&u))
}

fn keys_val(keys: &[Utf16]) -> Value {
    Value::Array(keys.iter().map(|k| crate::js::utf16_string(k)).collect())
}

fn read_field(
    v: &mut PartialArguments,
    key: &[u16],
    pmax: f64,
    emax: f64,
    with_before: bool,
) -> Result<Value, String> {
    let before = with_before.then(|| v.complete(key));
    let len = v.string_length(key, 1.0, 0.0)?;
    let prefix = v.text_prefix(key, pmax)?;
    let exceeds = v.string_exceeds(key, emax)?;
    let text = v.text(key)?;
    let value = v.value(key);
    let (has, complete) = (v.has(key), v.complete(key));
    Ok(if let Some(cb) = before {
        json!({ "key": crate::js::utf16_string(key), "has": has, "completeBefore": cb, "complete": complete, "length": opt_num(len), "prefix": opt_u16(prefix), "exceeds": exceeds, "text": opt_u16(text), "value": value })
    } else {
        json!({ "key": crate::js::utf16_string(key), "has": has, "complete": complete, "length": opt_num(len), "prefix": opt_u16(prefix), "exceeds": exceeds, "text": opt_u16(text), "value": value })
    })
}

/// Port of `inspectPartialJsonText` (`src/index.ts:10`).
pub fn inspect_partial_json_text(
    text: String,
    extra_keys: Vec<String>,
    prefix_max: f64,
    exceeds_max: f64,
) -> Result<Value, String> {
    let mut view = PartialArguments::from_text(&text);
    let keys = view.keys();
    let mut all = keys.clone();
    for k in extra_keys {
        let ku = u16s(&k);
        if !all.contains(&ku) {
            all.push(ku);
        }
    }
    let fields: Vec<Value> = all
        .iter()
        .map(|k| read_field(&mut view, k, prefix_max, exceeds_max, true))
        .collect::<Result<_, _>>()?;
    Ok(
        json!({ "isSealed": view.sealed, "closed": view.closed(), "invalid": view.invalid(), "keys": keys_val(&keys), "fields": fields }),
    )
}

/// Port of `inspectPartialJsonStream` (`src/index.ts:51`).
pub fn inspect_partial_json_stream(
    chunks: Vec<String>,
    watch_keys: Vec<String>,
    prefix_max: f64,
    exceeds_max: f64,
) -> Result<Value, String> {
    let mut view = PartialArguments::default();
    let watch: Vec<Utf16> = watch_keys.iter().map(|k| u16s(k)).collect();
    let read_all = |v: &mut PartialArguments| -> Result<Value, String> {
        let keys = v.keys();
        let fields: Vec<Value> = watch
            .iter()
            .map(|k| read_field(v, k, prefix_max, exceeds_max, false))
            .collect::<Result<_, _>>()?;
        Ok(
            json!({ "closed": v.closed(), "invalid": v.invalid(), "keys": keys_val(&keys), "fields": fields }),
        )
    };
    let initial = read_all(&mut view)?;
    let mut steps = Vec::with_capacity(chunks.len());
    for chunk in &chunks {
        view.append(chunk)?;
        let (changed, changed_again) = (view.refresh()?, view.refresh()?);
        steps.push(json!({ "changed": changed, "changedAgain": changed_again, "state": read_all(&mut view)? }));
    }
    Ok(json!({ "isSealed": view.sealed, "initial": initial, "steps": steps }))
}

/// Port of `inspectPartialJsonLengthSteps` (`src/index.ts:104`).
pub fn inspect_partial_json_length_steps(
    chunks: Vec<String>,
    key: String,
    step: f64,
    offset: f64,
) -> Result<Value, String> {
    let (mut view, ku) = (PartialArguments::default(), u16s(&key));
    let initial = view.string_length(&ku, step, offset)?;
    let mut steps = Vec::with_capacity(chunks.len());
    for chunk in &chunks {
        view.append(chunk)?;
        let changed = view.refresh()?;
        let length = view.string_length(&ku, step, offset)?;
        steps.push(json!({ "changed": changed, "length": opt_num(length) }));
    }
    let (fc, fi, fk, cl) = (
        view.complete(&ku),
        view.invalid(),
        view.keys(),
        view.closed(),
    );
    Ok(
        json!({ "initialLength": opt_num(initial), "steps": steps, "finalComplete": fc, "finalInvalid": fi, "finalKeys": keys_val(&fk), "closed": cl }),
    )
}

/// Port of `inspectPartialJsonSettle` (`src/index.ts:130`).
pub fn inspect_partial_json_settle(
    head_chunks: Vec<String>,
    tail_chunks: Vec<String>,
    final_text: String,
    watch_keys: Vec<String>,
) -> Result<Value, String> {
    let mut view = PartialArguments::default();
    let watch: Vec<Utf16> = watch_keys.iter().map(|k| u16s(k)).collect();
    for c in &head_chunks {
        view.append(c)?;
    }
    let mut before = Vec::with_capacity(watch.len());
    for k in &watch {
        let (has, complete, len, text, val) = (
            view.has(k),
            view.complete(k),
            view.string_length(k, 1.0, 0.0)?,
            view.text(k)?,
            view.value(k),
        );
        before.push(json!({ "key": crate::js::utf16_string(k), "has": has, "complete": complete, "length": opt_num(len), "text": opt_u16(text), "value": val }));
    }
    for c in &tail_chunks {
        view.append(c)?;
    }
    let repl = view.settle_in_place(&final_text);
    let (reused, view_sealed) = (repl.is_none(), view.sealed);
    let mut owned;
    let settled = match repl {
        Some(f) => {
            owned = f;
            &mut owned
        }
        None => &mut view,
    };
    let (r1, r2) = (settled.refresh()?, settled.refresh()?);
    let mut after = Vec::with_capacity(watch.len());
    for k in &watch {
        let (len, text, val, has, complete) = (
            settled.string_length(k, 1.0, 0.0)?,
            settled.text(k)?,
            settled.value(k),
            settled.has(k),
            settled.complete(k),
        );
        after.push(json!({ "key": crate::js::utf16_string(k), "has": has, "complete": complete, "length": opt_num(len), "text": opt_u16(text), "value": val }));
    }
    Ok(json!({
        "reused": reused, "viewSealed": view_sealed, "settledSealed": settled.sealed,
        "closed": settled.closed(), "invalid": settled.invalid(), "refreshAfterSettle": r1, "refreshSecond": r2,
        "keys": keys_val(&settled.keys()), "before": before, "after": after,
    }))
}

/// Port of `inspectPartialJsonObject` (`src/index.ts:179`).
pub fn inspect_partial_json_object(
    value: Value,
    extra_keys: Vec<String>,
    prefix_max: f64,
    exceeds_max: f64,
) -> Result<Value, String> {
    let mut view = PartialArguments::from_object(value);
    let keys = view.keys();
    let mut all = keys.clone();
    for k in extra_keys {
        let ku = u16s(&k);
        if !all.contains(&ku) {
            all.push(ku);
        }
    }
    let mut fields = Vec::with_capacity(all.len());
    for k in &all {
        let (has, complete, len, prefix, exceeds, text, val) = (
            view.has(k),
            view.complete(k),
            view.string_length(k, 1.0, 0.0)?,
            view.text_prefix(k, prefix_max)?,
            view.string_exceeds(k, exceeds_max)?,
            view.text(k)?,
            view.value(k),
        );
        fields.push(json!({ "key": crate::js::utf16_string(k), "has": has, "complete": complete, "length": opt_num(len), "prefix": opt_u16(prefix), "exceeds": exceeds, "text": opt_u16(text), "value": val }));
    }
    Ok(
        json!({ "isSealed": view.sealed, "closed": view.closed(), "invalid": view.invalid(), "keys": keys_val(&keys), "fields": fields }),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn text_escapes_surrogates_and_nested() {
        let out = inspect_partial_json_text(
            r#"{"file_path":"src/a.ts","content":"a\n\u4e2d\ud83d\ude00","n":-1.5e3,"t":true}"#
                .into(),
            vec!["missing".into()],
            4.0,
            4.0,
        )
        .unwrap();
        assert_eq!(out["invalid"], json!(false));
        assert_eq!(out["keys"], json!(["file_path", "content", "n", "t"]));
        assert_eq!(out["fields"][1]["text"], json!("a\n中😀"));
        assert_eq!(
            out["fields"][1]["prefix"],
            json!({"$utf16": [0x61, 0x0A, 0x4E2D, 0xD83D]})
        );
        assert_eq!(out["fields"][2]["value"], json!(-1500));
    }

    #[test]
    fn stream_steps_settle_and_object() {
        let s = inspect_partial_json_stream(
            vec![r#"{"c":"\ud83"#.into(), "d".into(), r#"\ude00"}"#.into()],
            vec!["c".into()],
            1.0,
            1.0,
        )
        .unwrap();
        assert_eq!(
            s["steps"][1]["state"]["fields"][0]["text"],
            json!({"$utf16": [0xD83D]})
        );
        assert_eq!(s["steps"][2]["state"]["fields"][0]["text"], json!("😀"));
        let st = inspect_partial_json_length_steps(
            vec![
                r#"{"c":""#.into(),
                "a".into(),
                "b".into(),
                "c".into(),
                r#""}"#.into(),
            ],
            "c".into(),
            2.0,
            0.0,
        )
        .unwrap();
        assert_eq!(st["steps"][1]["changed"], json!(true));
        assert_eq!(st["steps"][2]["changed"], json!(false));
        let se = inspect_partial_json_settle(
            vec![r#"{"a":"ab\q"}"#.into()],
            vec![],
            r#"{"a":"ab\n"}"#.into(),
            vec!["a".into()],
        )
        .unwrap();
        assert_eq!(se["reused"], json!(false));
        assert_eq!(se["after"][0]["text"], json!("ab\n"));
        let ob =
            inspect_partial_json_object(json!({"a": "hello"}), vec!["__proto__".into()], 3.0, 3.0)
                .unwrap();
        assert_eq!(ob["fields"][0]["prefix"], json!("hel"));
        assert_eq!(ob["fields"][1]["has"], json!(false));
    }
}
