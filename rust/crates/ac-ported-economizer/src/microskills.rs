use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use serde::{Deserialize, Serialize};

pub const K_PROMOTE: usize = 3;
pub const GAMMA: f64 = 0.8;
pub const LAMBDA: f64 = 5.0;
pub const SCORE_FLOOR: f64 = 0.0;
pub const FIRE_GATE: f64 = 0.40;
pub const FIRE_MIN_N: u32 = 4;
pub const MAX_FACTS: usize = 4;
pub const MAX_TOKENS: usize = 150;
pub const MAX_CHARS: usize = MAX_TOKENS * 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FactState {
    Candidate,
    Active,
    Retired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactLifecycle {
    pub state: FactState,
    pub high_stakes: bool,
    pub confirms: Vec<u32>,
    pub contradicts: Vec<u32>,
    pub fire_num: u32,
    pub fire_den: u32,
}

impl FactLifecycle {
    pub fn new(high_stakes: bool) -> Self {
        Self {
            state: FactState::Candidate,
            high_stakes,
            confirms: Vec::new(),
            contradicts: Vec::new(),
            fire_num: 0,
            fire_den: 0,
        }
    }

    pub fn score(&self, now: u32) -> f64 {
        let pos: f64 = self
            .confirms
            .iter()
            .map(|&i| GAMMA.powi(now.saturating_sub(i) as i32))
            .sum();
        let neg: f64 = self
            .contradicts
            .iter()
            .map(|&i| GAMMA.powi(now.saturating_sub(i) as i32))
            .sum();
        pos - LAMBDA * neg
    }

    pub fn record_confirm(&mut self, now: u32, fired: bool) {
        self.confirms.push(now);
        self.fire_den += 1;
        if fired {
            self.fire_num += 1;
        }
        if self.state == FactState::Candidate && self.confirms.len() >= K_PROMOTE {
            self.state = FactState::Active;
        }
    }

    pub fn record_contradict(&mut self, now: u32) {
        self.contradicts.push(now);
        self.fire_den += 1;
        if self.high_stakes || self.state == FactState::Candidate || self.score(now) < SCORE_FLOOR {
            self.state = FactState::Retired;
        }
    }

    pub fn firing_rate(&self) -> f64 {
        if self.fire_den == 0 {
            0.0
        } else {
            f64::from(self.fire_num) / f64::from(self.fire_den)
        }
    }

    pub fn injectable(&self) -> bool {
        self.state == FactState::Active
            && self.fire_den >= FIRE_MIN_N
            && self.firing_rate() >= FIRE_GATE
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvFact {
    pub id: String,
    pub family: String,
    pub claim: String,
    pub priority: u8,
    pub life: FactLifecycle,
}

pub fn lint_ok(claim: &str) -> bool {
    let re = Regex::new(
        r"(?i)\b(skip|no need|don'?t|do not|stop|done|completed?|finish(?:ed)?|verify|verification|instead of (?:running|testing))\b",
    )
    .unwrap_or_else(|_| unreachable!("static regex"));
    !re.is_match(claim)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EnvFactsDistiller {
    pub now: u32,
    pub facts: BTreeMap<String, EnvFact>,
    pub forgotten: BTreeSet<String>,
}

impl EnvFactsDistiller {
    pub fn observe_confirmation(
        &mut self,
        id: &str,
        family: &str,
        claim: &str,
        priority: u8,
        high_stakes: bool,
        fired: bool,
    ) {
        if self.forgotten.contains(id) {
            return;
        }
        self.now += 1;
        let now = self.now;
        let entry = self
            .facts
            .entry(id.to_string())
            .or_insert_with(|| EnvFact {
                id: id.to_string(),
                family: family.to_string(),
                claim: claim.to_string(),
                priority,
                life: FactLifecycle::new(high_stakes),
            });
        entry.claim = claim.to_string();
        entry.life.record_confirm(now, fired);
    }

    pub fn observe_contradiction(&mut self, id: &str) {
        self.now += 1;
        let now = self.now;
        if let Some(f) = self.facts.get_mut(id) {
            f.life.record_contradict(now);
        }
    }

    pub fn forget(&mut self, id: &str) {
        self.facts.remove(id);
        self.forgotten.insert(id.to_string());
    }

    /// Selects up to `MAX_FACTS` (4) injectable facts bounded by `MAX_TOKENS` (150 -> 600 chars).
    pub fn render_block(&self) -> (String, Vec<String>) {
        let mut eligible: Vec<&EnvFact> = self
            .facts
            .values()
            .filter(|f| f.life.injectable() && !f.claim.is_empty() && lint_ok(&f.claim))
            .collect();

        eligible.sort_by(|a, b| {
            a.priority
                .cmp(&b.priority)
                .then_with(|| b.life.firing_rate().total_cmp(&a.life.firing_rate()))
                .then_with(|| a.id.cmp(&b.id))
        });

        let header = "## Environment Notes (Learned)\n";
        let mut rendered = String::from(header);
        let mut selected_ids = Vec::new();

        for fact in eligible {
            if selected_ids.len() >= MAX_FACTS {
                break;
            }
            let line = format!("- {}\n", fact.claim);
            if rendered.len() + line.len() > MAX_CHARS {
                continue;
            }
            rendered.push_str(&line);
            selected_ids.push(fact.id.clone());
        }

        if selected_ids.is_empty() {
            (String::new(), Vec::new())
        } else {
            (rendered, selected_ids)
        }
    }
}
