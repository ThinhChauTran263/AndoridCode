import { useCallback, useEffect, useState } from "react";
import type { IChannel } from "@zcode/rpc";
import { Check, Copy, KeyRound, Plug, RefreshCw, ShieldAlert, ShieldCheck, Trash2 } from "lucide-react";

/* Settings -> Hosts (P2-05). Talks to the `hosts.*` methods of the androidcode-extensions channel.
 * Only the PUBLIC half of a key ever reaches this component (I-4); a changed host key is shown as a
 * hard block with no way to accept it from here (I-8). */

export interface HostRow {
  id: string;
  label: string;
  address: string;
  port: number;
  user: string;
  key_ref: string;
  jump: string;
  workdir: string;
  container: string;
  container_image?: string;
  pinnedFingerprint: string | null;
}

export type HostKeyStateName = "unknown" | "matched" | "mismatch";

export interface HostKeyCheckResult {
  host: string;
  port: number;
  state: HostKeyStateName;
  key_type: string;
  fingerprint_sha256: string;
  expected_fingerprint?: string | null;
}

export interface HostTestResult {
  host_id: string;
  latency_ms: number;
  probe: { complete: boolean; os: string; arch: string };
  capabilities: string[];
}

interface HostsListResult {
  hosts: HostRow[];
  keyRefPrefix: string;
}

interface PublicKeyResult {
  keyId: string;
  publicKeyOpenssh: string;
  fingerprintSha256: string;
  algorithm: string;
}

interface HostDraft {
  id: string;
  label: string;
  address: string;
  port: string;
  user: string;
  keyRef: string;
  jump: string;
  containerImage: string;
}

const EMPTY_DRAFT: HostDraft = {
  id: "",
  label: "",
  address: "",
  port: "22",
  user: "",
  keyRef: "",
  jump: "",
  containerImage: "",
};

/** Pure helper: the id used for a new host's key reference. */
export function defaultKeyRef(prefix: string, id: string): string {
  return id.trim() ? `${prefix}${id.trim()}` : "";
}

export function describeError(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export function isHostKeyMismatch(message: string): boolean {
  return /mismatch/i.test(message);
}

export interface HostsTabProps {
  channel: IChannel | null;
}

export function HostsTab({ channel }: HostsTabProps) {
  const [hosts, setHosts] = useState<HostRow[]>([]);
  const [prefix, setPrefix] = useState("keystore:ssh/");
  const [draft, setDraft] = useState<HostDraft>(EMPTY_DRAFT);
  const [busy, setBusy] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [blocked, setBlocked] = useState<Record<string, string>>({});
  const [checks, setChecks] = useState<Record<string, HostKeyCheckResult>>({});
  const [tests, setTests] = useState<Record<string, HostTestResult>>({});
  const [pubKeys, setPubKeys] = useState<Record<string, PublicKeyResult>>({});

  const apply = useCallback((res: HostsListResult) => {
    setHosts(res.hosts);
    setPrefix(res.keyRefPrefix);
  }, []);

  const call = useCallback(
    async <T,>(method: string, arg: unknown, key: string): Promise<T | undefined> => {
      if (!channel) {
        setNotice("Bridge disconnected");
        return undefined;
      }
      setBusy(key);
      try {
        const res = await channel.call<T>(method, arg);
        setNotice(null);
        return res;
      } catch (err) {
        const message = describeError(err);
        if (isHostKeyMismatch(message) && typeof arg === "object" && arg !== null && "id" in arg) {
          setBlocked((prev) => ({ ...prev, [String((arg as { id: unknown }).id)]: message }));
        }
        setNotice(message);
        return undefined;
      } finally {
        setBusy(null);
      }
    },
    [channel],
  );

  const refresh = useCallback(async () => {
    const res = await call<HostsListResult>("hosts.list", {}, "list");
    if (res) apply(res);
  }, [apply, call]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const onSave = async () => {
    const port = Number.parseInt(draft.port, 10);
    const res = await call<HostsListResult>(
      "hosts.save",
      {
        host: {
          id: draft.id.trim(),
          label: draft.label.trim(),
          address: draft.address.trim(),
          port: Number.isFinite(port) ? port : 22,
          user: draft.user.trim(),
          key_ref: draft.keyRef.trim() || defaultKeyRef(prefix, draft.id),
          jump: draft.jump.trim(),
          container_image: draft.containerImage.trim(),
        },
      },
      "save",
    );
    if (res) {
      apply(res);
      setDraft(EMPTY_DRAFT);
    }
  };

  const onRemove = async (id: string) => {
    const res = await call<HostsListResult>("hosts.remove", { id }, `remove:${id}`);
    if (res) apply(res);
  };

  const onCheck = async (id: string) => {
    setBlocked((prev) => {
      const { [id]: _drop, ...rest } = prev;
      return rest;
    });
    const res = await call<HostKeyCheckResult>("hosts.checkHostKey", { id }, `check:${id}`);
    if (res) {
      setChecks((prev) => ({ ...prev, [id]: res }));
      if (res.state === "mismatch") {
        setBlocked((prev) => ({
          ...prev,
          [id]: `Host key changed. Pinned ${res.expected_fingerprint ?? "?"}, server presents ${res.fingerprint_sha256}. Connection blocked.`,
        }));
      }
    }
  };

  const onTrust = async (id: string, fingerprint: string) => {
    const res = await call<{ pinned: boolean }>("hosts.trustHostKey", { id, fingerprint }, `trust:${id}`);
    if (res?.pinned) {
      await onCheck(id);
      await refresh();
    }
  };

  const onTest = async (id: string) => {
    const res = await call<HostTestResult>("hosts.test", { id }, `test:${id}`);
    if (res) setTests((prev) => ({ ...prev, [id]: res }));
  };

  const onPublicKey = async (id: string, generate: boolean) => {
    const res = await call<PublicKeyResult>(generate ? "hosts.generateKey" : "hosts.publicKey", { id }, `key:${id}`);
    if (res) setPubKeys((prev) => ({ ...prev, [id]: res }));
  };

  const onCopy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setNotice("Public key copied");
    } catch (err) {
      setNotice(describeError(err));
    }
  };

  const field = (label: string, key: keyof HostDraft, placeholder?: string) => (
    <label className="flex flex-col gap-0.5 text-ui-xs text-foreground-subtle">
      {label}
      <input
        value={draft[key]}
        placeholder={placeholder}
        onChange={(e) => setDraft((d) => ({ ...d, [key]: e.target.value }))}
        className="rounded-md border border-border bg-card px-2 py-1 text-ui-sm text-foreground"
      />
    </label>
  );

  return (
    <div className="space-y-3" data-testid="hosts-tab">
      <div className="flex items-center justify-between">
        <h3 className="text-ui-sm font-semibold text-foreground">Hosts</h3>
        <button
          type="button"
          onClick={() => void refresh()}
          className="ac-touch-target inline-flex items-center gap-1 rounded-md px-2 py-1 text-ui-xs text-foreground-subtle hover:bg-surface-hover"
        >
          <RefreshCw className="size-3.5" aria-hidden="true" />
          Refresh
        </button>
      </div>

      {notice && <div className="rounded-md bg-surface px-2 py-1 text-ui-xs text-foreground-subtle">{notice}</div>}

      {hosts.length === 0 && <p className="text-ui-xs text-foreground-subtle">No hosts yet. Add one below.</p>}

      {hosts.map((h) => {
        const check = checks[h.id];
        const test = tests[h.id];
        const key = pubKeys[h.id];
        const block = blocked[h.id];
        const working = busy?.endsWith(`:${h.id}`) ?? false;
        return (
          <div key={h.id} className="space-y-2 rounded-lg border border-border bg-card p-2.5">
            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0">
                <div className="truncate text-ui-sm font-medium text-foreground">{h.label || h.id}</div>
                <div className="truncate text-ui-xs text-foreground-subtle">
                  {h.user}@{h.address}:{h.port}
                  {h.jump ? ` via ${h.jump}` : ""}
                </div>
                <div className="truncate text-ui-xs text-foreground-subtle">
                  {h.pinnedFingerprint ? `Pinned ${h.pinnedFingerprint}` : "Host key not trusted yet"}
                </div>
                {h.container_image && (
                  <div className="truncate font-mono text-[11px] text-foreground-subtle">
                    Container ({h.container}): {h.container_image}
                  </div>
                )}
              </div>
              <button
                type="button"
                aria-label={`Remove ${h.id}`}
                disabled={working}
                onClick={() => void onRemove(h.id)}
                className="ac-touch-target rounded-md p-1 text-foreground-subtle hover:bg-surface-hover"
              >
                <Trash2 className="size-3.5" aria-hidden="true" />
              </button>
            </div>

            <div className="flex flex-wrap gap-1.5">
              <button type="button" disabled={working} onClick={() => void onCheck(h.id)} className="ac-touch-target inline-flex items-center gap-1 rounded-md px-2 py-1 text-ui-xs ring-1 ring-border">
                <ShieldCheck className="size-3.5" aria-hidden="true" />
                Check host key
              </button>
              <button type="button" disabled={working || Boolean(block)} onClick={() => void onTest(h.id)} className="ac-touch-target inline-flex items-center gap-1 rounded-md px-2 py-1 text-ui-xs ring-1 ring-border">
                <Plug className="size-3.5" aria-hidden="true" />
                Test connection
              </button>
              <button type="button" disabled={working} onClick={() => void onPublicKey(h.id, false)} className="ac-touch-target inline-flex items-center gap-1 rounded-md px-2 py-1 text-ui-xs ring-1 ring-border">
                <KeyRound className="size-3.5" aria-hidden="true" />
                Public key
              </button>
              <button type="button" disabled={working} onClick={() => void onPublicKey(h.id, true)} className="ac-touch-target inline-flex items-center gap-1 rounded-md px-2 py-1 text-ui-xs ring-1 ring-border">
                Generate key
              </button>
            </div>

            {block && (
              <div role="alert" className="flex items-start gap-1.5 rounded-md bg-warning-surface px-2 py-1 text-ui-xs text-warning-surface-foreground">
                <ShieldAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
                <span>{block}</span>
              </div>
            )}

            {check && check.state === "unknown" && (
              <div className="space-y-1 rounded-md bg-surface px-2 py-1.5 text-ui-xs">
                <div className="break-all text-foreground">
                  New host key ({check.key_type}): {check.fingerprint_sha256}
                </div>
                <button type="button" disabled={working} onClick={() => void onTrust(h.id, check.fingerprint_sha256)} className="ac-touch-target inline-flex items-center gap-1 rounded-md px-2 py-1 ring-1 ring-border">
                  <Check className="size-3.5" aria-hidden="true" />
                  Trust this fingerprint
                </button>
              </div>
            )}
            {check && check.state === "matched" && (
              <div className="break-all text-ui-xs text-foreground-subtle">Host key matches: {check.fingerprint_sha256}</div>
            )}

            {test && (
              <div className="space-y-1 rounded-md bg-surface px-2 py-1.5 text-ui-xs">
                <div className="text-foreground">
                  Connected in {test.latency_ms} ms - {test.probe.os} {test.probe.arch}
                  {test.probe.complete ? "" : " (probe incomplete)"}
                </div>
                <div className="flex flex-wrap gap-1">
                  {test.capabilities.map((c) => (
                    <span key={c} className="rounded-full bg-card px-1.5 py-0.5 font-mono ring-1 ring-border">
                      {c}
                    </span>
                  ))}
                </div>
              </div>
            )}

            {key && (
              <div className="space-y-1 rounded-md bg-surface px-2 py-1.5 text-ui-xs">
                <div className="text-foreground-subtle">
                  {key.algorithm} {key.fingerprintSha256}
                </div>
                <textarea readOnly value={key.publicKeyOpenssh} rows={2} className="w-full resize-none rounded-md border border-border bg-card p-1 font-mono text-[11px]" />
                <button type="button" onClick={() => void onCopy(key.publicKeyOpenssh)} className="ac-touch-target inline-flex items-center gap-1 rounded-md px-2 py-1 ring-1 ring-border">
                  <Copy className="size-3.5" aria-hidden="true" />
                  Copy public key
                </button>
              </div>
            )}
          </div>
        );
      })}

      <div className="space-y-2 rounded-lg border border-border bg-card p-2.5">
        <div className="text-ui-sm font-medium text-foreground">Add host</div>
        <div className="grid grid-cols-2 gap-2">
          {field("Id", "id", "dev-box")}
          {field("Label", "label")}
          {field("Address", "address", "192.168.1.10")}
          {field("Port", "port")}
          {field("User", "user")}
          {field("Jump host id", "jump")}
        </div>
        {field("Key ref", "keyRef", `${prefix}<id>`)}
        {field("Container image (optional, @sha256:...)", "containerImage", "alpine@sha256:...")}
        <button
          type="button"
          disabled={busy === "save" || !draft.id.trim() || !draft.address.trim() || !draft.user.trim()}
          onClick={() => void onSave()}
          className="ac-touch-target rounded-md px-3 py-1.5 text-ui-sm font-medium ring-1 ring-border"
        >
          Save host
        </button>
      </div>
    </div>
  );
}
