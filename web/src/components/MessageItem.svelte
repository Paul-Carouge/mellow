<script lang="ts">
  import { onMount } from "svelte";

  import { strings } from "../i18n";
  import {
    type CustomEmoji,
    type ForwardOrigin,
    type Message,
    type PublicUser,
    type Role,
    type Snowflake,
    MAXIMUM_MESSAGE_LENGTH,
  } from "../lib/protocol";
  import { type MentionReader, doesMessageMentionReader } from "../lib/reader-mentions";
  import { autosize } from "./autosize.svelte";
  import Avatar from "./Avatar.svelte";
  import {
    displayName,
    fullTimestampLabel,
    messageTimestampLabel,
    timeOfDayLabel,
    unixMillisecondsOfSnowflake,
  } from "./format";
  import { contextMenuTrigger } from "./context-menu-trigger";
  import { profileTrigger } from "./profile-surfaces.svelte";
  import { type MenuLine, type MessageMenuAction, messageMenuActions } from "./context-menus";
  import Icon from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import type { MenuOrigin } from "./menu-placement";
  import { type ReactionAndPinActions, hoverBarActions } from "./message-actions";
  import { MESSAGE_CARD_CLASS } from "./message-card";
  import type { MessageEditor } from "./message-editor.svelte";
  import MessageReactions from "./MessageReactions.svelte";
  import { reactionKey } from "../lib/reactions";
  import { messageGifMediaOf } from "../lib/klipy";
  import { currentDay } from "./current-day.svelte";
  import { createPopoverToggle } from "./popover-toggle";
  import { noteEmojiUsed, quickReactionEmoji } from "./recent-emoji.svelte";
  import { isJumboEmojiMessage } from "./custom-emoji";
  import { markdownMentionsUser, parseMessageMarkdown } from "./markdown";
  import type { MentionablePeople } from "./mentions";
  import MessageAttachments from "./MessageAttachments.svelte";
  import MessageGif from "./MessageGif.svelte";
  import MessageLinkPreviews from "./MessageLinkPreviews.svelte";
  import MessageMarkdown from "./MessageMarkdown.svelte";
  import { MESSAGE_LENGTH_COUNTER_THRESHOLD } from "./message-length";
  import type { MessageListRow } from "./message-rows";
  import { isPollEnded } from "../lib/polls";
  import PollCard from "./PollCard.svelte";
  import ProgressBarCard from "./ProgressBarCard.svelte";
  import { pendingChecklistPreview, pendingProgressBarPreview, pendingRoleMenuPreview } from "./tracker-view";
  import { pollClockNow } from "./poll-clock.svelte";
  import { pendingPollPreview } from "./poll-view";
  import { durationTokenInMilliseconds, lengthTokenInPixels } from "./tokens";
  import RoleIcon from "./RoleIcon.svelte";
  import AddReactionGlyph from "./AddReactionGlyph.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";

  // One message row (DESIGN.md §5.4): group start with avatar, author and time, or a continuation
  // aligned on the gutter; the hover bar with its actions; the inline editor; outbox states.
  interface Props {
    row: MessageListRow;
    currentUser: PublicUser;
    /** The original's author and text, or no author and a sentence when it is not here; null when not a reply. */
    replyReference: { author: PublicUser | null; text: string } | null;
    /** The author's role colour, already readable on the sheet; null keeps the heading colour. */
    authorColor: string | null;
    /** The author's highest role with an icon, shown after their name (ADR-0050); null for none. */
    authorRoleIcon?: Role | null;
    /** Who "@name" can point at here: the server's members or the conversation's people. */
    mentionablePeople: MentionablePeople;
    /** The custom emoji whose picture the user may load (`MellowClient.knownCustomEmojis`). */
    customEmojis: ReadonlyMap<Snowflake, CustomEmoji>;
    /** The roles a `<@&id>` names (`MellowClient.knownRoles`). */
    roles: ReadonlyMap<Snowflake, Role>;
    /** The reader and their roles here, for "mentions me" (ADR-0040). */
    mentionReader: MentionReader;
    /** The server fills `mention_ids` (absent when empty): it decides who a message mentions. */
    doesServerFindMentions: boolean;
    /**
     * The instance has GIFs (ADR-0042): only then does its page's policy let Klipy's media in, so
     * only then is a Klipy address shown as the GIF rather than as its link.
     */
    areGifsShown: boolean;
    canSendMessages: boolean;
    canManageMessages: boolean;
    reactionAndPinActions: ReactionAndPinActions;
    isEditing: boolean;
    /** The chat's inline editor: its text while `isEditing`. */
    messageEditor: MessageEditor;
    isRovingTarget: boolean;
    /** The list's message menu is open on this message. */
    isMenuOpen: boolean;
    /** More, a right-click, a long press or Shift+F10: the list opens its one message menu. */
    onopenmenu: (message: Message, lines: MenuLine<MessageMenuAction>[], origin: MenuOrigin, invoker: HTMLElement) => void;
    /** The same on the author's avatar or name: the person's menu. */
    onopenauthormenu: (author: PublicUser, origin: MenuOrigin, invoker: HTMLElement) => boolean;
    maximumEditorHeight: () => number;
    onreply: (message: Message) => void;
    /** Opens the forward dialog on this message (ADR-0039). */
    onforward: (message: Message) => void;
    /** "#général" for a forward's original channel, or null when the reader does not know it. */
    forwardOriginPlaceOf: (channelId: Snowflake) => string | null;
    /** The footer of a forward: its original, in its own channel. */
    onopenforwardorigin: (origin: ForwardOrigin) => void;
    onstartedit: (message: Message) => void;
    onsaveedit: (message: Message) => void;
    oncanceledit: () => void;
    /** `skipConfirmation` when Shift was held, as on Discord. */
    ondelete: (message: Message, skipConfirmation: boolean) => void;
    oncopy: (text: string) => void;
    onretry: (nonce: string) => void;
    ondiscard: (nonce: string) => void;
    /** Focus entered the row: it becomes the list's single Tab stop. */
    onfocusrow: () => void;
  }

  let {
    row,
    currentUser,
    replyReference,
    authorColor,
    authorRoleIcon = null,
    mentionablePeople,
    customEmojis,
    roles,
    mentionReader,
    doesServerFindMentions,
    areGifsShown,
    canSendMessages,
    canManageMessages,
    reactionAndPinActions: actions,
    isEditing,
    messageEditor: editor,
    isRovingTarget,
    isMenuOpen,
    onopenmenu,
    onopenauthormenu,
    maximumEditorHeight,
    onreply,
    onforward,
    forwardOriginPlaceOf,
    onopenforwardorigin,
    onstartedit,
    onsaveedit,
    oncanceledit,
    ondelete,
    oncopy,
    onretry,
    ondiscard,
    onfocusrow,
  }: Props = $props();

  const message = $derived(row.kind === "sent" ? row.message : null);
  const author = $derived(message ? message.author : currentUser);
  const content = $derived(row.kind === "sent" ? row.message.content : row.pending.content);
  const attachments = $derived(row.kind === "sent" ? (row.message.attachments ?? []) : row.pending.attachments);
  const sentAt = $derived(row.kind === "sent" ? row.sentAt : null);
  const isOwn = $derived(author.id === currentUser.id);
  const isSending = $derived(row.kind === "pending" && row.pending.status === "sending");
  const isFailed = $derived(row.kind === "pending" && row.pending.status === "failed");
  // A primitive, so a guild update that leaves it as it was parses no row again.
  const isEveryoneMentioned = $derived(
    mentionReader.guildId !== null && (message?.mention_role_ids ?? []).includes(mentionReader.guildId),
  );
  const contentBlocks = $derived(
    parseMessageMarkdown(content, mentionablePeople, customEmojis, { roles, isEveryoneMentioned }),
  );
  const isJumbo = $derived(isJumboEmojiMessage(contentBlocks));
  // A message that is only a Klipy media address is the GIF itself (ADR-0042); the link comes
  // back when the GIF cannot be shown.
  const gifMedia = $derived(areGifsShown ? messageGifMediaOf(content) : null);
  let failedGifUrl = $state<string | null>(null);
  const forwardedFrom = $derived(message?.forwarded_from ?? null);
  // A poll in the outbox shows as it will arrive (ADR-0043).
  const poll = $derived(
    row.kind === "sent"
      ? (row.message.poll ?? null)
      : row.pending.poll
        ? pendingPollPreview(row.pending.poll, pollClockNow())
        : null,
  );
  // So do a checklist and a progress bar (ADR-0047).
  const checklist = $derived(
    row.kind === "sent"
      ? (row.message.checklist ?? null)
      : row.pending.checklist
        ? pendingChecklistPreview(row.pending.checklist)
        : null,
  );
  const progressBar = $derived(
    row.kind === "sent"
      ? (row.message.progress_bar ?? null)
      : row.pending.progressBar
        ? pendingProgressBarPreview(row.pending.progressBar)
        : null,
  );
  // And a role menu (ADR-0069).
  const roleMenu = $derived(
    row.kind === "sent"
      ? (row.message.role_menu ?? null)
      : row.pending.roleMenu
        ? pendingRoleMenuPreview(row.pending.roleMenu)
        : null,
  );
  const isTracker = $derived(checklist !== null || progressBar !== null || roleMenu !== null);
  // Their own chunks, fetched once with the first checklist or role menu on screen, so the
  // startup chunk stays under its size budget.
  const loadChecklistCard = () => import("./ChecklistCard.svelte");
  const loadRoleMenuCard = () => import("./RoleMenuCard.svelte");
  // A call's trace (ADR-0062): never edited, forwarded or copied as text, as a poll.
  const callRecord = $derived(message?.call ?? null);
  // Its own small chunk, fetched once with the first call message on screen.
  const loadCallMessage = () => import("./CallMessage.svelte");
  // Only a forward's place is looked up, among the channels the reader knows.
  const forwardOriginPlace = $derived(forwardedFrom ? forwardOriginPlaceOf(forwardedFrom.channel_id) : null);
  const forwardOriginSentAt = $derived(forwardedFrom ? unixMillisecondsOfSnowflake(forwardedFrom.message_id) : null);
  // The server's ids first (people, roles the reader holds, @everyone); the client's own reading
  // too, for messages written before the server found mentions (migration 16) and for older
  // servers. A forward never mentions anyone: its words were written for another audience
  // (ADR-0039).
  const isMentioningCurrentUser = $derived(
    forwardedFrom === null &&
      ((message !== null && doesMessageMentionReader(message, mentionReader)) ||
        markdownMentionsUser(contentBlocks, currentUser.id)),
  );


  // "Sending…" appears only after a delay, so fast sends do not flicker (DESIGN.md §5.4).
  let isSendingLabelShown = $state(false);
  onMount(() => {
    const timer = setTimeout(() => (isSendingLabelShown = true), durationTokenInMilliseconds("motion-delay-pending-label"));
    return () => clearTimeout(timer);
  });

  const isEditorCounterShown = $derived(isEditing && editor.charactersLeft <= MESSAGE_LENGTH_COUNTER_THRESHOLD);

  function handleEditorKeydown(event: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) {
    if (!message) {
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      oncanceledit();
    } else if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      onsaveedit(message);
    }
  }

  const reactions = $derived(message?.reactions ?? []);
  const isPinned = $derived(message?.pinned === true);
  let moreButton = $state<HTMLButtonElement | null>(null);
  const menuToggle = createPopoverToggle(() => isMenuOpen);
  const pickerToggle = createPopoverToggle(() => message !== null && actions.heldMessageId === message.id);
  // Only a hovered or focused row builds its action bar and menu: in every row they were two
  // thirds of the list's elements. A tapped row keeps its bar after the finger lifts; a row only
  // crossed while scrolling (its touch is cancelled) does not.
  let isPointerOver = $state(false);
  let hasFocusWithin = $state(false);
  const isActionBarBuilt = $derived(
    isPointerOver ||
      hasFocusWithin ||
      // The row holding the Tab stop keeps its bar, so focus can go back to the button that opened
      // a dialog (focus leaves the row while the dialog is open).
      isRovingTarget ||
      isMenuOpen ||
      (message !== null && actions.heldMessageId === message.id),
  );
  // The More button and a right-click open the same menu (DESIGN.md §5.4).
  const menuLines = $derived(
    message
      ? messageMenuActions({
          isOwn,
          isForward: forwardedFrom !== null,
          isPoll: poll !== null || callRecord !== null,
          isTracker,
          isPollOpen: poll !== null && !isPollEnded(poll, pollClockNow()),
          hasText: message.content.trim() !== "",
          hasReactions: reactions.length > 0,
          isPinned,
          canSendMessages,
          canManageMessages,
          canAddReactions: actions.canAddReactions,
          canJoinReactions: actions.canJoinReactions,
          canRemoveReactions: actions.canRemoveReactions,
          canManagePins: actions.canManagePins,
          canViewAuthorProfile: true,
        })
      : [],
  );
  // Shift held over the row with a mouse brings Delete into the bar, as on Discord. Only a row
  // under the pointer listens, so the whole list does not.
  let actionBar = $state<HTMLElement | null>(null);
  let isShiftHeld = $state(false);
  $effect(() => {
    if (!isPointerOver) {
      return;
    }
    // Not while focus is in the bar: there Shift is for Shift+Tab, and a button appearing then
    // vanishing under focus would drop it to the page (keyboard users keep Delete in More).
    const noteShift = (event: KeyboardEvent) =>
      (isShiftHeld = event.shiftKey && !actionBar?.contains(document.activeElement));
    const forgetShift = () => (isShiftHeld = false);
    window.addEventListener("keydown", noteShift);
    window.addEventListener("keyup", noteShift);
    window.addEventListener("blur", forgetShift);
    return () => {
      window.removeEventListener("keydown", noteShift);
      window.removeEventListener("keyup", noteShift);
      window.removeEventListener("blur", forgetShift);
    };
  });
  // On the first visible row the bar would stand above the list's top edge and be cut: it moves
  // down just enough to stay whole. Measured each time it is built (the row hovered or focused).
  let actionBarDropInPixels = $state(0);
  $effect(() => {
    const row = actionBar?.parentElement;
    if (!row) {
      return;
    }
    const listTop = scrollingAncestorOf(row)?.getBoundingClientRect().top ?? 0;
    const barTop = row.getBoundingClientRect().top + lengthTokenInPixels("component-action-bar-offset-top");
    actionBarDropInPixels = Math.max(listTop + lengthTokenInPixels("space-2xs") - barTop, 0);
  });

  function scrollingAncestorOf(element: HTMLElement): HTMLElement | null {
    for (let ancestor = element.parentElement; ancestor; ancestor = ancestor.parentElement) {
      const { overflowY } = getComputedStyle(ancestor);
      if (overflowY === "auto" || overflowY === "scroll") {
        return ancestor;
      }
    }
    return null;
  }
  const hoverBar = $derived(
    message
      ? hoverBarActions({
          isOwn,
          isForward: forwardedFrom !== null,
          // Checklists and progress bars follow polls here (ADR-0047).
          isPoll: poll !== null || isTracker || callRecord !== null,
          hasText: message.content.trim() !== "",
          canSendMessages,
          canManageMessages,
          isShiftHeld: isPointerOver && isShiftHeld,
          hasMenu: menuLines.length > 0,
        })
      : [],
  );

  function openMenuFrom(origin: MenuOrigin, invoker: HTMLElement, source: "pointer" | "keyboard"): boolean {
    if (!message || isEditing || menuLines.length === 0) {
      return false;
    }
    // From the keyboard, where the More button would open it, so it does not cover the message.
    const keyboardOrigin: MenuOrigin | null =
      source === "keyboard" && moreButton
        ? { kind: "anchor", bounds: moreButton.getBoundingClientRect(), align: "end" }
        : null;
    onopenmenu(message, menuLines, keyboardOrigin ?? origin, invoker);
    return true;
  }

  const authorMenuTrigger = contextMenuTrigger((origin, invoker) => onopenauthormenu(author, origin, invoker));

  function focusEditorAtEnd(textarea: HTMLTextAreaElement) {
    if (!editor.shouldTakeFocus) {
      return;
    }
    textarea.focus();
    textarea.setSelectionRange(textarea.value.length, textarea.value.length);
  }
</script>

{#snippet editedLabel()}{#if message?.edited_at_unix_milliseconds}<span
      class="type-message-timestamp text-(--mw-component-message-edited-text) select-none"
      title={strings.messages.editedAt(fullTimestampLabel(message.edited_at_unix_milliseconds))}
      >{strings.messages.edited}</span
    >{/if}{/snippet}

<!-- A card's shape while its chunk arrives, so the list does not move when it lands: the raised
     card, its heading and one row per item (a role menu's pills are counted as rows too). -->
{#snippet cardPlaceholder(rowCount: number, maximumWidthClass: string)}
  <div aria-hidden="true" class="mt-3xs mb-(--mw-component-message-card-lip-height) {maximumWidthClass} {MESSAGE_CARD_CLASS}">
    <div class="min-h-(--mw-component-message-card-disc-size)"></div>
    <div class="flex flex-col gap-(--mw-component-checklist-row-gap)">
      {#each { length: rowCount } as _, index (index)}
        <div class="min-h-(--mw-component-checklist-row-min-height) rounded-(--mw-component-checklist-row-radius) bg-(--mw-component-checklist-row-background)"></div>
      {/each}
    </div>
  </div>
{/snippet}

{#snippet pinnedMark()}
  <span class="inline-flex self-center text-(--mw-component-reaction-pinned-icon)" title={strings.pins.pinned}>
    <Icon name="push-pin" class="size-(--mw-component-reaction-pinned-icon-size)" />
    <span class="sr-only">{strings.pins.pinned}</span>
  </span>
{/snippet}

{#snippet body()}
  <div
    class={[
      "type-message",
      isSending ? "text-(--mw-component-message-pending-text)" : "text-(--mw-component-message-body-text)",
    ]}
  >
    {#if !row.startsAuthorGroup}<span class="sr-only">{strings.messages.authorSaid(displayName(author), "")}</span>{/if}
    {#if gifMedia && gifMedia.url !== failedGifUrl}
      {@const shownGif = gifMedia}
      <MessageGif media={shownGif} onfailed={() => (failedGifUrl = shownGif.url)} />
      {@render editedLabel()}
    {:else}
      <MessageMarkdown
        blocks={contentBlocks}
        isJumbo={isJumbo}
        currentUserId={currentUser.id}
        trailing={message?.edited_at_unix_milliseconds ? editedLabel : undefined}
      />
    {/if}
  </div>
{/snippet}

{#snippet reactionsOf(sentMessage: Message)}
  <MessageReactions
    {reactions}
    {customEmojis}
    currentUserId={currentUser.id}
    canJoin={actions.canJoinReactions}
    canAddNew={actions.canAddReactions}
    isHeld={actions.heldMessageId === sentMessage.id}
    ontoggle={(emoji) => actions.toggleReaction(sentMessage, emoji)}
    onopenpicker={(anchor) => actions.openPicker(sentMessage, anchor)}
    loadUsers={(emoji) => actions.loadReactors(sentMessage, emoji)}
  />
{/snippet}

<!-- Messages take focus (one roving Tab stop, arrows between them) so their actions are reachable
     by keyboard, as on Discord (DESIGN.md §7.2). -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<li
  data-row-key={row.key}
  tabindex={isRovingTarget ? 0 : -1}
  onfocusin={() => {
    hasFocusWithin = true;
    onfocusrow();
  }}
  onfocusout={(event) => (hasFocusWithin = event.currentTarget.contains(event.relatedTarget as Node | null))}
  onpointerenter={(event) => {
    isPointerOver = true;
    isShiftHeld = event.shiftKey;
  }}
  onpointerleave={(event) => {
    if (event.pointerType !== "touch") {
      isPointerOver = false;
    }
  }}
  onpointercancel={() => (isPointerOver = false)}
  {@attach contextMenuTrigger(openMenuFrom)}
  class={[
    "group relative [-webkit-touch-callout:none] [&_a[href]]:[-webkit-touch-callout:default] pr-(--message-padding-trailing,var(--mw-component-message-padding-trailing)) pl-(--mw-component-message-gutter) py-(--mw-component-message-padding-block) transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) focus-visible:focus-ring-inset",
    row.startsAuthorGroup && "mt-(--mw-component-message-group-gap)",
    // A message that mentions you: tint and a leading bar, so colour is never the only sign.
    isMentioningCurrentUser
      ? "bg-(--mw-component-mention-background) shadow-[inset_var(--mw-component-mention-bar-width)_0_0_0_var(--mw-component-mention-bar-color)] hover:bg-(--mw-component-mention-background-hover)"
      : isEditing
        ? "bg-(--mw-component-message-background-hover)"
        : "hover:bg-(--mw-component-message-background-hover) focus-within:bg-(--mw-component-message-background-hover)",
  ]}
>
  {#if isMentioningCurrentUser}
    <span class="sr-only">{strings.messages.mentionsYou}</span>
  {/if}
  {#if replyReference}
    <!-- The spine runs from the author's avatar up to the original (DESIGN.md §5.4). -->
    <p class="reply-reference relative flex h-(--mw-component-message-reply-height) min-w-0 items-center gap-2xs type-body text-text-secondary">
      {#if replyReference.author}
        <Avatar user={replyReference.author} sizeToken="--mw-component-message-reply-avatar-size" />
        <span class="shrink-0 font-medium text-text-heading">{displayName(replyReference.author)}</span>
      {:else}
        <Icon name="arrow-bend-up-left" class="size-(--mw-component-message-reply-avatar-size)" />
      {/if}
      <span class="truncate">{replyReference.text}</span>
    </p>
  {/if}

  {#if row.startsAuthorGroup}
    <!-- Pointer only, like the message's other inner controls: the list keeps one Tab stop
         (DESIGN.md §7.2, §5.7.3). -->
    <span
      {@attach authorMenuTrigger}
      {@attach profileTrigger(author, { placement: "below", opensProfileOnClick: true })}
      class={[
        "absolute left-(--mw-component-message-avatar-inset) cursor-pointer",
        replyReference
          ? "top-[calc(var(--mw-component-message-padding-block)_+_var(--mw-space-2xs)_+_var(--mw-component-message-reply-height))]"
          : "top-[calc(var(--mw-component-message-padding-block)_+_var(--mw-space-3xs))]",
      ]}
    >
      <Avatar user={author} sizeToken="--mw-component-message-avatar-size" />
    </span>
    <h3 class="flex flex-wrap items-baseline gap-x-xs">
      <span
        class="cursor-pointer type-message-author text-(--mw-component-message-author-text) hover:underline"
        style:color={authorColor}
        {@attach authorMenuTrigger}
        {@attach profileTrigger(author, { placement: "below", opensProfileOnClick: true })}>{displayName(author)}</span
      >
      {#if authorRoleIcon}
        <!-- After the name, before the time, as on Discord; the role's name is its label. -->
        <span class="inline-flex self-center"><RoleIcon role={authorRoleIcon} sizeToken="--mw-component-role-icon-message-size" /></span>
      {/if}
      {#if sentAt !== null}
        <time
          datetime={new Date(sentAt).toISOString()}
          title={fullTimestampLabel(sentAt)}
          class="type-message-timestamp text-(--mw-component-message-timestamp-text)"
          >{messageTimestampLabel(sentAt, currentDay())}</time
        >
      {/if}
      {#if isPinned}{@render pinnedMark()}{/if}
    </h3>
  {:else if sentAt !== null}
    <time
      datetime={new Date(sentAt).toISOString()}
      title={fullTimestampLabel(sentAt)}
      aria-hidden="true"
      class="invisible absolute left-0 w-(--mw-component-message-gutter) text-center type-message-timestamp text-(--mw-component-message-timestamp-text) group-focus-within:visible group-hover:visible"
      >{timeOfDayLabel(sentAt)}</time
    >
    {#if isPinned}
      <!-- In the gutter's trailing corner, clear of the hover time. -->
      <span class="absolute top-(--mw-component-message-padding-block) left-[calc(var(--mw-component-message-gutter)_-_var(--mw-component-reaction-pinned-icon-size)_-_var(--mw-space-xs))]"
        >{@render pinnedMark()}</span
      >
    {/if}
  {/if}

  {#if isEditing && message}
    <div class="flex flex-col gap-(--mw-component-message-editor-hint-gap) py-(--mw-space-3xs)">
      <textarea
        bind:value={editor.text}
        rows="1"
        aria-label={strings.messages.editMessage}
        aria-describedby={isEditorCounterShown
          ? `edit-hint-${message.id} edit-characters-left-${message.id}`
          : `edit-hint-${message.id}`}
        class="w-full resize-none rounded-(--mw-component-message-editor-radius) bg-(--mw-component-message-editor-background) px-(--mw-component-message-editor-padding-inline) py-(--mw-component-message-editor-padding-block) type-message text-(--mw-component-message-editor-text) focus-visible:focus-ring-inset"
        onkeydown={handleEditorKeydown}
        {@attach autosize(() => editor.text, maximumEditorHeight)}
        {@attach focusEditorAtEnd}
      ></textarea>
      {#if editor.isTooLong && editor.hasTriedSavingTooLong}
        <p role="alert" class="type-message-subtext text-(--mw-component-composer-error-text)">
          {strings.chat.messageTooLong(MAXIMUM_MESSAGE_LENGTH)}
        </p>
      {/if}
      <div class="flex gap-xs type-message-subtext text-(--mw-component-message-editor-hint-text)">
        <p id="edit-hint-{message.id}" class="min-w-0 flex-1">
          {strings.messages.escTo} <button
            type="button"
            class="text-(--mw-component-message-editor-hint-link) hover:underline"
            aria-label={strings.messages.cancelEditing}
            onclick={oncanceledit}>{strings.messages.cancelLowercase}</button
          >
          {strings.messages.enterTo}
          <button
            type="button"
            class="text-(--mw-component-message-editor-hint-link) hover:underline"
            aria-label={strings.messages.saveChanges}
            onclick={() => onsaveedit(message)}>{strings.messages.saveLowercase}</button
          >
        </p>
        {#if isEditorCounterShown}
          <!-- The composer's counter: only near the limit, the number alone on screen. -->
          <span
            id="edit-characters-left-{message.id}"
            class={["shrink-0 tabular-nums", editor.isTooLong && "text-(--mw-component-composer-error-text)"]}
          >
            <span aria-hidden="true">{editor.charactersLeft}</span>
            <span class="sr-only">{strings.chat.messageCharactersLeft(editor.charactersLeft)}</span>
          </span>
        {/if}
      </div>
    </div>
  {:else if forwardedFrom && forwardOriginSentAt !== null}
    <!-- A forward (ADR-0039): the copied words and files held by the quote bar, named "Forwarded"
         above and by their place and date below. -->
    {@const origin = forwardedFrom}
    <div
      class="mt-3xs flex flex-col gap-2xs border-l-(length:--mw-component-message-quote-bar-width) border-(--mw-component-message-quote-bar-color) pl-sm"
    >
      <p class="flex items-center gap-2xs type-message-timestamp text-text-muted">
        <Icon name="arrow-bend-up-right" class="size-(--mw-component-message-status-icon-size)" />
        {strings.forward.forwarded}
      </p>
      {@render body()}
      {#if attachments.length > 0}
        <MessageAttachments {attachments} isPending={false} authorName={displayName(author)} sentAtUnixMilliseconds={sentAt} />
      {/if}
      {#if forwardOriginPlace !== null}
        <p>
          <button
            type="button"
            class="inline-flex min-h-(--mw-size-hit-desktop-min) items-center rounded-xs type-message-timestamp text-text-muted hover:text-text-secondary hover:underline focus-visible:focus-ring pointer-coarse:min-h-(--mw-size-hit-web-min)"
            aria-label={strings.forward.goToOriginal(forwardOriginPlace, fullTimestampLabel(forwardOriginSentAt))}
            onclick={() => onopenforwardorigin(origin)}
            >{forwardOriginPlace} · {messageTimestampLabel(forwardOriginSentAt, currentDay())}</button
          >
        </p>
      {:else}
        <p class="type-message-timestamp text-text-muted">
          <time datetime={new Date(forwardOriginSentAt).toISOString()} title={fullTimestampLabel(forwardOriginSentAt)}
            ><span class="sr-only">{strings.forward.originalFrom(fullTimestampLabel(forwardOriginSentAt))}</span><span aria-hidden="true"
              >{messageTimestampLabel(forwardOriginSentAt, currentDay())}</span
            ></time
          >
        </p>
      {/if}
    </div>
    {#if message}
      {@render reactionsOf(message)}
    {/if}
  {:else if callRecord && message}
    {#await loadCallMessage()}
      <!-- The line's height while its chunk arrives, so the list does not move. -->
      <div class="min-h-(--mw-component-call-message-disc-size)"></div>
    {:then { default: CallMessage }}
      <CallMessage call={callRecord} messageId={message.id} readerId={currentUser.id} />
    {:catch}
      <p class="type-message text-(--mw-component-call-message-text)">{strings.calls.callNoun}</p>
    {/await}
    {@render reactionsOf(message)}
  {:else if poll}
    <PollCard
      {poll}
      isPending={row.kind === "pending"}
      canVote={actions.canVoteInPolls}
      onchoose={(answerId) => message && actions.choosePollAnswer(message, answerId)}
      onremovevote={() => message && actions.removeOwnPollVotes(message)}
      onviewvoters={(answerId) => message && actions.viewPollVoters(message, answerId)}
    />
    {#if message}
      {@render reactionsOf(message)}
    {/if}
  {:else if checklist}
    {#await loadChecklistCard()}
      {@render cardPlaceholder(checklist.items.length, "max-w-(--mw-component-checklist-max-width)")}
    {:then { default: ChecklistCard }}
      <ChecklistCard
        {checklist}
        isPending={row.kind === "pending"}
        canTick={actions.canTickChecklists}
        canWrite={actions.canSendMessages}
        canEdit={message !== null && actions.canEditTracker(message)}
        nameOfUser={actions.nameOfUser}
        ontoggle={(itemId) => message && actions.toggleChecklistItem(message, itemId)}
        onadd={(text) => (message ? actions.addChecklistItem(message, text) : Promise.resolve(false))}
        onrename={(itemId, text) => (message ? actions.renameChecklistItem(message, itemId, text) : Promise.resolve(false))}
        onremove={(itemId) => (message ? actions.removeChecklistItem(message, itemId) : Promise.resolve(false))}
      />
    {:catch}
      <p class="type-message text-(--mw-component-message-body-text)">{strings.checklists.summary(checklist.title)}</p>
    {/await}
    {#if message}
      {@render reactionsOf(message)}
    {/if}
  {:else if progressBar}
    <ProgressBarCard
      bar={progressBar}
      isPending={row.kind === "pending"}
      canEdit={message !== null && actions.canEditTracker(message)}
      onupdate={() => message && actions.updateProgressBar(message)}
      onsetvalue={(value) => (message ? actions.setProgressBarValue(message, value) : Promise.resolve(false))}
    />
    {#if message}
      {@render reactionsOf(message)}
    {/if}
  {:else if roleMenu}
    {#await loadRoleMenuCard()}
      {@render cardPlaceholder(roleMenu.options.length, "max-w-(--mw-component-role-menu-max-width)")}
    {:then { default: RoleMenuCard }}
      <RoleMenuCard
        {roleMenu}
        isPending={row.kind === "pending"}
        {roles}
        heldRoleIds={actions.heldRoleIds}
        {customEmojis}
        canManage={actions.canManageRoleMenus}
        ontake={message ? (roleId, isTaken) => actions.takeRoleMenuRole(message, roleId, isTaken) : undefined}
        onedit={() => message && actions.editRoleMenu(message)}
        onsetclosed={(isClosed) => message && actions.setRoleMenuClosed(message, isClosed)}
      />
    {:catch}
      <p class="type-message text-(--mw-component-message-body-text)">{strings.roleMenus.summary(roleMenu.title)}</p>
    {/await}
    {#if message}
      {@render reactionsOf(message)}
    {/if}
  {:else}
    {@render body()}
    {#if attachments.length > 0}
      <MessageAttachments {attachments} isPending={row.kind === "pending"} authorName={displayName(author)} sentAtUnixMilliseconds={sentAt} />
    {/if}
    {#if message?.link_previews}
      <MessageLinkPreviews previews={message.link_previews} channelId={message.channel_id} messageId={message.id} />
    {/if}
    {#if message}
      {@render reactionsOf(message)}
    {/if}
  {/if}

  {#if isSending && isSendingLabelShown}
    <p class="type-message-subtext text-(--mw-component-message-pending-text)">{strings.messages.sending}</p>
  {/if}
  {#if isFailed && row.kind === "pending"}
    <p class="flex flex-wrap items-center gap-x-xs type-message-subtext text-(--mw-component-message-failed-status-text)">
      <Icon name="warning-circle" class="size-(--mw-component-message-status-icon-size)" />
      {strings.messages.notSent}
      {#if row.pending.failureReason}
        <span class="first-letter:uppercase">{row.pending.failureReason}</span>
      {/if}
      <button
        type="button"
        class="min-h-(--mw-size-hit-desktop-min) text-(--mw-component-message-editor-hint-link) hover:underline pointer-coarse:min-h-(--mw-size-hit-web-min)"
        aria-label={strings.messages.retryLabel}
        onclick={() => onretry(row.pending.nonce)}>{strings.messages.retry}</button
      >
      <button
        type="button"
        class="min-h-(--mw-size-hit-desktop-min) text-(--mw-component-message-editor-hint-link) hover:underline pointer-coarse:min-h-(--mw-size-hit-web-min)"
        aria-label={strings.messages.deleteUnsentLabel}
        onclick={() => ondiscard(row.pending.nonce)}>{strings.common.delete}</button
      >
    </p>
  {/if}

  {#if message && !isEditing && isActionBarBuilt}
    {@const buttonClass =
      "size-(--mw-component-action-bar-disc-size) rounded-full text-(--mw-component-action-bar-action-icon) hover:bg-(--mw-component-action-bar-action-background-hover) hover:text-(--mw-component-action-bar-action-icon-hover) focus-visible:focus-ring"}
    {@const iconClass = "size-(--mw-component-action-bar-icon-size)"}
    <!-- The bar rises above the row, over the message before it: while the row is hovered, this
         strip keeps the pointer on it on the way up, so the bar never jumps to the message above
         (owner, 2026-12-08). -->
    <span
      aria-hidden="true"
      class="hover-bar-reach"
      style:height="calc(-1 * (var(--mw-component-action-bar-offset-top) + {actionBarDropInPixels}px))"
    ></span>
    <!-- Hidden until the row is hovered or holds focus; hidden controls leave the Tab order. Its
         picker or menu open, it stays, so focus can come back to the button that opened them. -->
    <div
      bind:this={actionBar}
      role="toolbar"
      aria-label={strings.messages.actions}
      class={[
        "hover-bar invisible absolute right-(--mw-component-action-bar-offset-trailing) z-10 flex items-center gap-(--mw-component-action-bar-pill-gap) rounded-full bg-(--mw-component-action-bar-pill-background) p-(--mw-component-action-bar-pill-padding) group-focus-within:visible group-hover:visible",
        (isMenuOpen || actions.heldMessageId === message.id) && "visible",
        // On a touch screen the menu covers the message (a sheet on phones): the bar would only
        // sit under it. Focus goes back to the message instead.
        isMenuOpen && "pointer-coarse:invisible!",
      ]}
      style:top="calc(var(--mw-component-action-bar-offset-top) + {actionBarDropInPixels}px)"
    >
      {#if actions.canAddReactions}
        <!-- Quick reactions, as on Discord; too wide for a phone, where the picker stays. -->
        {#each quickReactionEmoji() as emoji (emoji)}
          <button
            type="button"
            aria-label={strings.reactions.reactWith(emoji)}
            aria-pressed={reactions.some((reaction) => reaction.me && reaction.emoji === reactionKey(emoji))}
            title={strings.reactions.reactWith(emoji)}
            class="quick-reaction inline-flex size-(--mw-component-action-bar-disc-size) shrink-0 items-center justify-center rounded-full text-(length:--mw-component-action-bar-quick-reaction-emoji-size) leading-none focus-visible:focus-ring pointer-coarse:hidden"
            onclick={() => {
              noteEmojiUsed(emoji);
              actions.toggleReaction(message, emoji);
            }}>{emoji}</button
          >
        {/each}
        <button
          type="button"
          aria-label={strings.reactions.addReaction}
          title={strings.reactions.addReaction}
          class="add-reaction mw-icon-button inline-flex shrink-0 items-center justify-center {buttonClass} pointer-coarse:size-(--mw-size-hit-web-min)"
          onpointerdown={pickerToggle.notePress}
          onclick={(event) => {
            if (pickerToggle.shouldOpenOnClick()) {
              playInterfaceSound("press");
              actions.openPicker(message, event.currentTarget);
            }
          }}
        >
          <AddReactionGlyph />
        </button>
        <span aria-hidden="true" class="hover-bar-rule"></span>
      {/if}
      {#each hoverBar as action (action)}
        {#if action === "edit"}
          <IconButton icon="pencil-simple" label={strings.common.edit} isRound class={buttonClass} {iconClass} onclick={() => onstartedit(message)} />
        {:else if action === "reply"}
          <IconButton icon="arrow-bend-up-left" label={strings.messages.reply} isRound class={buttonClass} {iconClass} onclick={() => onreply(message)} />
        {:else if action === "forward"}
          <IconButton icon="arrow-bend-up-right" label={strings.forward.forward} isRound class={buttonClass} {iconClass} onclick={() => onforward(message)} />
        {:else if action === "copy-text"}
          <IconButton icon="copy" label={strings.messages.copyText} isRound class={buttonClass} {iconClass} onclick={() => oncopy(message.content)} />
        {:else if action === "delete"}
          <IconButton
            icon="trash"
            label={strings.common.delete}
            isRound
            class={[buttonClass, "hover:text-(--mw-component-action-bar-icon-danger-hover)"].join(" ")}
            {iconClass}
            onclick={(event) => ondelete(message, event.shiftKey)}
          />
        {:else if action === "more"}
          <IconButton
            bind:element={moreButton}
            icon="dots-three"
            label={strings.messages.more}
            aria-haspopup="menu"
            aria-expanded={isMenuOpen}
            isRound
            class={buttonClass}
            {iconClass}
            onpointerdown={menuToggle.notePress}
            onclick={(event) => {
              const button = event.currentTarget;
              if (menuToggle.shouldOpenOnClick()) {
                onopenmenu(message, menuLines, { kind: "anchor", bounds: button.getBoundingClientRect(), align: "end" }, button);
              }
            }}
          />
        {/if}
      {/each}
    </div>

  {/if}
</li>

<style>
  /* The hover bar (owner's mockup A, 2026-12-08): one raised pill on its dark lip that springs up
     into place as it appears; the quick reactions' discs rise onto a small lip under the pointer. */
  .hover-bar {
    box-shadow:
      0 var(--mw-component-action-bar-pill-lip-height) 0 0 var(--mw-component-action-bar-pill-lip),
      var(--mw-component-action-bar-shadow);
    animation: hover-bar-in var(--mw-component-action-bar-enter-duration) var(--mw-settle-spring);
  }
  .hover-bar-reach {
    position: absolute;
    inset-inline-start: calc(var(--mw-component-action-bar-reach-start-share) * 100%);
    inset-inline-end: 0;
    bottom: 100%;
    display: none;
  }
  /* Only with a pointer that hovers: a tap leaves :hover stuck on touch screens. */
  @media (hover: hover) and (pointer: fine) {
    :global(.group:hover) > .hover-bar-reach {
      display: block;
    }
  }
  @keyframes hover-bar-in {
    from {
      opacity: 0;
      transform: translateY(var(--mw-component-action-bar-enter-offset));
    }
  }
  .quick-reaction {
    background-color: var(--mw-component-action-bar-quick-reaction-background);
    transition-property: background-color, transform, box-shadow;
    transition-duration: var(--mw-motion-duration-fast), calc(2 * var(--mw-component-button-lift-spring-response)),
      calc(2 * var(--mw-component-button-lift-spring-response));
    transition-timing-function: var(--mw-motion-easing-standard), var(--mw-button-spring), var(--mw-button-spring);
  }
  .quick-reaction[aria-pressed="true"] {
    background-color: var(--mw-component-action-bar-quick-reaction-background-given);
  }
  .quick-reaction:hover {
    background-color: var(--mw-component-action-bar-quick-reaction-background-hover);
    transform: translateY(calc(-1 * var(--mw-component-action-bar-quick-reaction-lift)));
    box-shadow: 0 var(--mw-component-action-bar-quick-reaction-lift) 0 0 var(--mw-component-action-bar-pill-lip);
  }
  .quick-reaction:active {
    transform: none;
    box-shadow: none;
  }
  .hover-bar-rule {
    flex: none;
    width: var(--mw-component-action-bar-separator-dot-size);
    height: var(--mw-component-action-bar-separator-height);
    margin-inline: var(--mw-component-action-bar-separator-margin);
    background: radial-gradient(
        circle,
        var(--mw-component-action-bar-separator-dot) calc(var(--mw-component-action-bar-separator-dot-size) / 2),
        transparent calc(var(--mw-component-action-bar-separator-dot-size) / 2 + 0.5px)
      )
      50% 0 / var(--mw-component-action-bar-separator-dot-size) var(--mw-component-action-bar-separator-spacing) repeat-y;
  }
  @media (prefers-reduced-motion: reduce) {
    .hover-bar {
      animation: none;
    }
    .quick-reaction:hover {
      transform: none;
      box-shadow: none;
    }
  }

  .reply-reference::before {
    content: "";
    position: absolute;
    /* From the centre of the author's avatar in the gutter, up and over to the original. */
    left: calc(
      var(--mw-component-message-avatar-inset) + var(--mw-component-message-avatar-size) / 2 -
        var(--mw-component-message-gutter) - var(--mw-component-message-reply-spine-width) / 2
    );
    top: calc(var(--mw-component-message-reply-height) / 2);
    width: calc(
      var(--mw-component-message-gutter) - var(--mw-component-message-avatar-inset) -
        var(--mw-component-message-avatar-size) / 2 - var(--mw-space-xs) + var(--mw-component-message-reply-spine-width)
    );
    height: calc(
      var(--mw-component-message-reply-height) / 2 + var(--mw-space-2xs) + var(--mw-component-message-reply-spine-width) / 2
    );
    border-top: var(--mw-component-message-reply-spine-width) solid var(--mw-component-message-reply-spine-color);
    border-left: var(--mw-component-message-reply-spine-width) solid var(--mw-component-message-reply-spine-color);
    border-top-left-radius: var(--mw-component-message-reply-spine-radius);
  }
</style>
