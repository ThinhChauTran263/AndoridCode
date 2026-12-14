import { Plus, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import type { IServiceAccessor } from "@zcode/services";
import { TID_TERMINAL, TID_TERMINAL_CLOSE_BUTTON } from "@zcode/shared/test-ids";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { useIsOfficeMode } from "@/hooks/useInterfaceMode.js";
import { logger } from "@/logger.js";
import { cn } from "@/components/lib/utils.js";
import { Button } from "@/components/ui/button.js";
import { Tabs, TabsContent, TabsList } from "@/components/ui/tabs.js";
import { getPathLeaf } from "@/lib/path.js";
import { TerminalTabTrigger } from "@/terminal/TerminalTabTrigger.js";
import { TerminalSession } from "@/terminal/TerminalSession.js";
import {
  closeTerminalSession,
  createTerminalSession,
  createWorkspaceTerminalState,
  ensureWorkspaceTerminalState,
  exitTerminalSession,
  formatTerminalTabTitle,
  getNextTerminalSessionIndex,
  getTerminalSessionCloseAction,
  type TerminalPanelState,
  type TerminalSessionDescriptor,
} from "@/terminal/terminalPanelState.js";

type MobileExtraKeySpec =
  | { kind: "key"; id: string; label: string; sequence: string; arrowCode?: "A" | "B" | "C" | "D" }
  | { kind: "modifier"; id: "ctrl" | "alt"; label: string };

const MOBILE_TERMINAL_EXTRA_KEYS: readonly MobileExtraKeySpec[] = [
  { kind: "key", id: "esc", label: "ESC", sequence: "\x1b" },
  { kind: "key", id: "tab", label: "TAB", sequence: "\t" },
  { kind: "modifier", id: "ctrl", label: "CTRL" },
  { kind: "modifier", id: "alt", label: "ALT" },
  { kind: "key", id: "up", label: "↑", sequence: "\x1b[A", arrowCode: "A" },
  { kind: "key", id: "down", label: "↓", sequence: "\x1b[B", arrowCode: "B" },
  { kind: "key", id: "left", label: "←", sequence: "\x1b[D", arrowCode: "D" },
  { kind: "key", id: "right", label: "→", sequence: "\x1b[C", arrowCode: "C" },
];

export function Terminal({
  services,
  cwd,
  workspaceIdentity,
  openWorkspaceKeys,
  isVisible,
  isPanelResizing = false,
  isWindowsDesktop = false,
  showMobileExtraKeys = false,
  onClose,
  onOpenBrowserUrl,
}: {
  services: IServiceAccessor;
  cwd?: string;
  workspaceIdentity?: string;
  openWorkspaceKeys?: string[];
  isVisible: boolean;
  isPanelResizing?: boolean;
  isWindowsDesktop?: boolean;
  showMobileExtraKeys?: boolean;
  onClose: () => void;
  onOpenBrowserUrl: (url: string) => void;
}) {
  const { intl } = useZCodeIntl();
  const isOfficeMode = useIsOfficeMode();
  const workspaceKey = workspaceIdentity?.trim() || cwd || "__default__";
  const [panelState, setPanelState] = useState<TerminalPanelState>(() => {
    const { session, workspace } = createWorkspaceTerminalState({
      workspaceKey,
      services,
      cwd,
    });
    return {
      sessions: {
        [session.id]: session,
      },
      workspaces: {
        [workspaceKey]: workspace,
      },
    };
  });
  const closePanelAfterSessionRemovalWorkspaceRef = useRef<string | null>(null);
  const sessionInputHandlersRef = useRef(new Map<string, (data: string) => void>());
  const [ctrlLatched, setCtrlLatched] = useState(false);
  const [altLatched, setAltLatched] = useState(false);
  const modifierStateRef = useRef({ ctrl: false, alt: false });
  modifierStateRef.current = { ctrl: ctrlLatched, alt: altLatched };

  const handleRegisterSessionInput = useCallback(
    (sessionId: string, send: ((data: string) => void) | null) => {
      if (send) {
        sessionInputHandlersRef.current.set(sessionId, send);
      } else {
        sessionInputHandlersRef.current.delete(sessionId);
      }
    },
    [],
  );

  const handleConsumeModifiers = useCallback(() => {
    setCtrlLatched(false);
    setAltLatched(false);
  }, []);

  useEffect(() => {
    if (!isVisible) {
      return;
    }

    // 业务逻辑：终端会话按 workspace identity 隔离保存，切换 workspace 时只切换可见 tab，
    // 不卸载旧 workspace 的 xterm/PTY，避免长时间运行的命令因为 React 生命周期变化被杀掉。
    // PTY exit 会删除最后一个 session；面板下次重新打开时也通过这里懒创建新终端。
    setPanelState((current) =>
      ensureWorkspaceTerminalState(current, {
        workspaceKey,
        services,
        cwd,
      }),
    );
  }, [cwd, isVisible, services, workspaceKey]);

  useEffect(() => {
    const removedWorkspaceKey = closePanelAfterSessionRemovalWorkspaceRef.current;
    if (!removedWorkspaceKey) {
      return;
    }

    closePanelAfterSessionRemovalWorkspaceRef.current = null;
    if (removedWorkspaceKey === workspaceKey) {
      onClose();
    }
  }, [onClose, panelState, workspaceKey]);

  useEffect(() => {
    if (!openWorkspaceKeys) {
      return;
    }

    // 终端现在会跨 workspace 切换保活，但 workspace tab 被真正关闭后，
    // 对应的隐藏终端不能继续占着 PTY 进程；这里按仍打开的 workspace key 做回收。
    const retainedWorkspaceKeys = new Set(openWorkspaceKeys);
    retainedWorkspaceKeys.add(workspaceKey);
    setPanelState((current) => {
      const removedWorkspaceKeys = Object.keys(current.workspaces).filter(
        (key) => !retainedWorkspaceKeys.has(key),
      );
      if (removedWorkspaceKeys.length === 0) {
        return current;
      }

      const nextWorkspaces = { ...current.workspaces };
      const nextSessions = { ...current.sessions };
      for (const removedWorkspaceKey of removedWorkspaceKeys) {
        const workspace = nextWorkspaces[removedWorkspaceKey];
        delete nextWorkspaces[removedWorkspaceKey];
        for (const sessionId of workspace?.sessionIds ?? []) {
          delete nextSessions[sessionId];
        }
      }

      return {
        sessions: nextSessions,
        workspaces: nextWorkspaces,
      };
    });
  }, [openWorkspaceKeys, workspaceKey]);

  const handleShellLabelChange = useCallback((sessionId: string, shellLabel: string | null) => {
    setPanelState((current) => {
      const session = current.sessions[sessionId];
      if (!session || session.shellLabel === shellLabel) {
        return current;
      }

      return {
        ...current,
        sessions: {
          ...current.sessions,
          [sessionId]: {
            ...session,
            shellLabel,
          },
        },
      };
    });
  }, []);

  const handleCreateSession = useCallback(() => {
    setPanelState((current) => {
      const ensured = ensureWorkspaceTerminalState(current, {
        workspaceKey,
        services,
        cwd,
      });
      const workspace = ensured.workspaces[workspaceKey];
      if (!workspace) {
        return ensured;
      }

      const session = createTerminalSession({
        workspaceKey,
        services,
        cwd,
        index: getNextTerminalSessionIndex(ensured, workspaceKey),
      });
      logger.info("[Terminal] create terminal tab", {
        cwd,
        terminalTabId: session.id,
        workspaceKey,
      });

      return {
        sessions: {
          ...ensured.sessions,
          [session.id]: session,
        },
        workspaces: {
          ...ensured.workspaces,
          [workspaceKey]: {
            sessionIds: [...workspace.sessionIds, session.id],
            activeSessionId: session.id,
          },
        },
      };
    });
  }, [cwd, services, workspaceKey]);

  const handleCloseSession = useCallback((sessionId: string) => {
    setPanelState((current) => {
      const session = current.sessions[sessionId];
      const closeAction = getTerminalSessionCloseAction(current, sessionId);
      const next = closeTerminalSession(current, sessionId);
      if (!session || closeAction === "none" || next === current) {
        return current;
      }

      // Bug 原因：单 tab 的关闭按钮过去只收起保活面板，没有删除 descriptor，
      // TerminalSession 因此不会卸载，Windows PTY 也不会执行 dispose。
      // 先删除唯一状态源中的 session，提交后再收起面板，让 TerminalSession 继续统一负责资源回收。
      if (closeAction === "close-panel") {
        closePanelAfterSessionRemovalWorkspaceRef.current = session.workspaceKey;
      }
      logger.info("[Terminal] close terminal tab", {
        action: closeAction,
        terminalTabId: sessionId,
        workspaceKey: session.workspaceKey,
      });
      return next;
    });
  }, []);

  const handleSessionExit = useCallback(
    (sessionId: string, exitCode: number) => {
      setPanelState((current) => {
        const exitedWorkspaceKey = current.sessions[sessionId]?.workspaceKey;
        const result = exitTerminalSession(current, sessionId, workspaceKey);
        if (result.action === "none") {
          return current;
        }

        // 不能只在 xterm 中写“进程已退出”、让 descriptor 留在 tab registry。
        // PTY exit 是 session 生命周期终点，必须同步删除 tab；只有当前 workspace 的最后一个 tab 才关闭面板。
        logger.info("[Terminal] auto close exited terminal tab", {
          action: result.action,
          exitCode,
          terminalTabId: sessionId,
          workspaceKey: exitedWorkspaceKey,
        });
        if (result.action === "close-panel") {
          closePanelAfterSessionRemovalWorkspaceRef.current = exitedWorkspaceKey ?? null;
        }
        return result.state;
      });
    },
    [workspaceKey],
  );

  const handleActivateSession = useCallback((sessionId: string) => {
    setPanelState((current) => {
      const session = current.sessions[sessionId];
      if (!session) {
        return current;
      }

      const workspace = current.workspaces[session.workspaceKey];
      if (!workspace || workspace.activeSessionId === sessionId) {
        return current;
      }

      return {
        ...current,
        workspaces: {
          ...current.workspaces,
          [session.workspaceKey]: {
            ...workspace,
            activeSessionId: sessionId,
          },
        },
      };
    });
  }, []);

  const workspace = panelState.workspaces[workspaceKey];
  const currentSessions =
    workspace?.sessionIds
      .map((sessionId) => panelState.sessions[sessionId])
      .filter((session): session is TerminalSessionDescriptor => Boolean(session)) ?? [];
  const activeSession =
    currentSessions.find((session) => session.id === workspace?.activeSessionId) ??
    currentSessions[0] ??
    null;
  const allSessions = Object.values(panelState.sessions);

  const handleMobileExtraKeyPress = useCallback(
    (spec: MobileExtraKeySpec) => {
      if (spec.kind === "modifier") {
        if (spec.id === "ctrl") setCtrlLatched((value) => !value);
        else setAltLatched((value) => !value);
        return;
      }
      if (!activeSession) return;
      const send = sessionInputHandlersRef.current.get(activeSession.id);
      if (!send) return;
      const { ctrl, alt } = modifierStateRef.current;
      let payload = spec.sequence;
      if (spec.arrowCode && (ctrl || alt)) {
        const modParam = ctrl && alt ? 7 : ctrl ? 5 : 3;
        payload = `\x1b[1;${modParam}${spec.arrowCode}`;
      } else if (alt && spec.id === "tab") {
        payload = "\x1b\t";
      }
      send(payload);
      if (ctrl || alt) {
        setCtrlLatched(false);
        setAltLatched(false);
      }
    },
    [activeSession],
  );

  // 关闭面板只收起 UI，不 dispose tab；tab 上的关闭按钮始终删除对应 session。
  // PTY 仍由 TerminalSession 统一持有，并在组件卸载时释放。
  return (
    <section
      data-testid={TID_TERMINAL}
      className={cn(
        "flex h-full min-h-0 flex-col overflow-hidden bg-background",
        showMobileExtraKeys ? "gap-1.5 px-2.5 pt-2 pb-1.5" : "gap-2 p-3 pb-2",
      )}
    >
      <Tabs
        value={activeSession?.id ?? ""}
        onValueChange={handleActivateSession}
        className={cn("h-full min-h-0", showMobileExtraKeys ? "gap-1.5" : "gap-2")}
      >
        <div className="flex shrink-0 items-center gap-2">
          <div className="flex min-w-0 shrink-0 items-center gap-2">
            <div className="truncate text-ui-base font-medium text-foreground">
              {intl.formatMessage({ id: "terminal.title" })}
            </div>
            {activeSession?.shellLabel ? (
              <div className="shrink-0 text-ui-sm text-foreground-subtle">
                {activeSession.shellLabel}
              </div>
            ) : null}
          </div>

          <div className="min-w-0 flex-1 overflow-x-auto !scrollbar-hide">
            <TabsList className="flex !h-7 w-max justify-start gap-1 rounded-none bg-transparent p-0">
              {currentSessions.map((session) => {
                const projectName =
                  getPathLeaf(session.cwd ?? "") || intl.formatMessage({ id: "terminal.title" });
                const title = formatTerminalTabTitle(projectName, session.index);
                return (
                  <TerminalTabTrigger
                    key={session.id}
                    session={session}
                    title={title}
                    closeLabel={intl.formatMessage({ id: "terminal.closeTab" }, { title })}
                    isActive={session.id === activeSession?.id}
                    onClose={handleCloseSession}
                  />
                );
              })}
            </TabsList>
          </div>

          <div className="flex shrink-0 items-center gap-1">
            {!isOfficeMode && (
              <Button
                type="button"
                size="icon-md"
                variant="ghost"
                onClick={handleCreateSession}
                title={intl.formatMessage({ id: "terminal.new" })}
                aria-label={intl.formatMessage({ id: "terminal.new" })}
                className="rounded-lg transition-[transform,background-color] duration-150 active:scale-[0.95]"
              >
                <Plus className="size-4" aria-hidden="true" />
              </Button>
            )}
            <Button
              type="button"
              size="icon-md"
              variant="ghost"
              onClick={onClose}
              data-testid={TID_TERMINAL_CLOSE_BUTTON}
              title={intl.formatMessage({ id: "terminal.close" })}
              aria-label={intl.formatMessage({ id: "terminal.close" })}
              className="rounded-lg transition-[transform,background-color] duration-150 active:scale-[0.95]"
            >
              <X className="size-4" aria-hidden="true" />
            </Button>
          </div>
        </div>

        <div className="min-h-0 flex-1 overflow-hidden">
          {allSessions.map((session) => (
            <TabsContent
              key={session.id}
              value={session.id}
              forceMount
              className="h-full min-h-0 flex-1 data-[state=inactive]:hidden"
            >
              <TerminalSession
                sessionId={session.id}
                services={session.services}
                cwd={session.cwd}
                isVisible={
                  isVisible &&
                  session.workspaceKey === workspaceKey &&
                  session.id === activeSession?.id
                }
                isPanelResizing={isPanelResizing}
                isWindowsDesktop={isWindowsDesktop}
                onShellLabelChange={handleShellLabelChange}
                onExit={handleSessionExit}
                onOpenBrowserUrl={onOpenBrowserUrl}
                onRegisterInputHandler={showMobileExtraKeys ? handleRegisterSessionInput : undefined}
                modifierStateRef={showMobileExtraKeys ? modifierStateRef : undefined}
                onConsumeModifiers={showMobileExtraKeys ? handleConsumeModifiers : undefined}
              />
            </TabsContent>
          ))}
        </div>
        {showMobileExtraKeys ? (
          <div
            role="toolbar"
            aria-label="Terminal extra keys"
            data-terminal-extra-keys="true"
            className="flex shrink-0 items-center gap-1 overflow-x-auto border-t border-border/70 pt-1.5 !scrollbar-hide"
          >
            {MOBILE_TERMINAL_EXTRA_KEYS.map((spec) => {
              const active =
                spec.kind === "modifier" &&
                ((spec.id === "ctrl" && ctrlLatched) || (spec.id === "alt" && altLatched));
              return (
                <button
                  key={spec.id}
                  type="button"
                  aria-pressed={spec.kind === "modifier" ? active : undefined}
                  aria-label={spec.label}
                  onPointerDown={(event) => {
                    // Prevent button press from stealing xterm focus or collapsing Android IME.
                    event.preventDefault();
                  }}
                  onClick={() => handleMobileExtraKeyPress(spec)}
                  className={cn(
                    "inline-flex h-8 min-w-9 shrink-0 items-center justify-center rounded-lg border px-2 font-mono text-[11px] font-medium tabular-nums select-none transition-[transform,background-color,color,border-color] duration-150 active:scale-[0.95]",
                    active
                      ? "border-foreground bg-foreground text-background"
                      : "border-border/80 bg-surface text-foreground hover:bg-surface-hover",
                  )}
                >
                  {spec.label}
                </button>
              );
            })}
          </div>
        ) : null}
      </Tabs>
    </section>
  );
}
