/**
 * Per-Bot Workspace / Project Picker (matching Code Mode's ProjectComposerMenu pill — Screenshots 10–11).
 *
 * Allows assigning each Bot independently to any AndroidCode project workspace (e.g. Bot A -> Project A,
 * Bot B -> Project B) or working outside a project (Bot's isolated sandbox).
 * Shares the exact same `ProjectSelectionDirectory` + Android native folder picker as Code mode!
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  Check,
  ChevronDown,
  Folder,
  FolderPlus,
  MessageCircle,
  Search,
  X,
} from "lucide-react";
import { useOptionalProjectSelectionDirectory } from "@/project-sidebar/ProjectDirectoryProvider.js";
import { useOptionalPlatform } from "@/hooks/usePlatform.js";
import { isWorkspaceTab } from "@/store/tabStore.js";
import { useTabStore } from "@/store/TabStoreProvider.js";
import { getPathLeaf } from "@/lib/path.js";
import { botSprings } from "./motionTokens.js";

export interface BotWorkspacePickerProps {
  workspacePath?: string;
  workspaceName?: string;
  disabled?: boolean;
  onSelectWorkspace: (workspacePath: string, workspaceName: string) => Promise<void> | void;
}

export function BotWorkspacePicker({
  workspacePath = "",
  workspaceName = "",
  disabled = false,
  onSelectWorkspace,
}: BotWorkspacePickerProps) {
  const dir = useOptionalProjectSelectionDirectory();
  const platform = useOptionalPlatform();
  const openTabs = useTabStore((s) => s.tabs);
  const activeWorkspacePath = useTabStore((s) => s.activeWorkspacePath);
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [creating, setCreating] = useState(false);
  const [newProjectName, setNewProjectName] = useState("");
  const [pickedFolder, setPickedFolder] = useState("");
  const [busy, setBusy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  const normalizedPath = workspacePath.trim();
  const projects = useMemo(() => {
    const raw = dir?.projects ?? dir?.allProjects ?? [];
    const seen = new Set<string>();
    const items: Array<{ id: string; name: string; path: string }> = [];
    for (const p of raw) {
      const rootPath = (p.primaryRoot || p.roots?.[0] || "").trim();
      if (!rootPath || seen.has(rootPath)) continue;
      seen.add(rootPath);
      items.push({
        id: p.id,
        name: (p.name || getPathLeaf(rootPath) || "Project").trim(),
        path: rootPath,
      });
    }
    for (const t of openTabs) {
      if (!isWorkspaceTab(t)) continue;
      const tabAny = t as unknown as {
        id?: string;
        workspacePath?: string;
        localWorkspacePath?: string;
        label?: string;
      };
      const rootPath = (tabAny.workspacePath || tabAny.localWorkspacePath || "").trim();
      if (!rootPath || seen.has(rootPath)) continue;
      seen.add(rootPath);
      items.push({
        id: `tab_${tabAny.id ?? items.length}`,
        name: (tabAny.label || getPathLeaf(rootPath) || "workspace").trim(),
        path: rootPath,
      });
    }
    if (activeWorkspacePath && activeWorkspacePath.trim() && !seen.has(activeWorkspacePath.trim())) {
      const rootPath = activeWorkspacePath.trim();
      seen.add(rootPath);
      items.push({
        id: "active_workspace",
        name: getPathLeaf(rootPath) || "workspace",
        path: rootPath,
      });
    }
    return items;
  }, [dir?.projects, dir?.allProjects, openTabs, activeWorkspacePath]);

  const activeProject = useMemo(() => {
    if (!normalizedPath) return null;
    const found = projects.find((p) => p.path === normalizedPath);
    if (found) return found;
    return {
      id: "custom",
      name: workspaceName.trim() || getPathLeaf(normalizedPath) || "Workspace",
      path: normalizedPath,
    };
  }, [normalizedPath, workspaceName, projects]);

  const filteredProjects = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return projects;
    return projects.filter(
      (p) => p.name.toLowerCase().includes(q) || p.path.toLowerCase().includes(q),
    );
  }, [projects, query]);

  useEffect(() => {
    if (!open) {
      setCreating(false);
      setQuery("");
      setErrorMsg(null);
      return;
    }
    const onPointerDown = (e: PointerEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  }, [open]);

  const handleChoose = async (path: string, name: string) => {
    setBusy(true);
    setErrorMsg(null);
    try {
      await onSelectWorkspace(path, name);
      setOpen(false);
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleBrowseFolder = async () => {
    setErrorMsg(null);
    try {
      const selected = await platform?.selectDirectory?.();
      if (selected && selected.trim()) {
        const clean = selected.trim();
        setPickedFolder(clean);
        if (!newProjectName.trim()) {
          setNewProjectName(getPathLeaf(clean) || "New Project");
        }
      }
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : "Could not open folder picker");
    }
  };

  const handleCreateProject = async () => {
    const name = newProjectName.trim() || (pickedFolder ? getPathLeaf(pickedFolder) : "");
    if (!pickedFolder.trim()) {
      setErrorMsg("Choose a folder first.");
      return;
    }
    setBusy(true);
    setErrorMsg(null);
    try {
      const rootPath = pickedFolder.trim();
      const finalName = name || getPathLeaf(rootPath) || "Project";
      if (dir?.service?.saveProject) {
        await dir.service.saveProject({
          name: finalName,
          defaultName: finalName,
          roots: [rootPath],
          primaryRoot: rootPath,
        });
        await dir.refresh?.();
      }
      await onSelectWorkspace(rootPath, finalName);
      setCreating(false);
      setNewProjectName("");
      setPickedFolder("");
      setOpen(false);
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const triggerLabel = activeProject ? activeProject.name : "Work outside a project";

  return (
    <div ref={wrapRef} className="relative inline-flex items-center">
      <button
        type="button"
        disabled={disabled || busy}
        onClick={() => setOpen((v) => !v)}
        data-testid="bot-workspace-picker-trigger"
        className="inline-flex max-w-[230px] items-center gap-1.5 rounded-full bg-surface/85 px-2.5 py-1 text-[12.5px] font-medium text-foreground-subtle transition-colors hover:bg-surface hover:text-foreground active:scale-[0.98]"
      >
        {activeProject ? (
          <Folder className="size-3.5 shrink-0 text-foreground-subtle" />
        ) : (
          <MessageCircle className="size-3.5 shrink-0 text-foreground-subtle" />
        )}
        <span className="truncate">{triggerLabel}</span>
        <ChevronDown
          className={`size-3.5 shrink-0 text-foreground-subtle/75 transition-transform ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      <AnimatePresence>
        {open ? (
          <motion.div
            initial={{ opacity: 0, y: 8, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8, scale: 0.96 }}
            transition={botSprings.snappy}
            data-testid="bot-workspace-picker-menu"
            style={{
              maxHeight:
                "min(320px, calc(100dvh - var(--ac-ime-bottom-native, 0px) - var(--ac-safe-top, 24px) - 140px))",
            }}
            className="absolute bottom-full left-0 z-40 mb-2 flex w-[min(310px,calc(100vw-2rem))] flex-col overflow-hidden rounded-[20px] border border-border/80 bg-card shadow-[0_14px_38px_rgba(0,0,0,0.16)]"
          >
            {creating ? (
              <div className="space-y-2.5 p-3">
                <div className="flex items-center justify-between">
                  <span className="text-[13px] font-semibold text-foreground">
                    Create project
                  </span>
                  <button
                    type="button"
                    onClick={() => setCreating(false)}
                    className="flex size-6 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface"
                  >
                    <X className="size-3.5" />
                  </button>
                </div>
                <input
                  value={newProjectName}
                  onChange={(e) => setNewProjectName(e.target.value)}
                  placeholder="Project name"
                  data-testid="bot-workspace-create-name"
                  className="w-full rounded-xl border border-border/75 bg-surface/70 px-3 py-2 text-[13.5px] text-foreground outline-none focus:border-primary/60"
                />
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void handleBrowseFolder()}
                    data-testid="bot-workspace-pick-folder"
                    className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-xl border border-border/75 bg-surface px-3 py-2 text-[13px] font-medium text-foreground hover:bg-surface-hover"
                  >
                    <FolderPlus className="size-4" />
                    <span className="truncate">
                      {pickedFolder ? getPathLeaf(pickedFolder) : "Choose folder"}
                    </span>
                  </button>
                  <button
                    type="button"
                    disabled={busy || !pickedFolder.trim()}
                    onClick={() => void handleCreateProject()}
                    data-testid="bot-workspace-create-save"
                    className="rounded-xl bg-violet-600 px-3.5 py-2 text-[13px] font-semibold text-white hover:bg-violet-700 disabled:opacity-45 dark:bg-violet-500"
                  >
                    Save
                  </button>
                </div>
                {pickedFolder ? (
                  <p className="truncate text-[11px] text-foreground-subtle">{pickedFolder}</p>
                ) : null}
                {errorMsg ? (
                  <p className="text-[11.5px] text-red-500">{errorMsg}</p>
                ) : null}
              </div>
            ) : (
              <>
                <div className="flex items-center gap-2 border-b border-border/65 px-3 py-2.5">
                  <Search className="size-3.5 shrink-0 text-foreground-subtle" />
                  <input
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    placeholder="Search projects"
                    data-testid="bot-workspace-search-input"
                    className="min-w-0 flex-1 bg-transparent text-[13.5px] text-foreground outline-none placeholder:text-foreground-subtle/75"
                  />
                  {query ? (
                    <button
                      type="button"
                      onClick={() => setQuery("")}
                      className="text-foreground-subtle"
                    >
                      <X className="size-3.5" />
                    </button>
                  ) : null}
                </div>

                <div className="max-h-[210px] overflow-y-auto py-1">
                  {filteredProjects.length === 0 ? (
                    <div className="px-3.5 py-3 text-[13px] text-foreground-subtle">
                      No matching projects
                    </div>
                  ) : (
                    filteredProjects.map((proj) => {
                      const selected = normalizedPath === proj.path;
                      return (
                        <button
                          key={proj.id}
                          type="button"
                          disabled={busy}
                          data-testid={`bot-workspace-option-${proj.id}`}
                          onClick={() => void handleChoose(proj.path, proj.name)}
                          className="flex w-full items-center gap-2.5 px-3.5 py-2.5 text-left text-[13.5px] text-foreground transition-colors hover:bg-surface/85"
                        >
                          <Folder className="size-4 shrink-0 text-foreground-subtle" />
                          <div className="min-w-0 flex-1">
                            <div className="truncate font-medium">{proj.name}</div>
                            <div className="truncate text-[11px] text-foreground-subtle/80">
                              {proj.path}
                            </div>
                          </div>
                          {selected ? (
                            <Check className="size-4 shrink-0 text-primary" />
                          ) : null}
                        </button>
                      );
                    })
                  )}
                </div>

                <div className="border-t border-border/65 py-1">
                  <button
                    type="button"
                    data-testid="bot-workspace-create-btn"
                    onClick={() => setCreating(true)}
                    className="flex w-full items-center gap-2.5 px-3.5 py-2.5 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface/85"
                  >
                    <FolderPlus className="size-4 shrink-0 text-foreground-subtle" />
                    <span>Create project</span>
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    data-testid="bot-workspace-outside-btn"
                    onClick={() => void handleChoose("", "")}
                    className="flex w-full items-center gap-2.5 px-3.5 py-2.5 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface/85"
                  >
                    <MessageCircle className="size-4 shrink-0 text-foreground-subtle" />
                    <span className="flex-1">Work outside a project</span>
                    {!normalizedPath ? (
                      <Check className="size-4 shrink-0 text-primary" />
                    ) : null}
                  </button>
                </div>
              </>
            )}
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  );
}
