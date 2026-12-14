import type {
  ConversationShareArtifactDescriptor,
  ConversationShareConfirmRequest,
} from "@zcode/shared";

export type ConversationShareConfirmRequestBase = Omit<
  ConversationShareConfirmRequest,
  "integrity"
> & {
  artifacts: ConversationShareArtifactDescriptor[];
};

export function verifyConversationShareIntegrity(_input: {
  payload: unknown;
  integrity?: unknown;
}): boolean {
  return false;
}
