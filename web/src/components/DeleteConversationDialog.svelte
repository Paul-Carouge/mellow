<script lang="ts">
  import { strings } from "../i18n";
  import type { MellowClient } from "../lib/client.svelte";
  import type { DirectMessageChannel } from "../lib/protocol";
  import { conversationDisplayName } from "./group-conversations";
  import ModalDialog from "./ModalDialog.svelte";
  import { forgetConversationNotificationSettings } from "./notification-preferences.svelte";

  // "Delete conversation" from a row's menu (ADR-0070), the destructive pattern of DESIGN.md §8:
  // Cancel takes focus. It goes for everyone in it, with its messages and files. Shift+click on
  // the row's pebble deletes without this dialog, as Shift deletes a message at once.
  interface Props {
    client: MellowClient;
    conversation: DirectMessageChannel;
    onclose: () => void;
    /** After it went from another place than the open one: the sentence for a live region. */
    ondone: (announcement: string) => void;
    fallbackFocus?: () => void;
  }

  let { client, conversation, onclose, ondone, fallbackFocus }: Props = $props();

  const name = $derived(conversationDisplayName(conversation, client.user?.id ?? null));
  // Plain: read by the dialog when it closes, after this component stopped updating.
  let hasSucceeded = false;

  async function deleteConversation() {
    // The open one closes under the reader, and the shell announces it once Friends shows.
    const wasOpen = client.selectedGuildId === null && client.selectedChannelId === conversation.id;
    const deletedName = name;
    await client.removeConversation(conversation.id);
    forgetConversationNotificationSettings(conversation.id);
    hasSucceeded = true;
    if (!wasOpen) {
      ondone(strings.conversations.deleted(deletedName));
    }
    onclose();
  }
</script>

<ModalDialog
  shouldReturnFocusToOpener={() => !hasSucceeded}
  title={strings.conversations.deleteTitle(name)}
  subtitle={strings.conversations.deleteBody}
  submitLabel={strings.conversations.deleteSubmit}
  busySubmitLabel={strings.conversations.deleting}
  failureSummary={strings.conversations.deleteFailed}
  isSubmitDanger
  {onclose}
  onsubmit={deleteConversation}
  {fallbackFocus}
/>
