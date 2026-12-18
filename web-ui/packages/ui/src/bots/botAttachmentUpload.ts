/**
 * Shared Universal Attachment Upload, Clipboard Paste & Client Action Utilities
 * used identically by both 1-on-1 Bots (`BotChatView`) and Multi-Bot Group Rooms (`BotGroupChatView`).
 *
 * - Supports ALL file formats (multi-file): Images (Vision + workspace save), PDF, Word,
 *   Excel, PowerPoint, OpenDocument, HTML, SVG, Markdown, Code, JSON, CSV, Audio, Video, ZIP/APK.
 * - Supports direct clipboard paste (`onPaste` for screenshots/images/files/text) AND explicit
 *   "Paste from clipboard" menu action.
 * - Executes Bot client actions (`open_in_app_browser`, `open_bot_file`, `open_native_terminal`).
 */
import { botsApi, type BotClientAction, type BotMessageAttachment } from "./botsRpc.js";
import type { BotViewerFileTarget } from "./BotUniversalFileViewerModal.js";

const TEXT_EXTENSIONS = new Set([
  "html",
  "htm",
  "svg",
  "md",
  "mdx",
  "json",
  "jsonc",
  "csv",
  "tsv",
  "txt",
  "log",
  "ts",
  "tsx",
  "js",
  "jsx",
  "mjs",
  "cjs",
  "py",
  "rs",
  "kt",
  "kts",
  "java",
  "go",
  "c",
  "cpp",
  "cc",
  "h",
  "hpp",
  "cs",
  "php",
  "rb",
  "swift",
  "dart",
  "css",
  "scss",
  "sass",
  "less",
  "xml",
  "yaml",
  "yml",
  "toml",
  "sql",
  "sh",
  "bash",
  "zsh",
  "ps1",
  "ini",
  "cfg",
  "env",
]);

const MAX_FILES_PER_BATCH = 8;
const MAX_SINGLE_FILE_BYTES = 12 * 1024 * 1024;

function readFileAsDataUrl(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") resolve(reader.result);
      else reject(new Error("Failed to read file as data URL"));
    };
    reader.onerror = () => reject(reader.error ?? new Error("File read failed"));
    reader.readAsDataURL(file);
  });
}

function readFileAsText(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") resolve(reader.result);
      else reject(new Error("Failed to read file as text"));
    };
    reader.onerror = () => reject(reader.error ?? new Error("File read failed"));
    reader.readAsText(file);
  });
}

export function isLikelyTextFile(name: string, mimeType: string): boolean {
  const mime = (mimeType || "").toLowerCase();
  if (
    mime.startsWith("text/") ||
    mime === "application/json" ||
    mime === "application/xml" ||
    mime === "image/svg+xml"
  ) {
    return true;
  }
  const ext = (name.split(".").pop() || "").toLowerCase();
  return TEXT_EXTENSIONS.has(ext);
}

export function isRasterImageFile(name: string, mimeType: string): boolean {
  const mime = (mimeType || "").toLowerCase();
  if (mime.startsWith("image/") && mime !== "image/svg+xml") return true;
  const ext = (name.split(".").pop() || "").toLowerCase();
  return ["png", "jpg", "jpeg", "webp", "gif", "bmp", "avif"].includes(ext);
}

/**
 * Ingests 1..N files of ANY type into `BotMessageAttachment[]`, saving each file cleanly into
 * `storageBotId`'s workspace (`uploads/`) so both Vision models AND the Universal File Reader
 * & Viewer can read full fidelity without bloating SQLite.
 */
export async function ingestFilesAsBotAttachments(
  storageBotId: string,
  filesInput: FileList | File[],
): Promise<{ attachments: BotMessageAttachment[]; skippedReasons: string[] }> {
  const files = Array.from(filesInput).slice(0, MAX_FILES_PER_BATCH);
  const attachments: BotMessageAttachment[] = [];
  const skippedReasons: string[] = [];

  for (const file of files) {
    if (file.size > MAX_SINGLE_FILE_BYTES) {
      skippedReasons.push(`${file.name} exceeds 12 MB limit`);
      continue;
    }
    const rawName =
      file.name && file.name.trim().length > 0
        ? file.name.trim()
        : `pasted-${Date.now()}.${(file.type.split("/")[1] || "bin").replace(/[^a-z0-9]/gi, "") || "bin"}`;
    const mime = file.type || "application/octet-stream";

    try {
      if (isRasterImageFile(rawName, mime)) {
        const dataUrl = await readFileAsDataUrl(file);
        try {
          const saved = await botsApi.saveWorkspaceFile({
            botId: storageBotId,
            name: rawName,
            mimeType: mime,
            dataBase64: dataUrl,
          });
          attachments.push({
            name: saved.name || rawName,
            mimeType: saved.mimeType || mime,
            sizeBytes: saved.sizeBytes || file.size,
            workspacePath: saved.path,
            storageBotId,
            dataUrl: dataUrl.length <= 900_000 ? dataUrl : undefined,
          });
        } catch {
          attachments.push({
            name: rawName,
            mimeType: mime,
            sizeBytes: file.size,
            storageBotId,
            dataUrl,
          });
        }
      } else if (isLikelyTextFile(rawName, mime)) {
        const text = await readFileAsText(file);
        try {
          const saved = await botsApi.saveWorkspaceFile({
            botId: storageBotId,
            name: rawName,
            mimeType: mime,
            textContent: text,
          });
          attachments.push({
            name: saved.name || rawName,
            mimeType: saved.mimeType || mime,
            sizeBytes: saved.sizeBytes || file.size,
            workspacePath: saved.path,
            storageBotId,
            textPreview: text.slice(0, 4000),
          });
        } catch {
          attachments.push({
            name: rawName,
            mimeType: mime,
            sizeBytes: file.size,
            storageBotId,
            textPreview: text.slice(0, 4000),
          });
        }
      } else {
        // Binary formats: PDF, DOCX, XLSX, PPTX, ODT, EPUB, ZIP, APK, Audio, Video, etc.
        const dataUrl = await readFileAsDataUrl(file);
        try {
          const saved = await botsApi.saveWorkspaceFile({
            botId: storageBotId,
            name: rawName,
            mimeType: mime,
            dataBase64: dataUrl,
          });
          attachments.push({
            name: saved.name || rawName,
            mimeType: saved.mimeType || mime,
            sizeBytes: saved.sizeBytes || file.size,
            workspacePath: saved.path,
            storageBotId,
          });
        } catch {
          attachments.push({
            name: rawName,
            mimeType: mime,
            sizeBytes: file.size,
            storageBotId,
            dataUrl,
          });
        }
      }
    } catch (err) {
      skippedReasons.push(
        `${rawName}: ${err instanceof Error ? err.message : "Unable to read file"}`,
      );
    }
  }

  return { attachments, skippedReasons };
}

/** Extracts pasted images or files from a React `ClipboardEvent`'s `DataTransfer`. */
export function extractFilesFromClipboardData(data: DataTransfer | null): File[] {
  if (!data) return [];
  const found: File[] = [];
  if (data.items && data.items.length > 0) {
    for (let i = 0; i < data.items.length; i += 1) {
      const item = data.items[i];
      if (item && item.kind === "file") {
        const f = item.getAsFile();
        if (f) {
          if (!f.name || f.name === "image.png") {
            const ext = (f.type.split("/")[1] || "png").replace(/[^a-z0-9]/gi, "") || "png";
            found.push(new File([f], `pasted-${Date.now()}-${i + 1}.${ext}`, { type: f.type }));
          } else {
            found.push(f);
          }
        }
      }
    }
  } else if (data.files && data.files.length > 0) {
    for (let i = 0; i < data.files.length; i += 1) {
      const f = data.files[i];
      if (f) found.push(f);
    }
  }
  return found;
}

/**
 * Reads clipboard images/files (via Async Clipboard API) or falls back to plain text
 * when the user taps "Paste from clipboard" inside the `+` Attach menu.
 */
export async function readClipboardAttachmentsOrText(): Promise<{
  files: File[];
  text: string | null;
}> {
  const files: File[] = [];
  try {
    if (navigator.clipboard && typeof navigator.clipboard.read === "function") {
      const items = await navigator.clipboard.read();
      let idx = 0;
      for (const item of items) {
        const mediaType = item.types.find(
          (t) => t.startsWith("image/") || t === "application/pdf" || t.startsWith("audio/"),
        );
        if (mediaType) {
          const blob = await item.getType(mediaType);
          const ext = (mediaType.split("/")[1] || "png").replace(/[^a-z0-9]/gi, "") || "png";
          idx += 1;
          files.push(new File([blob], `clipboard-${Date.now()}-${idx}.${ext}`, { type: mediaType }));
        }
      }
      if (files.length > 0) {
        return { files, text: null };
      }
    }
  } catch {
    // Fallback to text clipboard below (common in Android WebView)
  }

  try {
    if (navigator.clipboard && typeof navigator.clipboard.readText === "function") {
      const text = await navigator.clipboard.readText();
      if (text && text.trim()) {
        return { files: [], text };
      }
    }
  } catch {
    // Ignore permission refusal
  }
  return { files: [], text: null };
}

/** Executes `clientActions` returned by either 1-on-1 Bot or Group Room RPCs. */
export function executeBotClientActions(
  actions: BotClientAction[] | undefined,
  onOpenBotFile?: (target: BotViewerFileTarget) => void,
): void {
  if (!actions || actions.length === 0) return;
  const win = window as unknown as {
    AndroidCodeBridge?: {
      openNativePreview?: (url?: string) => void;
      openNativePreviewWithVault?: (url?: string, vaultJson?: string) => void;
      openFileInBrowser?: (filePath: string) => boolean;
      openNativeTerminal?: (workspacePath?: string, initialCommand?: string) => void;
    };
  };
  for (const action of actions) {
    if (action.type === "open_in_app_browser" && action.url) {
      if (action.vaultAutofill && win.AndroidCodeBridge?.openNativePreviewWithVault) {
        win.AndroidCodeBridge.openNativePreviewWithVault(
          action.url,
          JSON.stringify(action.vaultAutofill),
        );
      } else if (win.AndroidCodeBridge?.openNativePreview) {
        win.AndroidCodeBridge.openNativePreview(action.url);
      } else {
        window.open(action.url, "_blank", "noopener,noreferrer");
      }
    } else if (action.type === "open_vault_secure_form") {
      window.dispatchEvent(
        new CustomEvent("androidcode:open-vault-secure-form", { detail: action }),
      );
    } else if (action.type === "open_native_terminal") {
      win.AndroidCodeBridge?.openNativeTerminal?.(
        action.workspacePath ?? "",
        action.command ?? "",
      );
    } else if (action.type === "open_bot_file" && action.path) {
      if (
        action.openInBrowser &&
        action.absolutePath &&
        win.AndroidCodeBridge?.openFileInBrowser?.(action.absolutePath)
      ) {
        continue;
      }
      onOpenBotFile?.({
        name: action.name || action.path.split("/").pop() || "file",
        mimeType: action.mimeType || "application/octet-stream",
        workspacePath: action.path,
        storageBotId: action.botId,
        absolutePath: action.absolutePath,
      });
    }
  }
}
