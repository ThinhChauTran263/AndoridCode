import { useCallback, useEffect, useState } from "react";
import { Button } from "@/components/ui/button.js";
import { Switch } from "@/components/ui/switch.js";
import { SettingsRow } from "@/settings/SettingsPageParts.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";

interface FloatingPopupConfig {
  enabled: boolean;
  onlyWhenActive: boolean;
  hasOverlayPermission: boolean;
  hasNotificationPermission: boolean;
}

interface FloatingBridgeApi {
  getFloatingPopupConfig?: () => string;
  setFloatingPopupEnabled?: (enabled: boolean) => string;
  setFloatingPopupOnlyWhenActive?: (onlyWhenActive: boolean) => string;
  requestOverlayPermission?: () => boolean;
}

function getFloatingBridge(): FloatingBridgeApi | null {
  if (typeof window === "undefined") return null;
  const bridge = (window as Window & { AndroidCodeBridge?: FloatingBridgeApi }).AndroidCodeBridge;
  if (!bridge || typeof bridge.getFloatingPopupConfig !== "function") {
    return null;
  }
  return bridge;
}

function parseConfig(raw: string | undefined): FloatingPopupConfig {
  try {
    const parsed = JSON.parse(raw || "{}") as Partial<FloatingPopupConfig>;
    return {
      enabled: Boolean(parsed.enabled),
      onlyWhenActive: Boolean(parsed.onlyWhenActive),
      hasOverlayPermission: Boolean(parsed.hasOverlayPermission),
      hasNotificationPermission: parsed.hasNotificationPermission !== false,
    };
  } catch {
    return {
      enabled: false,
      onlyWhenActive: false,
      hasOverlayPermission: false,
      hasNotificationPermission: true,
    };
  }
}

export function FloatingPopupSettingsRows() {
  const { locale } = useZCodeIntl();
  const isVi = String(locale ?? "").toLowerCase().startsWith("vi");
  const bridge = getFloatingBridge();
  const [config, setConfig] = useState<FloatingPopupConfig>(() =>
    parseConfig(bridge?.getFloatingPopupConfig?.()),
  );

  const refresh = useCallback(() => {
    const active = getFloatingBridge();
    if (!active?.getFloatingPopupConfig) return;
    setConfig(parseConfig(active.getFloatingPopupConfig()));
  }, []);

  useEffect(() => {
    refresh();
    const handler = () => refresh();
    window.addEventListener("androidcode:floating-config-changed", handler);
    window.addEventListener("focus", handler);
    return () => {
      window.removeEventListener("androidcode:floating-config-changed", handler);
      window.removeEventListener("focus", handler);
    };
  }, [refresh]);

  if (!bridge) {
    return null;
  }

  const handleToggleEnabled = (checked: boolean) => {
    const raw = bridge.setFloatingPopupEnabled?.(checked);
    setConfig(parseConfig(raw));
  };

  const handleToggleOnlyWhenActive = (checked: boolean) => {
    const raw = bridge.setFloatingPopupOnlyWhenActive?.(checked);
    setConfig(parseConfig(raw));
  };

  const handleGrantOverlay = () => {
    bridge.requestOverlayPermission?.();
  };

  return (
    <>
      <SettingsRow
        searchId="settings.floatingMiniPopup"
        label={isVi ? "Popup mini nổi" : "Floating mini popup"}
        description={
          config.enabled && !config.hasOverlayPermission
            ? isVi
              ? "Cần cấp quyền “Hiển thị trên ứng dụng khác” để icon nổi và cửa sổ mini xuất hiện khi bạn lướt app khác."
              : "Grant “Display over other apps” permission so the floating icon and mini popup can appear over other apps."
            : isVi
              ? "Hiện icon nổi khi bạn thu nhỏ app trong đa nhiệm; chạm vào để mở cửa sổ mini đè lên app khác mà không làm dừng video."
              : "Show a clean floating app icon when minimized in multitasking; tap to open a mini popup over other apps."
        }
        control={
          <div className="flex items-center gap-2">
            {config.enabled && !config.hasOverlayPermission ? (
              <Button
                type="button"
                variant="outline"
                size="sm"
                data-testid="settings-floating-overlay-grant"
                onClick={handleGrantOverlay}
              >
                {isVi ? "Cấp quyền" : "Grant"}
              </Button>
            ) : null}
            <Switch
              data-testid="settings-floating-popup-switch"
              aria-label={isVi ? "Popup mini nổi" : "Floating mini popup"}
              checked={config.enabled}
              onCheckedChange={handleToggleEnabled}
            />
          </div>
        }
      />
      {config.enabled ? (
        <SettingsRow
          searchId="settings.floatingMiniPopupOnlyWhenActive"
          label={isVi ? "Chỉ hiện khi Agent đang chạy" : "Only show while Agent is active"}
          description={
            isVi
              ? "Tự ẩn icon nổi khi không có phiên Agent nào đang xử lý hoặc chờ bạn phản hồi."
              : "Hide the floating icon when no Agent session is currently running or awaiting your response."
          }
          control={
            <Switch
              data-testid="settings-floating-only-active-switch"
              aria-label={isVi ? "Chỉ hiện khi Agent đang chạy" : "Only show while Agent is active"}
              checked={config.onlyWhenActive}
              onCheckedChange={handleToggleOnlyWhenActive}
            />
          }
        />
      ) : null}
    </>
  );
}
