import { Blocks, CalendarClock, Plug2, Terminal } from "lucide-react";
import { memo } from "react";

/**
 * Monochrome stroke-outline Bots icon redrawn from the circular twin-pill-eyes
 * mascot silhouette so it matches Lucide's exact 1.75px line-icon visual grammar
 * alongside New task, Automations, Plugin Marketplace, App Connectors, and Terminal.
 */
function BotsOutlineIcon({ className }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.75}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className={className}
    >
      <circle cx="12" cy="12" r="9.25" />
      <g transform="rotate(3 12 12)">
        <rect x="8.7" y="9.8" width="2.2" height="4.5" rx="1.1" fill="currentColor" stroke="none" />
        <rect x="13.2" y="10.2" width="2.2" height="4.5" rx="1.1" fill="currentColor" stroke="none" />
      </g>
    </svg>
  );
}
import { TID_AUTOMATIONS_OPEN } from "@zcode/shared/test-ids";
import type { ProjectSidebarProps } from "@/project-sidebar/contract.js";
import { Button } from "@/components/ui/button.js";
import { NewTaskButtonGroup } from "@/NewTaskButtonGroup.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { WebRemoteControlDeviceHeader } from "@/web-remote-control/WebRemoteControlDeviceHeader.js";
import { NavPrimarySlot } from "@/extension-slots/index.js";
import { isFeatureNew } from "@/lib/featureFreshness.js";

/** 顶部导航只展示 Shell 的选中状态，路由仍由 Shell 唯一持有。 */
// 展开偏好会更新侧栏父组件；导航按原 props 和稳定命令隔离，避免无关菜单跟随渲染。
export const ProjectSidebarNavigation = memo(function ProjectSidebarNavigation({
  props,
  onCreate,
}: {
  props: Pick<
    ProjectSidebarProps,
    | "isDesktop"
    | "isSidebarVisible"
    | "onToggleSidebar"
    | "isWebRemoteControl"
    | "onOpenAutomations"
    | "automationsActive"
    | "onOpenPluginStore"
    | "pluginStoreActive"
    | "webRemoteControlWorkspaceSwitcher"
    | "navPrimarySlot"
    | "workspacePath"
    | "workspaceIdentity"
    | "workspaceRemoteSessionId"
  >;
  onCreate(): void;
}) {
  const { intl } = useZCodeIntl();
  const deviceNavigation = props.webRemoteControlWorkspaceSwitcher?.deviceNavigation;
  const closeMobileDrawerIfNeeded = () => {
    if (
      !props.isDesktop &&
      props.isSidebarVisible &&
      typeof window !== "undefined" &&
      window.innerWidth < 768
    ) {
      props.onToggleSidebar?.();
    }
  };
  return (
    <div
      data-testid="sidebar-primary-navigation"
      className={`flex flex-col gap-1 px-2 py-2.5 ${props.isWebRemoteControl && !deviceNavigation ? "max-md:pt-11" : ""}`}
    >
      {/* Relay V2 远控：当前电脑是项目与任务的上一级，放在导航首行；手机端占用原顶部留白。 */}
      {deviceNavigation ? <WebRemoteControlDeviceHeader navigation={deviceNavigation} /> : null}
      <NewTaskButtonGroup
        onCreateTask={() => {
          onCreate();
          closeMobileDrawerIfNeeded();
        }}
      />
      {!props.isWebRemoteControl ? (
        <Button
          variant="ghost"
          size="lg"
          className="min-h-10 lg:min-h-8 h-10 lg:h-8 w-full justify-start gap-2.5 rounded-xl lg:rounded-lg transition-[transform,background-color] duration-150 active:scale-[0.98]"
          data-testid="androidcode-sidebar-bots"
          onClick={() => {
            closeMobileDrawerIfNeeded();
            window.dispatchEvent(new CustomEvent("androidcode:open-bots"));
          }}
        >
          <BotsOutlineIcon className="size-4 shrink-0" />
          <span>Bots</span>
          {isFeatureNew("bots") ? (
            <span
              data-testid="feature-new-badge-bots"
              className="ml-auto rounded-full bg-violet-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-violet-500"
            >
              New
            </span>
          ) : null}
        </Button>
      ) : null}
      {/* 远控主视图会把自动化和插件市场重置为聊天；入口必须一同隐藏，避免点击无效。 */}
      {!props.isWebRemoteControl && props.onOpenAutomations ? (
        <Button
          variant="ghost"
          size="lg"
          className={`min-h-10 lg:min-h-8 h-10 lg:h-8 w-full justify-start gap-2.5 rounded-xl lg:rounded-lg transition-[transform,background-color] duration-150 active:scale-[0.98] ${props.automationsActive ? "bg-selected text-foreground" : ""}`}
          aria-pressed={props.automationsActive ?? false}
          data-testid={TID_AUTOMATIONS_OPEN}
          // 点击事件不能进入业务导航的可选 automationId 参数。
          onClick={() => {
            props.onOpenAutomations?.();
            closeMobileDrawerIfNeeded();
          }}
        >
          <CalendarClock className="size-4 shrink-0" />
          {intl.formatMessage({ id: "workspace.openScheduledSettings" })}
        </Button>
      ) : null}
      {!props.isWebRemoteControl ? (
        <Button
          variant="ghost"
          size="lg"
          className={`min-h-10 lg:min-h-8 h-10 lg:h-8 w-full justify-start gap-2.5 rounded-xl lg:rounded-lg transition-[transform,background-color] duration-150 active:scale-[0.98] ${props.pluginStoreActive ? "bg-selected text-foreground" : ""}`}
          aria-pressed={props.pluginStoreActive ?? false}
          data-testid="plugin-store-sidebar-open"
          onClick={() => {
            props.onOpenPluginStore?.();
            closeMobileDrawerIfNeeded();
          }}
        >
          <Blocks className="size-4 shrink-0" />
          {intl.formatMessage({ id: "workspace.openPluginsSettings" })}
        </Button>
      ) : null}
      {!props.isDesktop && !props.isWebRemoteControl ? (
        <Button
          variant="ghost"
          size="lg"
          className="min-h-10 lg:min-h-8 h-10 lg:h-8 w-full justify-start gap-2.5 rounded-xl lg:rounded-lg transition-[transform,background-color] duration-150 active:scale-[0.98]"
          data-testid="androidcode-sidebar-connectors"
          onClick={() => {
            closeMobileDrawerIfNeeded();
            window.dispatchEvent(new CustomEvent("androidcode:open-connectors"));
          }}
        >
          <Plug2 className="size-4 shrink-0" aria-hidden="true" />
          <span>{intl.formatMessage({ id: "settings.appConnectors.title" })}</span>
          {isFeatureNew("appConnectors") ? (
            <span
              data-testid="feature-new-badge-connectors"
              className="ml-auto rounded-full bg-violet-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-violet-500"
            >
              New
            </span>
          ) : null}
        </Button>
      ) : null}
      {!props.isDesktop && !props.isWebRemoteControl ? (
        <Button
          variant="ghost"
          size="lg"
          className="min-h-10 lg:min-h-8 h-10 lg:h-8 w-full justify-start gap-2.5 rounded-xl lg:rounded-lg transition-[transform,background-color] duration-150 active:scale-[0.98]"
          data-testid="androidcode-sidebar-terminal"
          onClick={() => {
            closeMobileDrawerIfNeeded();
            window.dispatchEvent(new CustomEvent("androidcode:open-terminal"));
          }}
        >
          <Terminal className="size-4 shrink-0" aria-hidden="true" />
          <span>Terminal</span>
        </Button>
      ) : null}
      {/* 扩展导航条目（nav.primary）：手机远控与「插件市场」一同隐藏；逻辑都在 extension-slots。 */}
      {!props.isWebRemoteControl && props.navPrimarySlot ? (
        <NavPrimarySlot
          workspacePath={props.workspacePath}
          {...(props.workspaceIdentity ? { workspaceIdentity: props.workspaceIdentity } : {})}
          {...(props.workspaceRemoteSessionId
            ? { workspaceRemoteSessionId: props.workspaceRemoteSessionId }
            : {})}
          {...props.navPrimarySlot}
        />
      ) : null}
    </div>
  );
});
