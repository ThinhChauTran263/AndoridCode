# Provenance — `ac-ported-zcode`

- **Upstream Source**: `ZCode` v4.2.0 (`zai-org/ZCode`)
- **License**: Apache License 2.0 (`Copyright 2026 Z.AI Co., Ltd`)
- **Porting Policy**: Exact 1:1 Rust port of ZCode's standalone BYOK provider catalog, 5-layer model config overlay resolver, Restricted CEL `model-option-map` evaluator, and API wire-normalization helpers. Zero direct build/import references to external reference directories.
- **Included (100% BYOK)**:
  - `data/zcode-builtin-byok.json` ← `config/provider/zcode-builtin.json` (revision 53) with all 37 BYOK `templateRules`, 88 `modelRules`, 78 `modelApiRules`, 59 `providerSiteRules`, and 351 `templateModelRules`.
  - `src/cel.rs` ← `packages/model-option-map/src/{tokenizer,parser,evaluator,merge-patch}.ts`.
  - `src/resolver.rs` ← `packages/provider/src/config/{model-config,provider-data-schema}.ts` & `packages/provider/src/config-overlay.ts`.
  - `src/wire.rs` ← `apps/zcode-cli/packages/adapters/src/model/{model-execution,model-request-headers,opencode-session}.ts` & `packages/shared/src/openrouter-attribution.ts`.
- **Explicitly Excluded (Proprietary Server Dependencies)**:
  - All 10 `providerId: "account:*"` ZCode OAuth account plans and `official-coding-plan-gateway.ts` gateway redirections.
