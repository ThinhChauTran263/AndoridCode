//! SHA-256 prefix-binding for Anthropic signed thinking blocks (ported from deepseek-harness `prefix-binding.ts`).

use sha2::{Digest, Sha256};

const DIGEST_SEED: &str = "androidcode/prefix-binding/v1";

pub fn compute_prefix_digest(system_prompt: &str, tool_names: &[&str], prior_messages_json: &[String]) -> String {
    let mut running = Sha256::digest(DIGEST_SEED.as_bytes()).to_vec();

    let mut h = Sha256::new();
    h.update(&running);
    h.update(b"\0");
    h.update(system_prompt.as_bytes());
    h.update(b"\0");
    for t in tool_names {
        h.update(t.as_bytes());
        h.update(b",");
    }
    running = h.finalize().to_vec();

    for msg in prior_messages_json {
        let mut mh = Sha256::new();
        mh.update(&running);
        mh.update(b"\0");
        mh.update(msg.as_bytes());
        running = mh.finalize().to_vec();
    }

    hex::encode(running)
}
