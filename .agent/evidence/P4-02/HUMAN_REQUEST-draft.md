# HUMAN_REQUEST (draft) - P4-02 / HG-3: sign runtime packs in CI

Status: the signing and verification process was rehearsed locally with a throw-away key
(`sign-flow.log`). The real workflow was NOT run (it needs the production secret).

## What a human must do
1. Confirm the GitHub secret `PACK_SIGNING_KEY_B64` exists in the repo/environment and holds the
   Ed25519 PKCS#8 private key matching `rust/crates/ac-backend/keys/pack-current.pub.pem`
   (either the PEM text itself or the PEM file base64-encoded; both are accepted).
2. GitHub -> Actions -> "Build & Sign Runtime Packs" -> Run workflow (the only trigger is
   `workflow_dispatch`). Suggested inputs: `pack_version=1.0.0`, `packs=all`, `archs=all`,
   `publish_release=false` for a first dry run.
3. Check the job log: the step "Sign PackManifest JSON files" must finish green. It fails the job
   unless every manifest verifies against the embedded `pack-current` (or `pack-next`) public key.
4. Download artifacts `runtime-packs-arm64-v8a` and `runtime-packs-x86_64`. Each pack needs a
   `.manifest.json` carrying `ed25519_signature_b64`. Locally run:
   `python packs/scripts/sign-pack.py verify --manifest <m.json> --archive <pack.tar.zst> --public-key-file rust/crates/ac-backend/keys/pack-current.pub.pem`
   and expect exit code 0.
5. Never paste the secret or the private key into logs, chat, or the repo.

## Expected failure modes
- Secret missing: step exits 1 with "Secret PACK_SIGNING_KEY_B64 is required".
- Secret holds a key that is not the pack-current/pack-next private key: step exits 1 with
  "does not verify against the embedded ... public keys".
