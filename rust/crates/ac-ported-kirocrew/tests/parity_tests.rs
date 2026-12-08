#![forbid(unsafe_code)]

use ac_ported_kirocrew::pem_scan::{has_no_end_after, last_end_start};
use ac_ported_kirocrew::secret_entropy::{
    looks_like_secret_key, shannon_entropy, text_contains_bare_secret,
};
use ac_ported_kirocrew::security_diagnostics::{
    annotate_refusal, case_distinct_names, refusal_diagnostic, refusal_rule_id,
};
use ac_ported_kirocrew::skills_dedupe::{
    build_dedupe_prompt, parse_dedupe_verdict, DedupeVerdict, SkillMetaSummary,
};

#[test]
fn kirocrew_security_and_skills_match_exact_python_parity_vectors() {
    // 1. Leak-free refusal diagnostic exact line parity
    let diag = refusal_diagnostic(
        "sensitive-path.ssh",
        "path_fence",
        "cat /Users/alice/.ssh/id_rsa",
        Some((4, 28)),
    );
    assert_eq!(
        diag.as_line(),
        "Refusal diagnostic: rule=sensitive-path.ssh component=path_fence span=4..28 shape=len=24,seen=24,upper=1,lower=17,digit=0,sep=4,space=0,symbol=2,other=0"
    );
    let annotated = annotate_refusal("Blocked sensitive path", &diag);
    assert!(!annotated.contains("id_rsa"));
    assert_eq!(refusal_rule_id(&annotated), "sensitive-path.ssh");

    // 2. Shell case-distinct variable renaming exact parity
    assert_eq!(
        case_distinct_names("S=foo; s=bar; echo $S ${s}").as_deref(),
        Some("S=foo; s_kc1=bar; echo $S ${s_kc1}")
    );

    // 3. Linear-time PEM END scanner exact offset parity
    let pem = "-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY-----";
    assert_eq!(last_end_start(pem), 36);
    assert!(!has_no_end_after(pem, 0, 36));
    let unclosed = "-----BEGIN PRIVATE KEY-----\nbody";
    assert_eq!(last_end_start(unclosed), -1);
    assert!(has_no_end_after(unclosed, 0, -1));

    // 4. Whole-token tri-state skill dedupe verdict exact parity
    let keys = &["auto/deploy-helper", "auto/deploy-helper-v2"];
    assert_eq!(
        parse_dedupe_verdict("No update needed; DUP auto/deploy-helper", keys),
        DedupeVerdict::Dup("auto/deploy-helper".into())
    );
    let prompt = build_dedupe_prompt(
        &SkillMetaSummary {
            key: "auto/new-helper".into(),
            description: "Deploys service safely".into(),
            triggers: "deploy".into(),
        },
        &[SkillMetaSummary {
            key: "auto/deploy-helper".into(),
            description: "Deploys service".into(),
            triggers: "deploy".into(),
        }],
    );
    assert!(prompt.contains("DUP <key>"));
    assert!(prompt.contains("UPDATE <key>"));

    // 5. 7-gate bare AWS-secret entropy detector bit-identical Shannon entropy parity
    let token = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYz9Q2K8H4M7";
    let ent = shannon_entropy(token);
    assert!(
        (ent - 5.003_055_907_333_277_f64).abs() < 1e-12,
        "expected 5.003055907333277, got {ent}"
    );
    assert!(looks_like_secret_key(token));
    assert!(text_contains_bare_secret(&format!("AWS_SECRET={token}")));
    assert!(!text_contains_bare_secret(
        "0123456789abcdef0123456789abcdef01234567"
    ));
}
