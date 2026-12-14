import designIconUrl from "@/assets/plugin-icons/design.png";
import documentsIconUrl from "@/assets/plugin-icons/documents.png";
import imageSearchIconUrl from "@/assets/plugin-icons/image-search.png";
import pdfIconUrl from "@/assets/plugin-icons/pdf.png";
import pluginCreatorIconUrl from "@/assets/plugin-icons/plugin-creator.png";
import presentationsIconUrl from "@/assets/plugin-icons/presentations.png";
import spreadsheetsIconUrl from "@/assets/plugin-icons/spreadsheets.png";
import visualizeIconUrl from "@/assets/plugin-icons/visualize.png";
import zcodeLogoIconUrl from "@/assets/Z.svg";
import { isTrustedImageUrl } from "@/lib/trustedImageUrl.js";

const OFFICIAL_PLUGIN_ICON_BY_SLUG: Readonly<Record<string, string>> = {
  design: designIconUrl,
  documents: documentsIconUrl,
  "image-search": imageSearchIconUrl,
  pdf: pdfIconUrl,
  "plugin-creator": pluginCreatorIconUrl,
  presentations: presentationsIconUrl,
  spreadsheets: spreadsheetsIconUrl,
  visualize: visualizeIconUrl,
};

const OFFICIAL_PLUGIN_ICON_BY_ID: Readonly<Record<string, string>> = {
  "design@zcode-plugins-official": designIconUrl,
  "documents@zcode-plugins-official": documentsIconUrl,
  "image-search@zcode-plugins-official": imageSearchIconUrl,
  "pdf@zcode-plugins-official": pdfIconUrl,
  "plugin-creator@zcode-plugins-official": pluginCreatorIconUrl,
  "presentations@zcode-plugins-official": presentationsIconUrl,
  "spreadsheets@zcode-plugins-official": spreadsheetsIconUrl,
  "visualize@zcode-plugins-official": visualizeIconUrl,
};

const FALLBACK_PLUGIN_ICON_BY_SLUG: Readonly<Record<string, string>> = {
  "androidcode-guide": zcodeLogoIconUrl,
  "safety-core": zcodeLogoIconUrl,
  "zcode-guide": zcodeLogoIconUrl,
};

const TRUSTED_BUNDLED_PLUGIN_ICONS = new Set([
  ...Object.values(OFFICIAL_PLUGIN_ICON_BY_ID),
  zcodeLogoIconUrl,
]);

/** 按完整身份解析客户端自有图标，避免商店、候选和消息各自维护不同例外。 */
export function resolvePluginIconSource(
  pluginId: string | undefined,
  icon?: string,
): string | undefined {
  const normalizedSlug = pluginId
    ?.replace(/^builtin:/i, "")
    .split("@")[0]
    ?.trim()
    .toLowerCase();
  if (pluginId) {
    const bundledIcon = OFFICIAL_PLUGIN_ICON_BY_ID[pluginId];
    if (bundledIcon) return bundledIcon;
    if (normalizedSlug && OFFICIAL_PLUGIN_ICON_BY_SLUG[normalizedSlug]) {
      return OFFICIAL_PLUGIN_ICON_BY_SLUG[normalizedSlug];
    }
  }
  if (isTrustedImageUrl(icon)) {
    return icon;
  }
  if (normalizedSlug && FALLBACK_PLUGIN_ICON_BY_SLUG[normalizedSlug]) {
    return FALLBACK_PLUGIN_ICON_BY_SLUG[normalizedSlug];
  }
  return undefined;
}

/** Session 投影已完成身份匹配；仅放行固定打包资源，不放宽任意本地 URL。 */
export function isTrustedPluginIconSource(icon: string | undefined): icon is string {
  return Boolean(icon && TRUSTED_BUNDLED_PLUGIN_ICONS.has(icon)) || isTrustedImageUrl(icon);
}
