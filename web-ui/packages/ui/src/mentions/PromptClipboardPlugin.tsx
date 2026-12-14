import { useEffect } from "react";
import { useLexicalComposerContext } from "@lexical/react/LexicalComposerContext";
import {
  $createTextNode,
  $getSelection,
  $isRangeSelection,
  $setSelection,
  COMMAND_PRIORITY_HIGH,
  COPY_COMMAND,
  CUT_COMMAND,
  PASTE_COMMAND,
  type LexicalEditor,
  type LexicalNode,
} from "lexical";
import {
  hasCanonicalMentionLinks,
  parseCanonicalMentionLinks,
} from "@/mentions/mentionMarkdown.js";
import { $createPromptMentionNode } from "@/mentions/nodes/PromptMentionNode.js";
import {
  $getAtomicPromptSelection,
  $getPromptSelectionMarkdown,
} from "@/mentions/promptSerialization.js";

function $buildNodesFromCanonicalLine(line: string): LexicalNode[] {
  const nodes: LexicalNode[] = [];
  for (const segment of parseCanonicalMentionLinks(line)) {
    if (segment.type === "mention") {
      nodes.push($createPromptMentionNode(segment.mention));
    } else if (segment.text) {
      nodes.push($createTextNode(segment.text));
    }
  }
  return nodes;
}

export function registerPromptClipboard(editor: LexicalEditor): () => void {
  const handle = (event: ClipboardEvent | KeyboardEvent | null, cut: boolean): boolean => {
    const selection = $getSelection();
    if (
      !$isRangeSelection(selection) ||
      selection.isCollapsed() ||
      !event ||
      !("clipboardData" in event) ||
      !event.clipboardData
    )
      return false;
    const atomic = $getAtomicPromptSelection(selection);
    try {
      event.clipboardData.setData("text/plain", $getPromptSelectionMarkdown(atomic));
    } catch {
      // 根因：返回 false 会继续进入 PlainTextPlugin 的默认 CUT，写入失败仍可能删除选区。
      // 消费失败事件，保留草稿，让用户可以再次复制/剪切。
      event.preventDefault();
      return true;
    }
    event.preventDefault();
    if (cut && editor.isEditable()) {
      $setSelection(atomic);
      atomic.removeText();
    }
    return true;
  };
  const handlePaste = (event: ClipboardEvent | InputEvent | KeyboardEvent | null): boolean => {
    if (!editor.isEditable() || !event || !("clipboardData" in event) || !event.clipboardData) {
      return false;
    }
    if (event.clipboardData.files.length > 0) {
      return false;
    }
    const plainText = event.clipboardData.getData("text/plain");
    if (!plainText || !hasCanonicalMentionLinks(plainText)) {
      return false;
    }
    const selection = $getSelection();
    if (!$isRangeSelection(selection)) {
      return false;
    }
    event.preventDefault();
    const lines = plainText.replace(/\r\n?/g, "\n").split("\n\n");
    lines.forEach((line, index) => {
      if (index > 0) {
        const current = $getSelection();
        if ($isRangeSelection(current)) {
          current.insertParagraph();
        }
      }
      const nodes = $buildNodesFromCanonicalLine(line);
      if (nodes.length > 0) {
        const current = $getSelection();
        if ($isRangeSelection(current)) {
          current.insertNodes(nodes);
        }
      }
    });
    return true;
  };
  const unregisterCopy = editor.registerCommand(
    COPY_COMMAND,
    (event) => handle(event, false),
    COMMAND_PRIORITY_HIGH,
  );
  const unregisterCut = editor.registerCommand(
    CUT_COMMAND,
    (event) => handle(event, true),
    COMMAND_PRIORITY_HIGH,
  );
  const unregisterPaste = editor.registerCommand(
    PASTE_COMMAND,
    (event) => handlePaste(event),
    COMMAND_PRIORITY_HIGH,
  );
  return () => {
    unregisterCopy();
    unregisterCut();
    unregisterPaste();
  };
}

export function PromptClipboardPlugin() {
  const [editor] = useLexicalComposerContext();
  useEffect(() => registerPromptClipboard(editor), [editor]);
  return null;
}
