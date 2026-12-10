<script lang="ts">
  import { tick } from "svelte";

  import { strings } from "../i18n";
  import { ENGLISH_SLASH_COMMANDS } from "../i18n/english-slash-commands";
  import { ApiError } from "../lib/api";
  import { type MellowClient, describeError } from "../lib/client.svelte";
  import {
    type CustomEmoji,
    type Message,
    type PublicUser,
    type Role,
    type Snowflake,
    MAXIMUM_MESSAGE_LENGTH,
  } from "../lib/protocol";
  import { canCompressVideosHere, compressVideoInWorker } from "../lib/video-compression-protocol";
  import AttachmentTray, { type AttachmentTrayItem } from "./AttachmentTray.svelte";
  import { autosize } from "./autosize.svelte";
  import Avatar from "./Avatar.svelte";
  import Button from "./Button.svelte";
  import { type ComposerDrafts, type CompressVideo, compressThenUpload } from "./composer-drafts.svelte";
  import {
    type EmojiSuggestion,
    type EmojiSuggestionQuery,
    composerTextOf,
    emojiSuggestionQuery,
    replaceInDraft,
    suggestEmoji,
    withEmojiNamesAsMarkup,
  } from "./custom-emoji";
  import { hopButtons } from "./composer-hop";
  import {
    type BubbleSize,
    barRadiusAtProgress,
    bubbleAtProgress,
    composerOutlinePath,
    fitsOnOneLine,
    springStep,
  } from "./composer-outline";
  import ComposerRoundButton from "./ComposerRoundButton.svelte";
  import ComposerSuggestions from "./ComposerSuggestions.svelte";
  import CustomEmojiImage from "./CustomEmojiImage.svelte";
  import { displayName, humanFileSize, MAXIMUM_TYPING_NAMES_LISTED, type TypingPerson, typingSegments } from "./format";
  import Icon, { type IconName } from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import { typingSound } from "../lib/interface-sounds";
  import { prefersReducedMotion } from "../lib/motion.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import { composerMentionChips, mentionChipDeletedByKey } from "./composer-mention-chips";
  import {
    EVERYONE_MENTION_WORD,
    type MentionSuggestionQuery,
    memoizedMentionablePeople,
    mentionSuggestionQuery,
    suggestMentions,
  } from "./mentions";
  import { type RoleMentionSuggestion, suggestRoleMentions, withRoleNamesAsMarkup } from "./role-mentions";
  import { NO_ROLE_COLOR, roleColorHex } from "./server-access";
  import { MESSAGE_LENGTH_COUNTER_THRESHOLD, messageCharactersLeft } from "./message-length";
  import { filesToAttachFromPaste } from "./pasted-files";
  import { createPopoverToggle } from "./popover-toggle";
  import { noteEmojiUsed } from "./recent-emoji.svelte";
  import {
    type DialogSlashCommandId,
    type NamedSlashCommand,
    type SlashCommandQuery,
    type TextEdit,
    applySlashCommand,
    differingRange,
    formattingMarksForShortcut,
    namedSlashCommands,
    slashCommandQuery,
    suggestSlashCommands,
    toggleInlineMarks,
  } from "./slash-commands";
  import { durationTokenInMilliseconds, lengthTokenInPixels, numberTokenValue } from "./tokens";

  // The chat's composer zone (DESIGN.md §5.5, ADR-0022 §4): the notices above it, the typing row,
  // the field with its reply bar and tray, or the sentence that says why it is locked.
  interface Props {
    client: MellowClient;
    /** The open channel's text and tray; ChatPane switches them with the channel. */
    drafts: ComposerDrafts;
    /** Typed as ":name:" and sent as markup (ADR-0028); empty outside a server channel. */
    serverEmojis: readonly CustomEmoji[];
    /** Who "@na" suggests; the writer is left out. */
    mentionCandidates: readonly PublicUser[];
    /** The roles "@na" suggests after people (`rolesWriterMayMention`); empty outside a server channel. */
    mentionableRoles: readonly Role[];
    /** The writer holds `MENTION_EVERYONE` in this channel: "@na" offers @everyone (ADR-0040). */
    canMentionEveryone: boolean;
    currentUserId: Snowflake | null;
    label: string;
    canSendMessages: boolean;
    canAttachFiles: boolean;
    /** The other person of a conversation locked by a block (ADR-0025). */
    blockedRecipient: PublicUser | null;
    /** The people typing here, in the order they started. */
    typing: readonly TypingPerson[];
    /** Information rather than a failure (a search result too far back): quiet, not red. */
    notice: string;
    /** Shared with the chat's own actions: the last failure, said above the composer. */
    actionError: string;
    replyingTo: Message | null;
    isEmojiPickerOpen: boolean;
    /** The instance has GIFs (ADR-0042): the GIF button shows beside the emoji one. */
    canChooseGifs: boolean;
    /** The writer holds "Create polls" here (ADR-0043): the "/" menu offers the poll. */
    canCreatePolls: boolean;
    /** And "Create checklists and progress bars" (ADR-0047): the menu offers both. */
    canCreateChecklists: boolean;
    /** And "Manage roles" in a server's text channel (ADR-0069): the menu offers the role menu. */
    canCreateRoleMenus: boolean;
    /** And "Manage messages" with the history (ADR-0068): the menu offers "/clear". */
    canPurgeMessages: boolean;
    isGifPickerOpen: boolean;
    /** Escape marks the channel as read while the unread bar shows. */
    hasUnreadBar: boolean;
    maximumHeight: () => number;
    onopenemojipicker: (anchor: HTMLElement) => void;
    onopengifpicker: (anchor: HTMLElement) => void;
    /** A "/" command that opens a dialog was chosen. */
    onopendialog: (command: DialogSlashCommandId) => void;
    onmarkasread: () => void;
    oneditlastmessage: () => void;
    onsent: () => void;
  }

  let {
    client,
    drafts,
    serverEmojis,
    mentionCandidates,
    mentionableRoles,
    canMentionEveryone,
    currentUserId,
    label,
    canSendMessages,
    canAttachFiles,
    blockedRecipient,
    typing,
    notice,
    actionError = $bindable(),
    replyingTo = $bindable(),
    isEmojiPickerOpen,
    canChooseGifs,
    canCreatePolls,
    canCreateChecklists,
    canCreateRoleMenus,
    canPurgeMessages,
    isGifPickerOpen,
    hasUnreadBar,
    maximumHeight,
    onopenemojipicker,
    onopengifpicker,
    onopendialog,
    onmarkasread,
    oneditlastmessage,
    onsent,
  }: Props = $props();

  /** The instance links at most this many files to one message (ADR-0020). */
  const MAXIMUM_ATTACHMENTS_PER_MESSAGE = 10;
  const TOO_MANY_ATTACHMENTS_SENTENCE = strings.chat.tooManyAttachments(MAXIMUM_ATTACHMENTS_PER_MESSAGE);
  const UPLOADS_RUNNING_SENTENCE = strings.chat.uploadsRunning;
  let field = $state<HTMLTextAreaElement | null>(null);
  let emojiButton = $state<HTMLButtonElement | null>(null);
  const emojiPickerToggle = createPopoverToggle(() => isEmojiPickerOpen);
  const gifPickerToggle = createPopoverToggle(() => isGifPickerOpen);
  let fileInput = $state<HTMLInputElement | null>(null);
  let uploadAnnouncement = $state("");
  let isUnblocking = $state(false);

  const isUploading = $derived(
    drafts.trayItems.some((item) => item.status === "uploading" || item.status === "compressing"),
  );
  /** Asked once: the browser has WebCodecs encoding and Workers (ADR-0046); the limit is checked on the result. */
  const compressVideo: CompressVideo | null = canCompressVideosHere()
    ? (file, onprogress, signal) => compressVideoInWorker(file, client.maximumAttachmentBytes, onprogress, signal)
    : null;
  const uploadedAttachments = $derived(
    drafts.trayItems.flatMap((item) => (item.status === "uploaded" && item.attachment ? [item.attachment] : [])),
  );
  // The people the draft mentions, drawn as chips under the field (owner's mockup, 2026-12-08).
  const mentionablePeopleOf = memoizedMentionablePeople();
  const draftMentionChips = $derived(composerMentionChips(drafts.text, mentionablePeopleOf(mentionCandidates)));
  /** The draft cut at its chips, for the layer under the field. */
  const draftWithChips = $derived.by(() => {
    const pieces: ({ kind: "text"; text: string } | { kind: "chip"; name: string; user: PublicUser })[] = [];
    let copiedUpTo = 0;
    for (const chip of draftMentionChips) {
      pieces.push({ kind: "text", text: drafts.text.slice(copiedUpTo, chip.start) });
      pieces.push({ kind: "chip", name: drafts.text.slice(chip.start + 1, chip.end), user: chip.user });
      copiedUpTo = chip.end;
    }
    pieces.push({ kind: "text", text: drafts.text.slice(copiedUpTo) });
    return pieces;
  });
  let chipLayer = $state<HTMLElement | null>(null);

  /** The chips' layer scrolls with the field. */
  function followFieldScroll() {
    if (chipLayer && field) {
      chipLayer.scrollTop = field.scrollTop;
    }
  }

  $effect(() => {
    void draftWithChips;
    void tick().then(followFieldScroll);
  });

  // Usernames: a role named like someone stays that person's mention.
  const peopleNames = $derived(new Set(mentionCandidates.map((person) => person.username.toLowerCase())));
  /** The text as sent: ":name:" and a picked role's "@Name" become their markup (ADR-0028, ADR-0040). */
  function textAsSent(text: string): string {
    return withRoleNamesAsMarkup(withEmojiNamesAsMarkup(text, serverEmojis), mentionableRoles, peopleNames);
  }
  // Counted as sent: a typed ":name:" or "@Role" goes out as its longer markup.
  const charactersLeft = $derived(messageCharactersLeft(textAsSent(drafts.text)));

  // The ":na", "@na" and "/" suggestions (DESIGN.md §5.5): follow the caret; Esc hides them until
  // the word changes. A word is one or the other: ":", "@" and "/" each open their own.
  type SuggestionQuery =
    | (EmojiSuggestionQuery & { kind: "emoji" })
    | (MentionSuggestionQuery & { kind: "mention" })
    | (SlashCommandQuery & { kind: "command" });
  type ComposerSuggestion =
    | EmojiSuggestion
    | { kind: "person"; person: PublicUser }
    | RoleMentionSuggestion
    | { kind: "command"; named: NamedSlashCommand };
  // English names find the commands in any language: "/bold" works in French too.
  const NAMED_SLASH_COMMANDS = namedSlashCommands(strings.chat.slashCommands, ENGLISH_SLASH_COMMANDS);
  const offeredSlashCommands = $derived(
    NAMED_SLASH_COMMANDS.filter(({ command }) =>
      command.id === "poll"
        ? canCreatePolls
        : command.id === "checklist" || command.id === "progressBar"
          ? canCreateChecklists
          : command.id === "roleMenu"
            ? canCreateRoleMenus
            : command.id === "clear"
              ? canPurgeMessages
              : true,
    ),
  );
  let suggestionQuery = $state<SuggestionQuery | null>(null);
  let dismissedSuggestionStart = $state<number | null>(null);
  let activeSuggestionIndex = $state(0);
  const suggestions: readonly ComposerSuggestion[] = $derived.by(() => {
    if (!suggestionQuery || suggestionQuery.start === dismissedSuggestionStart) {
      return [];
    }
    if (suggestionQuery.kind === "command") {
      return suggestSlashCommands(suggestionQuery.query, offeredSlashCommands).map(
        (named): ComposerSuggestion => ({ kind: "command", named }),
      );
    }
    return suggestionQuery.kind === "emoji"
      ? suggestEmoji(suggestionQuery.query, serverEmojis)
      : [
          ...suggestMentions(suggestionQuery.query, mentionCandidates, currentUserId ?? "").map(
            (person): ComposerSuggestion => ({ kind: "person", person }),
          ),
          // After the people, as on Discord (ADR-0040).
          ...suggestRoleMentions(suggestionQuery.query, mentionableRoles, canMentionEveryone),
        ];
  });
  // Within the list as it is now: a gateway update can shorten it under the arrows.
  const activeSuggestion = $derived(Math.min(activeSuggestionIndex, Math.max(suggestions.length - 1, 0)));
  const suggestionsId = $props.id();
  const isTooLong = $derived(charactersLeft < 0);
  // The instance would refuse it: say why at the first try, until the text fits again.
  let hasTriedSendingTooLong = $state(false);
  const canSend = $derived((drafts.text.trim() !== "" || uploadedAttachments.length > 0) && !isUploading && !isTooLong);
  // The send button pops in once there is something to send (owner's mockup, 2026-12-07).
  const hasSomethingToSend = $derived(drafts.text.trim() !== "" || drafts.trayItems.length > 0);

  // From two lines on, the buttons hop into a bubble the bar grows on its top edge, and the text
  // takes the bar's whole width (DESIGN.md §5.5, owner's mockups of 2026-12-08).
  let pill = $state<HTMLElement | null>(null);
  let row = $state<HTMLElement | null>(null);
  let pillWidth = $state(0);
  let pillHeight = $state(0);
  let isMultiline = $state(false);
  /** The bubble's spring: 0 gone, 1 grown, past 1 in its bounce. */
  let bubbleProgress = $state(0);
  /** Measured while the bubble is out, kept while it melts back. */
  let bubbleSize = $state<BubbleSize | null>(null);
  /** Each button's place from the bubble's end, so the toolbar lays itself out in CSS. */
  const toolSlots = $derived.by(() => {
    const tools = [
      canAttachFiles ? "attach" : null,
      canChooseGifs ? "gif" : null,
      "emoji",
      hasSomethingToSend ? "send" : null,
    ].filter((tool) => tool !== null);
    return new Map(tools.map((tool, index) => [tool, tools.length - 1 - index]));
  });
  /** Lengths the outline needs in pixels, read again when the composer resizes (font size). */
  function readOutlineLengths() {
    return {
      radius: lengthTokenInPixels("component-composer-radius"),
      multilineRadius: lengthTokenInPixels("component-composer-radius-multiline"),
      typingHeight: lengthTokenInPixels("component-composer-typing-height"),
      roomGap: lengthTokenInPixels("space-xs"),
    };
  }
  let outlineLengths = $state(readOutlineLengths());
  const barRadius = $derived(barRadiusAtProgress(outlineLengths.radius, outlineLengths.multilineRadius, bubbleProgress));
  const shownBubble = $derived(bubbleSize ? bubbleAtProgress(bubbleSize, bubbleProgress) : null);
  const outlinePath = $derived(composerOutlinePath(pillWidth, pillHeight, barRadius, shownBubble));
  /** The composer zone keeps the bubble's rise free above the bar, so the messages make room. */
  const bubbleReservedHeight = $derived(
    bubbleSize
      ? Math.max(
          0,
          bubbleSize.rise * Math.min(Math.max(bubbleProgress, 0), 1) - outlineLengths.typingHeight,
        )
      : 0,
  );
  /** The typing row's text wraps before the bubble. */
  const bubbleRoom = $derived(
    bubbleSize && bubbleProgress > 0 ? pillWidth - (bubbleSize.end - bubbleSize.width) + outlineLengths.roomGap : 0,
  );

  function toolElements(): HTMLElement[] {
    return pill ? Array.from(pill.querySelectorAll<HTMLElement>("[data-composer-tool]")) : [];
  }

  let measuringContext: CanvasRenderingContext2D | null = null;

  /** The width `text` takes on one line in the field's font. */
  function textWidthInField(text: string, textarea: HTMLTextAreaElement): number {
    measuringContext ??= document.createElement("canvas").getContext("2d");
    if (!measuringContext) {
      // No canvas (a test's document): the field's own wrapping says it.
      return textarea.scrollHeight > textarea.clientHeight ? Number.POSITIVE_INFINITY : 0;
    }
    const style = getComputedStyle(textarea);
    measuringContext.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    measuringContext.letterSpacing = style.letterSpacing;
    return measuringContext.measureText(text).width;
  }

  /**
   * The field's text width on the one-line layout, whichever layout shows: with the bubble out the
   * field is wider by the buttons it gave up. Deciding from it alone leaves no width at which the
   * layouts would flip back and forth.
   */
  function singleLineTextWidth(textarea: HTMLTextAreaElement): number {
    const style = getComputedStyle(textarea);
    const textBox = textarea.clientWidth - Number.parseFloat(style.paddingLeft) - Number.parseFloat(style.paddingRight);
    if (!isMultiline || !row) {
      return textBox;
    }
    const gap = Number.parseFloat(getComputedStyle(row).columnGap) || 0;
    return textBox - toolElements().reduce((room, tool) => room + tool.offsetWidth + gap, 0);
  }

  function measureBubble() {
    const tools = toolElements();
    if (!pill || tools.length === 0) {
      return;
    }
    const padding = lengthTokenInPixels("component-composer-bubble-padding");
    const start = Math.min(...tools.map((tool) => tool.offsetLeft)) - padding;
    const end = Math.max(...tools.map((tool) => tool.offsetLeft + tool.offsetWidth)) + padding;
    const rise = padding - Math.min(...tools.map((tool) => tool.offsetTop));
    bubbleSize = {
      end,
      width: end - start,
      rise,
      fillet: lengthTokenInPixels("component-composer-bubble-fillet"),
      topRadius: (rise + lengthTokenInPixels("component-composer-bubble-overlap")) / 2,
      startShare: numberTokenValue("component-composer-bubble-start-share"),
    };
  }

  let springFrame = 0;
  let springVelocity = 0;
  let springTarget = 0;
  let springTime = 0;
  /** Under this distance and speed the bubble's spring is at rest. */
  const SPRING_REST = 0.001;

  function springBubbleTo(target: number) {
    springTarget = target;
    if (springFrame === 0) {
      springTime = performance.now();
      springFrame = requestAnimationFrame(stepBubble);
    }
  }

  function stepBubble(now: number) {
    // A frame held back (a hidden tab) must not throw the spring.
    const elapsedSeconds = Math.min((now - springTime) / 1_000, 0.05);
    springTime = now;
    if (prefersReducedMotion.current) {
      // No bounce: a short straight change, as the buttons' fade.
      const step = elapsedSeconds / (durationTokenInMilliseconds("component-composer-hop-reduced-duration") / 1_000);
      bubbleProgress += Math.sign(springTarget - bubbleProgress) * Math.min(step, Math.abs(springTarget - bubbleProgress));
      springVelocity = 0;
    } else {
      const next = springStep(
        bubbleProgress,
        springVelocity,
        springTarget,
        durationTokenInMilliseconds("component-composer-bubble-spring-response") / 1_000,
        numberTokenValue("component-composer-bubble-spring-damping"),
        elapsedSeconds,
      );
      bubbleProgress = next.position;
      springVelocity = next.velocity;
    }
    if (Math.abs(springTarget - bubbleProgress) < SPRING_REST && Math.abs(springVelocity) < SPRING_REST) {
      bubbleProgress = springTarget;
      springVelocity = 0;
      springFrame = 0;
      return;
    }
    springFrame = requestAnimationFrame(stepBubble);
  }

  async function switchLines(toMultiline: boolean) {
    const before = new Map(toolElements().map((tool) => [tool, tool.getBoundingClientRect()]));
    for (const tool of before.keys()) {
      for (const animation of tool.getAnimations()) {
        animation.cancel();
      }
    }
    isMultiline = toMultiline;
    await tick();
    if (toMultiline) {
      measureBubble();
    }
    springBubbleTo(toMultiline ? 1 : 0);
    hopButtons(toolElements(), before, toMultiline, prefersReducedMotion.current);
  }

  let lineDecisionFrame = 0;
  /** Decided a frame after the text or the width changes, once the field has laid itself out. */
  function scheduleLineDecision() {
    if (lineDecisionFrame !== 0) {
      return;
    }
    lineDecisionFrame = requestAnimationFrame(() => {
      lineDecisionFrame = 0;
      const textarea = field;
      const wantsMultiline =
        textarea !== null && canSendMessages && !fitsOnOneLine(drafts.text, textWidthInField(drafts.text, textarea), singleLineTextWidth(textarea));
      if (wantsMultiline !== isMultiline) {
        void switchLines(wantsMultiline);
      } else if (isMultiline) {
        measureBubble();
      }
    });
  }

  $effect(() => {
    void drafts.text;
    void canSendMessages;
    void toolSlots;
    scheduleLineDecision();
  });

  $effect(() => {
    if (!pill) {
      return;
    }
    const observer = new ResizeObserver(() => {
      outlineLengths = readOutlineLengths();
      pillWidth = pill?.offsetWidth ?? 0;
      pillHeight = pill?.offsetHeight ?? 0;
      scheduleLineDecision();
    });
    observer.observe(pill);
    return () => observer.disconnect();
  });

  $effect(() => () => {
    cancelAnimationFrame(springFrame);
    cancelAnimationFrame(lineDecisionFrame);
  });

  /** A read-only channel has no field to focus. */
  export function focus() {
    field?.focus();
  }

  /** Writes `text` and a space at the caret, as the emoji picker does. */
  export function insert(text: string): Promise<void> {
    return insertAt(text, null);
  }

  /**
   * Sends a GIF picked in the picker as its own message (ADR-0042), through the outbox like any
   * other; the text being written stays in the field, and a reply in progress goes with the GIF.
   */
  export function sendGif(url: string) {
    void client.sendMessage(url, replyingTo?.id ?? null);
    replyingTo = null;
    onsent();
  }

  /** Each file uploads at once to the open channel and waits in the tray for Send (DESIGN.md §5.5). */
  export function attachFiles(files: readonly File[]) {
    if (!canAttachFiles || files.length === 0) {
      return;
    }
    const room = Math.max(MAXIMUM_ATTACHMENTS_PER_MESSAGE - drafts.trayItems.length, 0);
    if (files.length > room) {
      actionError = TOO_MANY_ATTACHMENTS_SENTENCE;
    }
    const attached = files.slice(0, room);
    if (attached.length > 0) {
      playInterfaceSound("attach");
    }
    for (const file of attached) {
      void compressThenUpload(drafts.attach(file), compressVideo, upload);
    }
  }

  async function unblockRecipient(recipient: PublicUser) {
    isUnblocking = true;
    actionError = "";
    try {
      await client.removeRelationship(recipient.id);
      await tick();
      focus();
    } catch (error) {
      actionError = describeError(error, strings.friends.unblockFailed(displayName(recipient)));
    } finally {
      isUnblocking = false;
    }
  }

  function send() {
    if (isUploading) {
      actionError = UPLOADS_RUNNING_SENTENCE;
      return;
    }
    if (isTooLong) {
      hasTriedSendingTooLong = true;
      return;
    }
    if (!canSend) {
      return;
    }
    hasTriedSendingTooLong = false;
    playInterfaceSound("send");
    void client.sendMessage(
      textAsSent(drafts.text.trim()),
      replyingTo?.id ?? null,
      $state.snapshot(uploadedAttachments),
    );
    suggestionQuery = null;
    drafts.text = "";
    replyingTo = null;
    drafts.clearTray();
    if (actionError === UPLOADS_RUNNING_SENTENCE || actionError === TOO_MANY_ATTACHMENTS_SENTENCE) {
      actionError = "";
    }
    onsent();
  }

  async function upload(item: AttachmentTrayItem) {
    try {
      item.attachment = await client.uploadAttachment(item.channelId, item.file, item.uploadAbort.signal);
      item.status = "uploaded";
      announceUpload(item, strings.chat.uploaded(item.file.name));
    } catch (error) {
      item.status = "failed";
      item.error = uploadErrorSentence(item.file, error);
      announceUpload(item, item.error);
    }
  }

  /** Only for files still in the open channel's tray: removed ones and other channels' stay quiet. */
  function announceUpload(item: AttachmentTrayItem, sentence: string) {
    if (drafts.trayItems.includes(item)) {
      uploadAnnouncement = sentence;
    }
  }

  function uploadErrorSentence(file: File, error: unknown): string {
    // Refused by the client before upload (`Ready.maximum_attachment_bytes`) or by an older instance;
    // the sentence names the size and the instance (DESIGN.md §8).
    if (error instanceof ApiError && error.code === "FILE_TOO_LARGE") {
      return strings.chat.fileTooLarge(file.name, humanFileSize(file.size), window.location.host);
    }
    return describeError(error, strings.chat.uploadFailed(file.name));
  }

  function retryUpload(item: AttachmentTrayItem) {
    drafts.restartUpload(item);
    void upload(item);
  }

  function removeTrayItem(key: number) {
    drafts.removeTrayItem(key);
    // The Remove button is gone with its item.
    focus();
  }

  function handlePaste(event: ClipboardEvent) {
    const files = filesToAttachFromPaste(
      Array.from(event.clipboardData?.files ?? []),
      event.clipboardData?.getData("text/plain") ?? "",
    );
    if (files.length === 0 || !canAttachFiles) {
      return;
    }
    event.preventDefault();
    attachFiles(files);
  }

  /** Reads the word before the caret again; called on typing, clicks and caret moves. */
  function refreshSuggestions() {
    const caret = field?.selectionStart ?? null;
    const isCaretCollapsed = caret !== null && caret === field?.selectionEnd;
    // The field's own value: the draft may not have followed this input event yet.
    const text = field?.value ?? drafts.text;
    const emojiQuery = isCaretCollapsed ? emojiSuggestionQuery(text, caret) : null;
    const mentionQuery = isCaretCollapsed && !emojiQuery ? mentionSuggestionQuery(text, caret) : null;
    const commandQuery = isCaretCollapsed && !emojiQuery && !mentionQuery ? slashCommandQuery(text, caret) : null;
    const query: SuggestionQuery | null = emojiQuery
      ? { ...emojiQuery, kind: "emoji" }
      : mentionQuery
        ? { ...mentionQuery, kind: "mention" }
        : commandQuery
          ? { ...commandQuery, kind: "command" }
          : null;
    if (
      query?.start !== suggestionQuery?.start ||
      query?.query !== suggestionQuery?.query ||
      query?.kind !== suggestionQuery?.kind
    ) {
      activeSuggestionIndex = 0;
    }
    if (query?.start !== dismissedSuggestionStart) {
      dismissedSuggestionStart = null;
    }
    suggestionQuery = query;
  }

  /** Writes `text` and a space at the caret, or in place of the word being completed. */
  async function insertAt(text: string, range: { start: number; end: number } | null) {
    const start = range?.start ?? field?.selectionStart ?? drafts.text.length;
    const end = range?.end ?? field?.selectionEnd ?? drafts.text.length;
    const result = replaceInDraft(drafts.text, start, end, text);
    drafts.text = result.text;
    suggestionQuery = null;
    await tick();
    field?.focus();
    field?.setSelectionRange(result.caret, result.caret);
  }

  /**
   * Writes `edit` into the field as typing would, so Ctrl+Z gives the text back: assigning the
   * value would wipe the browser's undo history. `execCommand` is deprecated but still the only
   * way to edit a text field undoably; where it does nothing, the text is set directly.
   */
  async function writeEdit(edit: TextEdit) {
    suggestionQuery = null;
    const currentField = field;
    if (!currentField) {
      drafts.text = edit.text;
      return;
    }
    const change = differingRange(currentField.value, edit.text);
    currentField.focus();
    currentField.setSelectionRange(change.start, change.end);
    if (change.inserted === "") {
      document.execCommand("delete");
    } else {
      document.execCommand("insertText", false, change.inserted);
    }
    if (currentField.value !== edit.text) {
      drafts.text = edit.text;
      await tick();
    }
    currentField.setSelectionRange(edit.selectionStart, edit.selectionEnd);
    // The input event read the caret before it was placed.
    suggestionQuery = null;
  }

  function chooseSuggestion(suggestion: ComposerSuggestion) {
    if (suggestion.kind === "command") {
      if (suggestionQuery && field) {
        void writeEdit(applySlashCommand(field.value, suggestionQuery, suggestion.named.command, strings.chat.linkTextPlaceholder));
      }
      const { id } = suggestion.named.command;
      if (id === "poll" || id === "checklist" || id === "progressBar" || id === "roleMenu" || id === "clear") {
        onopendialog(id);
      }
      return;
    }
    if (suggestion.kind === "person") {
      // The unique name (ADR-0048), spaces included: the longest name written after "@" mentions.
      void insertAt(`@${suggestion.person.username}`, suggestionQuery);
      return;
    }
    if (suggestion.kind === "everyone") {
      void insertAt(`@${EVERYONE_MENTION_WORD}`, suggestionQuery);
      return;
    }
    if (suggestion.kind === "role") {
      // Shown as "@Name" while writing, sent as `<@&id>` (`textAsSent`).
      void insertAt(`@${suggestion.role.name}`, suggestionQuery);
      return;
    }
    if (suggestion.kind === "unicode") {
      noteEmojiUsed(suggestion.emoji);
    }
    void insertAt(composerTextOf(suggestion.emoji), suggestionQuery);
  }

  /** Formatting first, then the commands (a text or a dialog): a dotted rule between them. */
  function startsCommandGroup(previous: ComposerSuggestion | undefined, suggestion: ComposerSuggestion): boolean {
    const isCommand = (row: ComposerSuggestion | undefined) =>
      row?.kind === "command" && (row.named.command.effect.kind === "text" || row.named.command.effect.kind === "dialog");
    return previous?.kind === "command" && !isCommand(previous) && isCommand(suggestion);
  }

  function suggestionKey(suggestion: ComposerSuggestion): string {
    switch (suggestion.kind) {
      case "person":
        return `person-${suggestion.person.id}`;
      case "everyone":
        return "everyone";
      case "role":
        return `role-${suggestion.role.id}`;
      case "custom":
        return `custom-${suggestion.emoji.id}`;
      case "unicode":
        return suggestion.emoji;
      case "command":
        return `command-${suggestion.named.command.id}`;
    }
  }

  /** Moves the highlight to `index` with a soft tick; the row already highlighted stays silent. */
  function highlightSuggestion(index: number): void {
    if (index !== activeSuggestion) {
      playInterfaceSound("navigate");
    }
    activeSuggestionIndex = index;
  }

  /** Arrows, Enter and Tab work the suggestions while they show; true when the key was theirs. */
  function handleSuggestionKeydown(event: KeyboardEvent): boolean {
    if (suggestions.length === 0) {
      return false;
    }
    const last = suggestions.length - 1;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      highlightSuggestion(
        event.key === "ArrowDown"
          ? activeSuggestion >= last ? 0 : activeSuggestion + 1
          : activeSuggestion <= 0 ? last : activeSuggestion - 1,
      );
    } else if ((event.key === "Enter" && !event.shiftKey) || (event.key === "Tab" && !event.shiftKey)) {
      const chosen = suggestions[activeSuggestion];
      if (chosen) {
        chooseSuggestion(chosen);
      }
    } else if (event.key === "Escape") {
      dismissedSuggestionStart = suggestionQuery?.start ?? null;
    } else {
      return false;
    }
    event.preventDefault();
    return true;
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.isComposing || handleSuggestionKeydown(event)) {
      return;
    }
    if (field && !event.ctrlKey && !event.altKey && !event.metaKey) {
      // A chip goes in one keystroke, as it came in one choice.
      const chip = mentionChipDeletedByKey(draftMentionChips, event.key, field.selectionStart, field.selectionEnd);
      if (chip) {
        event.preventDefault();
        void writeEdit({
          text: field.value.slice(0, chip.start) + field.value.slice(chip.end),
          selectionStart: chip.start,
          selectionEnd: chip.start,
        });
        return;
      }
    }
    if (event.key.toLowerCase() === "e" && (event.ctrlKey || event.metaKey) && !event.altKey && emojiButton) {
      // Discord's shortcut for the emoji picker (DESIGN.md §5.5).
      event.preventDefault();
      onopenemojipicker(emojiButton);
      return;
    }
    const marks = formattingMarksForShortcut(event);
    // Ctrl+U without a selection stays the member list's (Shell), as on Discord.
    if (marks && field && !(marks === "__" && field.selectionStart === field.selectionEnd)) {
      event.preventDefault();
      void writeEdit(toggleInlineMarks(field.value, field.selectionStart, field.selectionEnd, marks));
      return;
    }
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      send();
    } else if (event.key === "Escape" && replyingTo) {
      event.preventDefault();
      replyingTo = null;
    } else if (event.key === "Escape" && hasUnreadBar) {
      event.preventDefault();
      onmarkasread();
    } else if (event.key === "ArrowUp" && drafts.text === "" && canSendMessages) {
      event.preventDefault();
      oneditlastmessage();
    }
  }
</script>

<!-- A round plate holding an icon; apricot on its lip on the active row. -->
{#snippet iconPlate(icon: IconName, isActive: boolean)}
  <span
    aria-hidden="true"
    class={[
      "grid size-(--mw-component-composer-suggestions-plate-size) shrink-0 place-items-center rounded-full transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard)",
      isActive
        ? "bg-(--mw-component-composer-suggestions-plate-background-active) text-(--mw-component-composer-suggestions-plate-icon-active) shadow-[0_var(--mw-component-composer-suggestions-plate-lip-height)_0_var(--mw-component-composer-suggestions-plate-lip-active)]"
        : "bg-(--mw-component-composer-suggestions-plate-background) text-(--mw-component-composer-suggestions-plate-icon)",
    ]}
  >
    <Icon name={icon} class="size-(--mw-component-composer-suggestions-icon-size)" />
  </span>
{/snippet}

{#snippet suggestionRow(suggestion: ComposerSuggestion, isActive: boolean)}
  {#if suggestion.kind === "command"}
    {@render iconPlate(suggestion.named.command.icon, isActive)}
    <span class="max-w-1/2 shrink-0 type-menu-item break-words text-(--mw-component-composer-suggestions-row-name-text)"
      >{suggestion.named.name}</span
    >
    <span class="min-w-0 flex-1 break-words text-(--mw-component-composer-suggestions-row-description-text)"
      >{suggestion.named.description}</span
    >
    <!-- What the command writes, as a key to press: the menu teaches the Markdown. -->
    {#if suggestion.named.command.markup}
      <kbd
        class="grid h-(--mw-component-composer-suggestions-key-height) min-w-(--mw-component-composer-suggestions-key-min-width) shrink-0 place-items-center rounded-(--mw-component-composer-suggestions-key-radius) bg-(--mw-component-composer-suggestions-key-background) px-(--mw-component-composer-suggestions-key-padding-inline) type-code whitespace-nowrap text-(--mw-component-composer-suggestions-key-text) shadow-[0_var(--mw-component-composer-suggestions-key-lip-height)_0_var(--mw-component-composer-suggestions-key-lip)]"
        >{suggestion.named.command.markup}</kbd
      >
    {/if}
  {:else if suggestion.kind === "person"}
    <Avatar user={suggestion.person} sizeToken="--mw-component-composer-suggestions-avatar-size" />
    <span class="min-w-0 flex-1 break-words">{displayName(suggestion.person)}</span>
  {:else if suggestion.kind === "everyone"}
    {@render iconPlate("users", isActive)}
    <span class="min-w-0 break-words">@{EVERYONE_MENTION_WORD}</span>
    <span class="min-w-0 flex-1 break-words text-(--mw-component-composer-suggestions-row-description-text)"
      >{strings.chat.everyoneMentionHint}</span
    >
  {:else if suggestion.kind === "role"}
    <span aria-hidden="true" class="grid size-(--mw-component-composer-suggestions-avatar-size) shrink-0 place-items-center">
      <span
        class={[
          "size-(--mw-component-roles-row-dot-size) rounded-full",
          suggestion.role.color === NO_ROLE_COLOR && "bg-(--mw-component-roles-neutral-color)",
        ]}
        style:background-color={suggestion.role.color === NO_ROLE_COLOR ? undefined : roleColorHex(suggestion.role.color)}
      ></span>
    </span>
    <span class="min-w-0 break-words">@{suggestion.role.name}</span>
    <span class="min-w-0 flex-1 break-words text-(--mw-component-composer-suggestions-row-description-text)"
      >{strings.chat.roleMentionHint}</span
    >
  {:else}
    <span
      aria-hidden="true"
      class="grid size-(--mw-component-emoji-picker-emoji-size) shrink-0 place-items-center text-(length:--mw-component-emoji-picker-emoji-size) leading-none"
    >
      {#if suggestion.kind === "custom"}
        <CustomEmojiImage emoji={suggestion.emoji} class="size-(--mw-component-emoji-picker-emoji-size)" isDecorative />
      {:else}
        {suggestion.emoji}
      {/if}
    </span>
    <span class="min-w-0 flex-1 break-words">{suggestion.kind === "custom" ? `:${suggestion.emoji.name}:` : suggestion.name}</span>
    {#if suggestion.kind === "unicode"}
      <!-- The built-in emoji itself, for screen readers that only read the word. -->
      <span class="sr-only">{suggestion.emoji}</span>
    {/if}
  {/if}
{/snippet}

<div role="status" class="contents">
  {#if notice}
    <p class="px-(--mw-component-composer-margin-inline) py-(--mw-component-composer-error-padding-block) type-body text-text-secondary">
      {notice}
    </p>
  {/if}
</div>
<div role="alert" class="contents">
  {#if actionError}
    <p class="px-(--mw-component-composer-margin-inline) py-(--mw-component-composer-error-padding-block) type-body text-(--mw-component-composer-error-text)">
      {actionError}
    </p>
  {/if}
  {#if isTooLong && hasTriedSendingTooLong}
    <p class="px-(--mw-component-composer-margin-inline) py-(--mw-component-composer-error-padding-block) type-body text-(--mw-component-composer-error-text)">
      {strings.chat.messageTooLong(MAXIMUM_MESSAGE_LENGTH)}
    </p>
  {/if}
</div>

<!-- The composer zone (ADR-0022 §4): the typing row above, then the composer, whose base row is
     as tall as the user card and as far from the bottom; it grows upward. -->
<!-- Clicks go through its empty parts and the typing row to the "viewing older messages" bar,
     which rests on the composer from under them (MessageList). -->
<div
  class="pointer-events-none relative shrink-0 px-(--mw-component-composer-margin-inline) pb-(--mw-size-dock-margin) [&>*:not([data-typing-row])]:pointer-events-auto"
  style:padding-top={bubbleReservedHeight > 0 ? `${bubbleReservedHeight}px` : undefined}
>
  {#if canSendMessages && suggestionQuery && suggestions.length > 0}
    <div class="absolute inset-x-(--mw-component-composer-margin-inline) top-0">
      <ComposerSuggestions
        id={suggestionsId}
        title={suggestionQuery.kind === "emoji"
          ? strings.chat.emojiSuggestionsTitle(suggestionQuery.query)
          : suggestionQuery.kind === "command"
            ? strings.chat.slashCommandSuggestionsTitle(suggestionQuery.query)
            : strings.chat.mentionSuggestionsTitle(suggestionQuery.query)}
        isWide={suggestionQuery.kind === "command"}
        startsGroup={(suggestion, index) => index > 0 && startsCommandGroup(suggestions[index - 1], suggestion)}
        {suggestions}
        keyOf={suggestionKey}
        activeIndex={activeSuggestion}
        row={suggestionRow}
        onchoose={chooseSuggestion}
        onhover={highlightSuggestion}
      />
    </div>
  {/if}
  <p class="sr-only" aria-live="polite">
    {suggestions.length === 0
      ? ""
      : suggestionQuery?.kind === "mention"
        ? strings.chat.mentionSuggestionsCount(suggestions.length)
        : suggestionQuery?.kind === "command"
          ? strings.chat.slashCommandSuggestionsCount(suggestions.length)
          : strings.chat.emojiSuggestionsCount(suggestions.length)}
  </p>
  <!-- Who is typing (owner's mockup 9A, 2026-12-08): their faces stacked, the sentence that wraps
       and is never cut, then the hopping dots. The row keeps two lines' height, so the messages
       never move. -->
  <div
    aria-hidden="true"
    data-typing-row
    class="flex min-h-(--mw-component-composer-typing-height) min-w-0 items-center gap-(--mw-component-composer-typing-gap) ps-xs type-typing text-(--mw-component-composer-typing-text)"
    style:padding-inline-end={bubbleRoom > 0 ? `${bubbleRoom}px` : undefined}
  >
    {#if typing.length > 0}
      {@const moreCount = typing.length - MAXIMUM_TYPING_NAMES_LISTED}
      <span class="flex shrink-0">
        {#each typing.slice(0, MAXIMUM_TYPING_NAMES_LISTED) as person (person.face.id)}
          <span class="typing-face">
            <Avatar user={person.face} sizeToken="--mw-component-composer-typing-avatar-size" />
          </span>
        {/each}
        {#if moreCount > 0}
          <span
            class="typing-face grid h-(--mw-component-composer-typing-avatar-size) min-w-(--mw-component-composer-typing-avatar-size) place-items-center bg-(--mw-component-composer-typing-more-background) px-(--mw-component-composer-typing-more-padding-inline) type-category font-bold text-(--mw-component-composer-typing-more-text) tabular-nums"
            >{strings.typing.moreFaces(moreCount)}</span
          >
        {/if}
      </span>
      <span class="min-w-0 break-words"
        >{#each typingSegments(typing.map((person) => person.name)) as segment, index (index)}{#if segment.isName}<b
              class="font-bold text-(--mw-component-composer-typing-name-text)">{segment.text}</b
            >{:else}{segment.text}{/if}{/each}</span
      >
      <span
        class="typing-dots inline-flex shrink-0 gap-(--mw-component-composer-typing-dot-gap) rounded-full bg-(--mw-component-composer-typing-dots-background) px-(--mw-component-composer-typing-dots-padding-inline) py-(--mw-component-composer-typing-dots-padding-block)"
      >
        <i></i><i></i><i></i>
      </span>
    {/if}
  </div>
  <!-- A pill on its lip; while the field has focus, an apricot ring and a soft halo (owner's
       mockup, 2026-12-07), which is also its focus indicator. Drawn as one outline with the bubble
       its buttons hop into from two lines on (owner's mockups, 2026-12-08). -->
  <div
    bind:this={pill}
    data-popover-edge
    data-multiline={isMultiline || undefined}
    class="composer-pill relative isolate"
    style:--composer-radius-now="{barRadius}px"
  >
    <svg class="composer-outline pointer-events-none absolute inset-0 -z-1 size-full overflow-visible" aria-hidden="true">
      <path class="outline-halo" d={outlinePath} />
      <path class="outline-lip" d={outlinePath} />
      <path class="outline-ring" d={outlinePath} />
      <path class="outline-fill" d={outlinePath} />
    </svg>
    {#if replyingTo && canSendMessages}
      <!-- Its own corners now the pill no longer clips; one surface with the bar under the bubble. -->
      <div
        class={[
          "reply-bar flex min-h-(--mw-component-composer-reply-bar-min-height) items-center gap-xs rounded-t-(--composer-radius-now) ps-(--mw-component-composer-reply-bar-padding-inline) pe-2xs type-body text-(--mw-component-composer-reply-bar-text)",
          !isMultiline && "bg-(--mw-component-composer-reply-bar-background)",
        ]}
      >
        <p class="min-w-0 flex-1 truncate">
          {strings.chat.replyingTo} <span class="font-semibold text-(--mw-component-composer-reply-bar-author-text)"
            >{displayName(replyingTo.author)}</span
          >
        </p>
        <IconButton
          icon="x-circle"
          label={strings.chat.cancelReply}
          class="size-(--mw-component-composer-reply-bar-button-size) text-(--mw-component-composer-reply-bar-icon) hover:bg-(--mw-component-composer-reply-bar-button-background-hover) hover:text-(--mw-component-composer-icon-hover)"
          iconClass="size-(--mw-component-composer-reply-bar-icon-size)"
          onclick={() => {
            replyingTo = null;
            focus();
          }}
        />
      </div>
    {/if}
    {#if canSendMessages && drafts.trayItems.length > 0}
      <AttachmentTray
        items={drafts.trayItems}
        onremove={removeTrayItem}
        onretry={retryUpload}
        onsendoriginal={(item) => item.compressionAbort.abort()}
      />
    {/if}
    <div bind:this={row} class="composer-row flex items-start gap-2xs px-(--composer-button-inset)">
      {#if canSendMessages}
        {#if canAttachFiles}
          <ComposerRoundButton
            icon="plus"
            label={strings.chat.attachFiles}
            variant="primary"
            isQuiet={isMultiline}
            isAccentInk
            data-composer-tool
            style="--composer-tool-slot: {toolSlots.get('attach')}; --composer-tool-rule: 1"
            onclick={() => fileInput?.click()}
          />
          {#if isMultiline}
            <!-- Between attach and the rest of the toolbar. -->
            <span
              class="composer-toolbar-rule"
              style="--composer-tool-slot: {toolSlots.get('attach')}"
              style:opacity={Math.min(Math.max(bubbleProgress, 0), 1)}
              aria-hidden="true"
            ></span>
          {/if}
          <!-- Opened by the attach button only; the button is the control people reach. -->
          <input
            bind:this={fileInput}
            type="file"
            multiple
            hidden
            tabindex="-1"
            aria-hidden="true"
            onchange={(event) => {
              attachFiles(Array.from(event.currentTarget.files ?? []));
              // Choosing the same file again must fire change again.
              event.currentTarget.value = "";
            }}
          />
        {/if}
        <!-- The placeholder stays on one line: Chrome draws its ellipsis from the field's own
             text-overflow (typed text wraps, so it never shows there). -->
        <!-- The emoji suggestions are owned as a textbox's list, without role="combobox" (nor
             aria-expanded, which needs it): ARIA's combobox is a single-line field, and screen
             readers would stop announcing a multi-line text box where Shift+Enter adds lines. -->
        <!-- The chips are drawn under the field, which keeps "@name" as typed and draws its own text
             clear over them: the caret, the selection and the wrapping stay the field's. -->
        <div class="relative flex min-w-0 flex-1">
        {#if draftMentionChips.length > 0}
          <div
            bind:this={chipLayer}
            aria-hidden="true"
            class="composer-chip-layer pointer-events-none absolute inset-0 overflow-y-auto px-2xs py-[calc((var(--mw-size-dock-height)_-_var(--mw-type-message-font-size)_*_var(--mw-type-message-line-height))/2)] type-message break-words whitespace-pre-wrap text-(--mw-component-composer-text)"
          >{#each draftWithChips as piece, index (index)}{#if piece.kind === "text"}{piece.text}{:else}<span class="composer-chip"
                ><span class="composer-chip-at">@<span class="composer-chip-face"
                    ><Avatar user={piece.user} sizeToken="--composer-chip-face-size" /></span
                  ></span
                >{piece.name}</span
              >{/if}{/each}{"​"}</div>
        {/if}
        <textarea
          bind:this={field}
          bind:value={drafts.text}
          rows="1"
          aria-label={label}
          aria-describedby={[
            replyingTo && "composer-reply-hint",
            charactersLeft <= MESSAGE_LENGTH_COUNTER_THRESHOLD && "composer-characters-left",
          ]
            .filter(Boolean)
            .join(" ") || undefined}
          placeholder={label}
          class:has-mention-chips={draftMentionChips.length > 0}
          onscroll={followFieldScroll}
          class="relative min-h-(--mw-size-dock-height) min-w-0 flex-1 resize-none bg-transparent px-2xs py-[calc((var(--mw-size-dock-height)_-_var(--mw-type-message-font-size)_*_var(--mw-type-message-line-height))/2)] type-message text-(--mw-component-composer-text) text-ellipsis outline-none placeholder:truncate placeholder:text-(--mw-component-composer-placeholder)"
          aria-autocomplete="list"
          aria-controls={suggestions.length > 0 ? `${suggestionsId}-listbox` : undefined}
          aria-activedescendant={suggestions.length > 0 ? `${suggestionsId}-option-${activeSuggestion}` : undefined}
          onkeydown={handleKeydown}
          onkeyup={(event) => {
            if (event.key.startsWith("Arrow") || event.key === "Home" || event.key === "End") {
              refreshSuggestions();
            }
          }}
          onclick={refreshSuggestions}
          onblur={() => (suggestionQuery = null)}
          onpaste={handlePaste}
          oninput={(event) => {
            playInterfaceSound(typingSound(event instanceof InputEvent ? event.inputType : ""));
            client.noteTyping();
            refreshSuggestions();
          }}
          {@attach autosize(() => drafts.text, maximumHeight)}
        ></textarea>
        </div>
        {#if charactersLeft <= MESSAGE_LENGTH_COUNTER_THRESHOLD}
          <!-- Discord's counter: only near the limit, the number alone on screen. -->
          <span
            id="composer-characters-left"
            class={[
              "flex min-h-(--mw-size-dock-height) shrink-0 items-center px-2xs type-message-subtext tabular-nums",
              isTooLong ? "text-(--mw-component-composer-error-text)" : "text-(--mw-component-composer-placeholder)",
            ]}
          >
            <span aria-hidden="true">{charactersLeft}</span>
            <span class="sr-only">{strings.chat.messageCharactersLeft(charactersLeft)}</span>
          </span>
        {/if}
        {#if replyingTo}
          <span id="composer-reply-hint" class="sr-only">
            {strings.chat.replyHint(displayName(replyingTo.author))}
          </span>
        {/if}
        <!-- Before the emoji, as on Discord. -->
        {#if canChooseGifs}
          <ComposerRoundButton
            icon="gif"
            label={strings.gifs.chooseGif}
            variant={isGifPickerOpen ? "primary" : "secondary"}
            isQuiet={isMultiline}
            isOpen={isGifPickerOpen}
            data-composer-tool
            style="--composer-tool-slot: {toolSlots.get('gif')}"
            aria-haspopup="dialog"
            aria-expanded={isGifPickerOpen}
            onpointerdown={gifPickerToggle.notePress}
            onclick={(event) => {
              if (gifPickerToggle.shouldOpenOnClick()) {
                onopengifpicker(event.currentTarget);
              }
            }}
          />
        {/if}
        <!-- Apricot while its picker is open. -->
        <ComposerRoundButton
          bind:element={emojiButton}
          icon="smiley"
          label={strings.chat.chooseEmoji}
          variant={isEmojiPickerOpen ? "primary" : "secondary"}
          isQuiet={isMultiline}
          isOpen={isEmojiPickerOpen}
          data-composer-tool
          style="--composer-tool-slot: {toolSlots.get('emoji')}"
          aria-haspopup="dialog"
          aria-expanded={isEmojiPickerOpen}
          aria-keyshortcuts="Control+E"
          onpointerdown={emojiPickerToggle.notePress}
          onclick={(event) => {
            if (emojiPickerToggle.shouldOpenOnClick()) {
              onopenemojipicker(event.currentTarget);
            }
          }}
        />
        <!-- Pops in once there is something to send; Enter still sends. -->
        {#if hasSomethingToSend}
          <ComposerRoundButton
            icon="paper-plane-right"
            label={strings.chat.sendMessage}
            variant="primary"
            isDimmed={!canSend}
            data-composer-tool
            style="--composer-tool-slot: {toolSlots.get('send')}"
            class="composer-send"
            onclick={send}
          />
        {/if}
      {:else}
        {#if blockedRecipient}
          {@const recipient = blockedRecipient}
          <div class="flex min-h-(--mw-size-dock-height) flex-1 flex-wrap items-center justify-between gap-x-sm gap-y-2xs px-xs py-2xs">
            <p class="type-message text-(--mw-component-composer-locked-text)">
              {strings.chat.youBlocked(displayName(recipient))}
            </p>
            <Button isDisabled={isUnblocking} onclick={() => void unblockRecipient(recipient)}
              >{strings.friends.unblock}</Button
            >
          </div>
        {:else}
          <p class="flex min-h-(--mw-size-dock-height) items-center px-xs type-message text-(--mw-component-composer-locked-text)">
            {strings.chat.cannotSend}
          </p>
        {/if}
      {/if}
    </div>
  </div>
</div>
<p class="sr-only" aria-live="polite">{uploadAnnouncement}</p>

<style>
  /* Registered so the face's size is worked out in pixels on the chip, where 1em is the field's. */
  @property --composer-chip-face-size {
    syntax: "<length>";
    inherits: true;
    initial-value: 0px;
  }

  /* The field draws its text clear over the chips' layer, which draws it again, chips included. */
  .has-mention-chips {
    color: transparent;
    caret-color: var(--mw-component-composer-text);
  }

  /* Selected text stays clear too: the wash shows the layer's words through it. */
  .has-mention-chips::selection {
    background: var(--mw-component-message-selection-background);
    color: transparent;
  }

  .composer-chip-layer {
    scrollbar-color: transparent transparent;
  }

  /* A chip may not take more room than "@name": it reaches into the spaces around it with padding
     its negative margins give back, and its face covers the "@". The field's inline box is the
     chip's height (the font's ascent and descent at the field's size). */
  .composer-chip {
    --composer-chip-face-size: calc(var(--mw-component-mention-chip-composer-face-share) * 1em);
    margin-inline: calc(-1em * var(--mw-component-mention-chip-composer-padding-start-share))
      calc(-1em * var(--mw-component-mention-chip-composer-padding-end-share));
    border-radius: var(--mw-component-mention-chip-radius);
    background: var(--mw-component-mention-chip-background);
    padding-inline: calc(1em * var(--mw-component-mention-chip-composer-padding-start-share))
      calc(1em * var(--mw-component-mention-chip-composer-padding-end-share));
    color: var(--mw-component-mention-chip-text);
    -webkit-text-stroke: var(--mw-component-mention-chip-composer-weight-stroke) currentColor;
    box-decoration-break: clone;
  }

  .composer-chip-at {
    position: relative;
    color: transparent;
    -webkit-text-stroke: 0 transparent;
  }

  .composer-chip-face {
    position: absolute;
    top: 50%;
    right: calc(1em * var(--mw-component-mention-chip-composer-face-gap-share));
    display: grid;
    width: var(--composer-chip-face-size);
    height: var(--composer-chip-face-size);
    translate: 0 -50%;
    line-height: 1;
    -webkit-text-stroke: 0 transparent;
  }

  /* Each face slides under the one before it, parted by a ring of the conversation's colour. */
  .typing-face {
    display: flex;
    border-radius: var(--mw-radius-full);
    box-shadow: 0 0 0 var(--mw-component-composer-typing-avatar-ring-width) var(--mw-component-composer-typing-avatar-ring);
  }
  .typing-face + .typing-face {
    margin-inline-start: calc(-1 * var(--mw-component-composer-typing-avatar-overlap));
  }

  /* Loops only while someone types; under reduced motion the dots hold still (ADR-0022 §3). */
  .typing-dots i {
    width: var(--mw-component-composer-typing-dot-size);
    height: var(--mw-component-composer-typing-dot-size);
    border-radius: var(--mw-radius-full);
    background: var(--mw-component-composer-typing-dot-color);
    animation: mw-typing-dot var(--mw-component-composer-typing-dot-duration) ease-in-out infinite;
  }
  .typing-dots i:nth-child(2) {
    animation-delay: var(--mw-component-composer-typing-dot-stagger);
  }
  .typing-dots i:nth-child(3) {
    animation-delay: calc(2 * var(--mw-component-composer-typing-dot-stagger));
  }
  .reply-bar {
    animation: mw-fade-in var(--mw-motion-duration-fast) var(--mw-motion-easing-standard) both;
  }
  /* The round buttons, lip included, sit centred on the base row with this inset above and below,
     which is also the row's inset at its ends: one line of text is centred with them, and with
     more lines they stay on the first one, as Discord's do (owner, 2026-12-08). */
  .composer-row {
    --composer-button-inset: calc(
      (var(--mw-size-dock-height) - var(--mw-component-composer-button-size) - var(--mw-component-button-lip-height)) / 2
    );
  }
  @media (pointer: coarse) {
    .composer-row {
      --composer-button-inset: calc(
        (var(--mw-size-dock-height) - var(--mw-size-hit-web-min) - var(--mw-component-button-lip-height)) / 2
      );
    }
  }
  /* The outline under the content: the halo and the ring as strokes whose inner half the fill
     covers, the lip as the outline again one lip lower. The ring goes over the lip, unbroken along
     the bottom too, and the lip then sits below the ring (owner, 2026-12-08). */
  .outline-fill {
    fill: var(--mw-component-composer-background);
  }
  .outline-lip {
    fill: var(--mw-component-composer-lip);
    translate: 0 var(--mw-component-composer-lip-height);
    transition: translate var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .composer-pill:has(textarea:focus) .outline-lip {
    translate: 0 calc(var(--mw-component-composer-lip-height) + var(--mw-component-composer-focus-ring-width));
  }
  .outline-ring,
  .outline-halo {
    fill: none;
    opacity: 0;
    transition: opacity var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .outline-ring {
    stroke: var(--mw-component-composer-focus-ring);
    stroke-width: calc(2 * var(--mw-component-composer-focus-ring-width));
  }
  .outline-halo {
    stroke: var(--mw-component-composer-focus-halo);
    stroke-width: calc(2 * (var(--mw-component-composer-focus-ring-width) + var(--mw-component-composer-focus-halo-width)));
  }
  .composer-pill:has(textarea:focus) :is(.outline-ring, .outline-halo) {
    opacity: 1;
  }
  /* With the bubble out, the buttons leave the row for a toolbar along its top, laid out from its
     end: each knows its place from there (`--composer-tool-slot`), attach also the rule's room. */
  .composer-pill {
    --composer-tool-size: var(--mw-component-composer-button-size);
    --composer-tool-step: calc(var(--composer-tool-size) + var(--mw-space-2xs));
    --composer-toolbar-end: calc(var(--mw-component-composer-bubble-inset) + var(--mw-component-composer-bubble-padding));
    --composer-toolbar-top: calc(
      var(--mw-component-composer-bubble-overlap) - var(--mw-component-composer-bubble-padding) -
        var(--composer-tool-size) - var(--mw-component-button-lip-height)
    );
    --composer-rule-room: calc(
      2 * var(--mw-component-composer-toolbar-separator-margin) + var(--mw-component-composer-toolbar-separator-width) +
        var(--mw-space-2xs)
    );
  }
  @media (pointer: coarse) {
    .composer-pill {
      --composer-tool-size: var(--mw-size-hit-web-min);
    }
  }
  .composer-pill[data-multiline] :global([data-composer-tool]) {
    position: absolute;
    margin: 0;
    top: var(--composer-toolbar-top);
    right: calc(
      var(--composer-toolbar-end) + var(--composer-tool-slot) * var(--composer-tool-step) + var(--composer-tool-rule, 0) *
        var(--composer-rule-room)
    );
  }
  /* The lip goes with the disc as it fades, not before. */
  .composer-pill :global(.mw-icon-button[data-composer-tool]) {
    transition-property: color, background-color, transform, box-shadow;
  }
  .composer-toolbar-rule {
    position: absolute;
    top: calc(var(--composer-toolbar-top) + (var(--composer-tool-size) - var(--mw-component-composer-toolbar-separator-height)) / 2);
    right: calc(
      var(--composer-toolbar-end) + var(--composer-tool-slot) * var(--composer-tool-step) +
        var(--mw-component-composer-toolbar-separator-margin)
    );
    width: var(--mw-component-composer-toolbar-separator-width);
    height: var(--mw-component-composer-toolbar-separator-height);
    background: radial-gradient(
        circle,
        var(--mw-component-composer-toolbar-separator-dot) calc(var(--mw-component-composer-toolbar-separator-width) / 2),
        transparent calc(var(--mw-component-composer-toolbar-separator-width) / 2 + 0.5px)
      )
      50% 0 / var(--mw-component-composer-toolbar-separator-width) var(--mw-component-composer-toolbar-separator-spacing) repeat-y;
  }
  /* The send button pops in on the icon spring; reduced motion zeroes the duration. */
  .composer-pill :global(.composer-send) {
    animation: composer-send-pop calc(2 * var(--mw-component-icon-button-icon-spring-response)) var(--mw-icon-spring) both;
  }
  @keyframes composer-send-pop {
    from {
      scale: var(--mw-component-composer-send-pop-scale);
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .typing-dots i {
      animation: none;
      opacity: var(--mw-component-composer-typing-dot-opacity-still);
    }
  }
</style>
