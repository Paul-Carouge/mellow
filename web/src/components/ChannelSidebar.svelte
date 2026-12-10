<script lang="ts">
  import { untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";

  import { strings } from "../i18n";
  import type { MellowClient } from "../lib/client.svelte";
  import {
    type Channel,
    type DirectMessageChannel,
    type Guild,
    Permission,
    type PublicUser,
    type Snowflake,
    type VoiceState,
    hasPermission,
    iconUrl,
  } from "../lib/protocol";
  import Avatar from "./Avatar.svelte";
  import ConversationList from "./ConversationList.svelte";
  import Button from "./Button.svelte";
  import { channelDragSource } from "./channel-drag";
  import {
    type ChannelDrop,
    type ListedBox,
    categoryDropAt,
    categoryStepIndex,
    channelDropAt,
    channelStepDestination,
  } from "./channel-order";
  import { ChannelReorder } from "./channel-reorder.svelte";
  import { canManageChannel, visibleChannelSections } from "./channel-access";
  import { contextMenuTrigger } from "./context-menu-trigger";
  import {
    type ChannelMenuFacts,
    type MenuItemHandler,
    type ServerMenuAction,
    categoryMenuActions,
    channelMenuActions,
    copyIdentifier,
    groupMenuActions,
    menuEntries,
    serverMenuActions,
    serverMenuFactsOf,
  } from "./context-menus";
  import { nameWithUnreadState, serverInitials } from "./format";
  import { mutedMark, pillRowClasses } from "./SidebarRowParts.svelte";
  import { isTargetMuted, notificationMenuHandler } from "./notification-preferences.svelte";
  import { conversationDisplayName, isGroupConversation } from "./group-conversations";
  import ContextMenu from "./ContextMenu.svelte";
  import GroupConfirmDialog from "./GroupConfirmDialog.svelte";
  import { archiveMenuHandler } from "./conversation-actions";
  import Icon from "./Icon.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import IconButton from "./IconButton.svelte";
  import type { MenuOrigin } from "./menu-placement";
  import LazyComponent from "./LazyComponent.svelte";
  import RenameCategoryDialog from "./RenameCategoryDialog.svelte";
  import PersonContextMenu from "./PersonContextMenu.svelte";
  import { profileTrigger } from "./profile-surfaces.svelte";
  import RenameGroupDialog from "./RenameGroupDialog.svelte";
  import { lengthTokenInPixels } from "./tokens";
  import { prepareChimeSound } from "./chime-sound";
  import { displayName } from "./format";
  import SoundEmoji from "./SoundEmoji.svelte";
  import { liveBadgeOf, type Watcher } from "./screen-share-look";

  export type ServerDialog =
    | "invite-people"
    | "server-settings"
    /** Server settings opened at Soundboard (the soundboard's "Add sounds"). */
    | "server-soundboard"
    | "create-channel"
    | "create-category"
    | "leave-server";

  // The channel list of the navigator card (DESIGN.md §5.3, §5.6, ADR-0022 §1): server header
  // with its menu, then channels by category, or the conversations at Home.
  interface Props {
    client: MellowClient;
    /** Kept by the shell, so collapsing survives the drawer closing. */
    collapsedCategoryIds: SvelteSet<Snowflake>;
    /** The "+" beside "Direct messages" at Home: the "New message" picker (ADR-0026). */
    onnewmessage: () => void;
    /** A dialog about the open server (the header's menu). */
    onopendialog: (dialog: ServerDialog, guildId: Snowflake) => void;
    /** The "+" beside a category: create a channel inside it. */
    oncreatechannelin: (category: Channel) => void;
    /** The gear of a channel row: its settings (Discord's "Edit channel"). */
    oneditchannel: (channel: Channel) => void;
    /** After a channel or conversation was chosen (the narrow layout closes its drawer). */
    onnavigate: () => void;
  }

  let { client, collapsedCategoryIds, onnewmessage, onopendialog, oncreatechannelin, oneditchannel, onnavigate }: Props =
    $props();

  const guild = $derived(client.selectedGuild);
  const user = $derived(client.user);
  const canCreateChannels = $derived(guild ? hasPermission(guild.my_permissions, Permission.MANAGE_CHANNELS) : false);
  // Channel overwrites included: a read-only channel shows a lock (DESIGN.md §5.3).
  function canSendIn(channelId: Snowflake): boolean {
    const permissions = client.myChannelPermissions(channelId);
    return permissions === null || hasPermission(permissions, Permission.SEND_MESSAGES);
  }
  // Without `CONNECT` a voice channel shows a lock, as a read-only text channel does; the instance decides.
  function canConnectTo(channelId: Snowflake): boolean {
    const permissions = client.myChannelPermissions(channelId);
    return permissions === null || hasPermission(permissions, Permission.CONNECT);
  }
  function isInVoiceChannel(channelId: Snowflake): boolean {
    return client.voice.phase !== "idle" && client.voice.channelId === channelId;
  }
  /**
   * A click joins (and asks for the microphone then): voice channels never open a chat. In the
   * channel you are in, it shows the call (ADR-0035), as on Discord.
   */
  function joinVoiceChannel(channelId: Snowflake) {
    if (isInVoiceChannel(channelId)) {
      client.voice.openCallView();
      onnavigate();
      return;
    }
    void prepareChimeSound();
    void client.voice.join(channelId);
  }
  /** The member list's person, or a placeholder while it loads. */
  function voiceParticipant(guildId: Snowflake, state: VoiceState): PublicUser {
    return (
      client.membersByGuild.get(guildId)?.find((member) => member.user.id === state.user_id)?.user ??
      (state.user_id === user?.id && user
        ? user
        : { id: state.user_id, username: state.user_id, display_name: strings.voice.someone })
    );
  }
  // `canShareScreen` is "connected with the video lines", which carry the receive slots too.
  const watcher = $derived<Watcher>({
    // Connecting or reconnecting counts: you are in that channel, its chips need no "join first".
    connectedChannelId: client.voice.phase === "idle" ? null : client.voice.channelId,
    canWatchStreams: client.voice.canShareScreen,
  });
  function canEditChannel(channel: Channel): boolean {
    return visibleChannelSections(channel, client.myChannelPermissions(channel.id)).length > 0;
  }

  // --- Order: a pending move, the drag, the menus' moves (DESIGN.md §5.3) ------------------------

  const reorder = new ChannelReorder(() => client, (sentence) => (announcement = sentence));
  const sections = $derived(reorder.sections);
  const canReorderNow = $derived(canCreateChannels && !reorder.isReordering);

  /** "Move to a category": the category chosen opens, so the moved row is there to take focus back. */
  function moveChannelTo(channel: Channel, categoryId: Snowflake | null): Promise<string | null> {
    if (categoryId !== null) {
      collapsedCategoryIds.delete(categoryId);
    }
    return reorder.moveChannelTo(channel, categoryId);
  }

  let movingChannel = $state<Channel | null>(null);
  /** Plain: read once the dialog and its block are gone (the `{@const}` trap). */
  let movedChannelId: Snowflake | null = null;
  /** The moved row, rebuilt in its new section, takes focus back. */
  function focusMovedChannel() {
    if (movedChannelId !== null) {
      focusListed(movedChannelId);
    }
  }
  /** Delete a channel or a category, or rename a category, from its menu. */
  let channelDialog = $state<{ kind: "delete" | "rename"; channel: Channel } | null>(null);

  function focusListed(id: Snowflake) {
    list?.querySelector<HTMLElement>(`[data-order-id="${id}"] button`)?.focus();
  }

  // The drag: what is carried, where it would land, and the list scrolling under it.
  interface Carried {
    readonly kind: "channel" | "category";
    readonly id: Snowflake;
    readonly name: string;
    readonly mayChangeCategory: boolean;
    readonly isVoice: boolean;
    /** Where the pointer grabbed it, from its top. */
    readonly grabOffset: number;
    readonly left: number;
    readonly width: number;
    readonly height: number;
  }

  let list = $state<HTMLElement | null>(null);
  let carried = $state.raw<Carried | null>(null);
  /** The pointer's height in the list's scrolled content. */
  let carriedY = $state(0);
  let channelDrop = $state.raw<ChannelDrop | null>(null);
  let categoryDrop = $state.raw<{ readonly index: number; readonly y: number } | null>(null);
  const dropLineY = $derived(
    carried?.kind === "channel"
      ? channelDrop?.indicator.kind === "line"
        ? channelDrop.indicator.y
        : null
      : (categoryDrop?.y ?? null),
  );
  const dropCategoryId = $derived(channelDrop?.indicator.kind === "category" ? channelDrop.indicator.id : null);
  let pointerClientY = 0;
  let autoScrollSpeed = 0;
  let autoScrollFrame: number | null = null;

  function contentY(clientY: number): number {
    return list ? clientY - list.getBoundingClientRect().top + list.scrollTop : 0;
  }

  function listedBoxes(): ListedBox[] {
    if (!list) {
      return [];
    }
    const top = list.getBoundingClientRect().top - list.scrollTop;
    return [...list.querySelectorAll<HTMLElement>("[data-order-id]")].map((element) => {
      const bounds = element.getBoundingClientRect();
      return {
        kind: element.dataset.orderKind === "category" ? "category" : "channel",
        id: element.dataset.orderId ?? "",
        top: bounds.top - top,
        bottom: bounds.bottom - top,
      };
    });
  }

  function updateDrop() {
    if (!carried) {
      return;
    }
    carriedY = contentY(pointerClientY);
    if (carried.kind === "channel") {
      channelDrop = channelDropAt(sections, listedBoxes(), carried.id, carriedY, carried.mayChangeCategory);
    } else {
      categoryDrop = categoryDropAt(sections, listedBoxes(), carried.id, carriedY);
    }
  }

  function scrollUnderCarriedRow() {
    autoScrollFrame = null;
    if (!carried || !list || autoScrollSpeed === 0) {
      return;
    }
    const scrolledFrom = list.scrollTop;
    list.scrollTop += autoScrollSpeed;
    // At either end of the list: nothing left to scroll until the pointer moves again.
    if (list.scrollTop === scrolledFrom) {
      return;
    }
    updateDrop();
    autoScrollFrame = requestAnimationFrame(scrollUnderCarriedRow);
  }

  /**
   * Takes only the id, read untracked by the attachment: anything else it read (the channel
   * object, permissions) would recreate the attachment, and so cancel a drag in progress, on any
   * unrelated gateway update. The rest is read when the drag starts.
   */
  function dragHandlers(kind: Carried["kind"], id: Snowflake) {
    return {
      canStart: () => canReorderNow,
      onstart: (_x: number, y: number, source: HTMLElement) => {
        const item = sections
          .flatMap((section) => (section.category ? [section.category, ...section.channels] : section.channels))
          .find((candidate) => candidate.id === id);
        if (!item) {
          return;
        }
        const bounds = source.getBoundingClientRect();
        const listLeft = list?.getBoundingClientRect().left ?? 0;
        rowMenu?.close();
        reorder.error = "";
        carried = {
          kind,
          id: item.id,
          name: item.name,
          mayChangeCategory: kind === "category" || canManageChannel(client.myChannelPermissions(id)),
          isVoice: item.kind === "voice",
          grabOffset: y - bounds.top,
          left: bounds.left - listLeft,
          width: bounds.width,
          height: bounds.height,
        };
      },
      onmove: (_x: number, y: number) => {
        pointerClientY = y;
        updateDrop();
        if (!list) {
          return;
        }
        const bounds = list.getBoundingClientRect();
        const edge = lengthTokenInPixels("component-channel-drag-autoscroll-edge");
        const step = lengthTokenInPixels("component-channel-drag-autoscroll-step");
        const nearness = (distance: number) => Math.min(1, Math.max(0, 1 - distance / edge));
        autoScrollSpeed = step * (nearness(bounds.bottom - y) - nearness(y - bounds.top));
        if (autoScrollSpeed !== 0 && autoScrollFrame === null) {
          autoScrollFrame = requestAnimationFrame(scrollUnderCarriedRow);
        }
      },
      onend: (isDropped: boolean) => void drop(isDropped),
    };
  }

  async function drop(isDropped: boolean) {
    const item = carried;
    const target = channelDrop;
    const categoryTarget = categoryDrop;
    carried = null;
    channelDrop = null;
    categoryDrop = null;
    autoScrollSpeed = 0;
    if (autoScrollFrame !== null) {
      cancelAnimationFrame(autoScrollFrame);
      autoScrollFrame = null;
    }
    if (!isDropped || !item) {
      return;
    }
    if (item.kind === "channel" && target) {
      await reorder.dropChannel(item.id, target.destination);
    } else if (item.kind === "category" && categoryTarget) {
      await reorder.dropCategory(item, categoryTarget.index);
    }
  }

  /** Icons that failed to load show the # glyph instead. */
  const failedIconIds = new SvelteSet<Snowflake>();

  let headerButton = $state<HTMLButtonElement | null>(null);
  let menu = $state<ContextMenu | null>(null);
  let isMenuOpen = $state(false);
  const serverMenuEntries = $derived(
    guild
      ? menuEntries(
          serverMenuActions(serverMenuFactsOf(guild, user?.id, isTargetMuted({ kind: "server", guildId: guild.id })), "header"),
          (action) => serverMenuHandler(action, guild),
        )
      : [],
  );
  const hasServerMenu = $derived(serverMenuEntries.length > 0);

  /** The header's dialogs and the strip's share their names with the menu's actions. */
  function serverMenuHandler(action: ServerMenuAction, server: Guild): MenuItemHandler {
    switch (action) {
      case "copy-server-id":
        return { onselectAndWait: () => copyIdentifier(server.id, strings.contextMenu.serverIdCopied) };
      case "mute":
      case "unmute":
      case "notification-settings":
        return notificationMenuHandler(action, { kind: "server", guildId: server.id }, server.name);
      default:
        return { onselect: () => onopendialog(action, server.id) };
    }
  }

  // The rows' menus: a channel's, a group's, or the person's for a one-to-one conversation.
  let rowMenu = $state<ContextMenu | null>(null);
  let personMenu = $state<PersonContextMenu | null>(null);
  let rowMenuTarget = $state<
    | { kind: "channel"; channel: Channel; invoker: HTMLElement }
    | { kind: "category"; category: Channel; invoker: HTMLElement }
    | { kind: "group"; group: DirectMessageChannel; invoker: HTMLElement }
    | null
  >(null);
  let groupDialog = $state<{ kind: "rename" | "leave" | "delete"; group: DirectMessageChannel; invoker: HTMLElement } | null>(
    null,
  );
  let announcement = $state("");
  // A channel or group that disappears (deleted, hidden, left) while its menu is open closes it.
  $effect(() => {
    const target = rowMenuTarget;
    const isGone =
      target?.kind === "channel" || target?.kind === "category"
        ? client.myChannelPermissions(target.kind === "channel" ? target.channel.id : target.category.id) === null
        : target?.kind === "group" && !client.conversations.some((conversation) => conversation.id === target.group.id);
    if (isGone) {
      rowMenu?.close();
    }
  });
  const rowMenuEntries = $derived.by(() => {
    const target = rowMenuTarget;
    if (target?.kind === "channel") {
      const { channel } = target;
      const notificationTarget = { kind: "channel", guildId: channel.guild_id, channelId: channel.id } as const;
      const voiceAction: ChannelMenuFacts["voice"] = isInVoiceChannel(channel.id) ? "leave" : "join";
      const facts = {
        voice: channel.kind === "voice" ? voiceAction : undefined,
        canEditChannel: canEditChannel(channel),
        isMuted: isTargetMuted(notificationTarget),
        canMoveUp: canReorderNow && channelStepDestination(sections, channel.id, -1) !== null,
        canMoveDown: canReorderNow && channelStepDestination(sections, channel.id, 1) !== null,
        canMoveToCategory:
          canReorderNow &&
          canManageChannel(client.myChannelPermissions(channel.id)) &&
          sections.some((section) => section.category !== null),
        canDelete: canManageChannel(client.myChannelPermissions(channel.id)),
      };
      return menuEntries(channelMenuActions(facts), (action) => {
        switch (action) {
          case "join-voice":
            return { onselect: () => joinVoiceChannel(channel.id) };
          case "leave-voice":
            return { onselect: () => client.voice.leave() };
          case "edit-channel":
            return { onselect: () => oneditchannel(channel) };
          case "move-up":
          case "move-down":
            return { onselectAndWait: () => reorder.moveChannelStep(channel, action === "move-up" ? -1 : 1) };
          case "move-to-category":
            return {
              onselect: () => {
                movingChannel = channel;
                movedChannelId = channel.id;
              },
            };
          case "copy-channel-id":
            return { onselectAndWait: () => copyIdentifier(channel.id, strings.contextMenu.channelIdCopied) };
          case "delete-channel":
            return { onselect: () => (channelDialog = { kind: "delete", channel }) };
          case "mute":
          case "unmute":
          case "notification-settings":
            return notificationMenuHandler(action, notificationTarget, `#${channel.name}`);
        }
      });
    }
    if (target?.kind === "category") {
      const { category } = target;
      const facts = {
        canManage: canManageChannel(client.myChannelPermissions(category.id)),
        canMoveUp: canReorderNow && categoryStepIndex(sections, category.id, -1) !== null,
        canMoveDown: canReorderNow && categoryStepIndex(sections, category.id, 1) !== null,
      };
      return menuEntries(categoryMenuActions(facts), (action) => {
        switch (action) {
          case "rename-category":
            return { onselect: () => (channelDialog = { kind: "rename", channel: category }) };
          case "move-up":
          case "move-down":
            return { onselectAndWait: () => reorder.moveCategoryStep(category, action === "move-up" ? -1 : 1) };
          case "copy-category-id":
            return { onselectAndWait: () => copyIdentifier(category.id, strings.contextMenu.categoryIdCopied) };
          case "delete-category":
            return { onselect: () => (channelDialog = { kind: "delete", channel: category }) };
        }
      });
    }
    if (target?.kind === "group") {
      const { group, invoker } = target;
      const notificationTarget = { kind: "conversation", channelId: group.id } as const;
      const groupMenuFacts = {
        isMuted: isTargetMuted(notificationTarget),
        isArchived: group.is_archived === true,
        isOwner: group.owner_id === user?.id,
      };
      return menuEntries(groupMenuActions(groupMenuFacts), (action) => {
        switch (action) {
          case "archive-conversation":
          case "unarchive-conversation":
            return archiveMenuHandler(client, group);
          case "delete-conversation":
            return { onselect: () => (groupDialog = { kind: "delete", group, invoker }) };
          case "copy-channel-id":
            return { onselectAndWait: () => copyIdentifier(group.id, strings.contextMenu.channelIdCopied) };
          case "mute":
          case "unmute":
          case "notification-settings":
            return notificationMenuHandler(
              action,
              notificationTarget,
              conversationDisplayName(group, user?.id ?? null),
            );
          case "rename-group":
          case "leave-group":
            return {
              onselect: () =>
                (groupDialog = { kind: action === "rename-group" ? "rename" : "leave", group, invoker }),
            };
        }
      });
    }
    return [];
  });

  /** A participant row's click opens their menu under it, as its keyboard does. */
  function openParticipantMenu(person: PublicUser, row: HTMLElement) {
    const bounds = row.getBoundingClientRect();
    personMenu?.openFor(
      person,
      { kind: "anchor", bounds: { top: bounds.top, bottom: bounds.bottom, left: bounds.left, right: bounds.right }, align: "start" },
      row,
      { isInVoice: true },
    );
  }

  function openChannelMenu(channel: Channel, origin: MenuOrigin, invoker: HTMLElement): boolean {
    if (carried) {
      return false;
    }
    rowMenuTarget = { kind: "channel", channel, invoker };
    rowMenu?.open(origin, invoker);
    // A voice channel's menu starts with Join: RNNoise loads now, so joining does not wait for it.
    if (channel.kind === "voice") {
      client.voice.preloadNoiseSuppressor();
    }
    return true;
  }

  function openCategoryMenu(category: Channel, origin: MenuOrigin, invoker: HTMLElement): boolean {
    if (carried) {
      return false;
    }
    rowMenuTarget = { kind: "category", category, invoker };
    rowMenu?.open(origin, invoker);
    return true;
  }

  function openConversationMenu(
    conversation: DirectMessageChannel,
    recipient: PublicUser | undefined,
    origin: MenuOrigin,
    invoker: HTMLElement,
  ): boolean {
    if (!isGroupConversation(conversation)) {
      return recipient
        ? (personMenu?.openFor(recipient, origin, invoker, {
            canOpenConversation: false,
            conversationChannelId: conversation.id,
          }) ?? false)
        : false;
    }
    rowMenuTarget = { kind: "group", group: conversation, invoker };
    rowMenu?.open(origin, invoker);
    return true;
  }

  function openMenu() {
    if (!headerButton) {
      return;
    }
    // Inset by the menu margin on both sides, and that far below the header.
    const bounds = headerButton.getBoundingClientRect();
    const margin = lengthTokenInPixels("component-sidebar-header-menu-margin");
    menu?.open(
      { kind: "anchor", bounds: { top: bounds.top, bottom: bounds.bottom, left: bounds.left + margin, right: bounds.right - margin }, align: "stretch" },
      headerButton,
    );
  }

  function selectChannel(channelId: Snowflake) {
    client.selectChannel(channelId);
    // The shell closes the call and the watched screen on a change; the channel already shown comes back too.
    client.voice.closeCallView();
    client.voice.watchStream(null);
    onnavigate();
  }

  function toggleCategory(categoryId: Snowflake) {
    if (collapsedCategoryIds.has(categoryId)) {
      collapsedCategoryIds.delete(categoryId);
      playInterfaceSound("open");
    } else {
      collapsedCategoryIds.add(categoryId);
      playInterfaceSound("close");
    }
  }
</script>

<div class="flex min-h-0 min-w-0 flex-col">
  <header class={["mt-xs me-xs shrink-0", guild ? "mb-(--mw-component-sidebar-lip-height)" : "h-(--mw-component-sidebar-header-height)"]}>
    {#if guild && hasServerMenu}
      <!-- A card on its lip (owner's validated mockup A, 2026-12-08): pebble icon, name, chevron in a round. -->
      <button
        bind:this={headerButton}
        type="button"
        aria-haspopup="menu"
        aria-expanded={isMenuOpen}
        aria-controls="server-menu"
        class={[
          "server-card w-full text-start transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) hover:bg-(--mw-component-sidebar-header-card-background-hover) focus-visible:focus-ring",
          isMenuOpen && "bg-(--mw-component-sidebar-header-card-background-hover)",
        ]}
        onclick={() => (isMenuOpen ? menu?.close() : openMenu())}
      >
        {@render serverCardContent(guild)}
        <span aria-hidden="true" class="server-card-round">
          <Icon name={isMenuOpen ? "x" : "caret-down"} class="size-(--mw-component-sidebar-header-round-icon-size)" />
        </span>
      </button>
    {:else if guild}
      <div class="server-card">{@render serverCardContent(guild)}</div>
    {:else}
      <!-- Home: Discord's "+" beside "Direct messages" starts a conversation or a group (ADR-0026). -->
      <div class="flex size-full items-center gap-2xs ps-xs">
        <h2 class="min-w-0 flex-1 truncate type-heading-md text-(--mw-component-sidebar-header-text)">
          {strings.sidebar.directMessages}
        </h2>
        <IconButton
          icon="plus"
          label={strings.groups.newMessage}
          aria-haspopup="dialog"
          class="size-(--mw-component-category-height) rounded-xs text-(--mw-component-category-text) hover:text-(--mw-component-category-text-hover)"
          iconClass="size-(--mw-component-category-add-icon-size)"
          onclick={onnewmessage}
        />
      </div>
    {/if}
  </header>

  <ContextMenu
    bind:this={menu}
    bind:isOpen={isMenuOpen}
    id="server-menu"
    label={strings.sidebar.serverMenu}
    entries={serverMenuEntries}
    gapToken="component-sidebar-header-menu-margin"
  />

  <ContextMenu
    bind:this={rowMenu}
    label={rowMenuTarget?.kind === "channel"
      ? strings.contextMenu.actionsFor(
          rowMenuTarget.channel.kind === "voice" ? rowMenuTarget.channel.name : `#${rowMenuTarget.channel.name}`,
        )
      : rowMenuTarget?.kind === "category"
        ? strings.contextMenu.actionsFor(rowMenuTarget.category.name)
        : rowMenuTarget?.kind === "group"
        ? strings.contextMenu.actionsFor(conversationDisplayName(rowMenuTarget.group, user?.id ?? null))
        : strings.sidebar.directMessages}
    entries={rowMenuEntries}
    onclose={() => (rowMenuTarget = null)}
  />
  <PersonContextMenu {client} bind:this={personMenu} onopenedconversation={onnavigate} />
  <p class="sr-only" aria-live="polite">{announcement}</p>
  <!-- A refused move: the old order is back, and this says why until closed or the next move. -->
  <div role="alert" class="contents">
    {#if reorder.error}
      <p class="mt-xs me-(--mw-component-channel-row-margin-inline) flex items-start gap-xs ps-(--mw-component-channel-row-padding-inline) type-body-sm text-text-danger">
        <Icon name="warning-circle" class="size-(--mw-component-channel-row-trailing-icon-size) shrink-0" />
        <span class="min-w-0 flex-1">{reorder.error}</span>
        <IconButton
          icon="x"
      isClose
          label={strings.common.close}
          class="size-(--mw-component-channel-row-settings-button-size) text-(--mw-component-channel-row-settings-icon) hover:text-(--mw-component-channel-row-settings-icon-hover)"
          iconClass="size-(--mw-component-channel-row-settings-icon-size)"
          onclick={() => (reorder.error = "")}
        />
      </p>
    {/if}
  </div>

  <nav
    bind:this={list}
    aria-label={guild ? strings.sidebar.channelsIn(guild.name) : strings.sidebar.directMessages}
    class={[
      "relative min-h-0 flex-1 overflow-y-auto pb-xs [scrollbar-width:thin]",
      carried && "select-none",
    ]}
  >
    <!-- The negative margin lets the unread pills sit in the strip's margin without being clipped. -->
    {#if guild}
      {@render guildChannels(guild)}
    {:else}
      <ConversationList {client} onopenmenu={openConversationMenu} {onnavigate} {onnewmessage} />
    {/if}
  </nav>
</div>

{#snippet serverCardContent(guild: Guild)}
  <span aria-hidden="true" class="server-card-icon mw-pebble-shape">
    {#if guild.icon && !failedIconIds.has(guild.icon.id)}
      {@const iconId = guild.icon.id}
      <img
        src={iconUrl(guild.icon, false)}
        alt=""
        draggable="false"
        class="size-full object-cover select-none"
        onerror={() => failedIconIds.add(iconId)}
      />
    {:else}
      {serverInitials(guild.name)}
    {/if}
  </span>
  <h2 class="min-w-0 flex-1 type-heading-md break-words text-(--mw-component-sidebar-header-text)">{guild.name}</h2>
{/snippet}

<!-- Unread at the pill's end: the mention count in an apricot pip on its lip, or a dot without one.
     The row's name says it; the gear takes its place while it shows. -->
{#snippet unreadPip(mentionCount: number, hasUnread: boolean, isHiddenUnderGear: boolean)}
  {#if mentionCount > 0 || hasUnread}
    <span
      aria-hidden="true"
      class={[
        mentionCount > 0 ? "channel-pip tabular-nums" : "channel-unread-dot",
        isHiddenUnderGear && "group-focus-within/row:invisible group-hover/row:invisible",
      ]}>{mentionCount > 0 ? mentionCount : ""}</span
    >
  {/if}
{/snippet}

{#snippet guildChannels(guild: Guild)}
  {#if sections.every((section) => section.channels.length === 0)}
    <div class="mt-xs me-(--mw-component-channel-row-margin-inline) flex flex-col items-start gap-xs px-(--mw-component-channel-row-padding-inline)">
      {#if canCreateChannels}
        <p class="type-body text-text-muted">{strings.sidebar.noChannelsYet}</p>
        <Button
          variant="primary"
          icon="hash"
          onclick={() => onopendialog("create-channel", guild.id)}>{strings.sidebar.createAChannel}</Button
        >
      {:else}
        <p class="type-body text-text-muted">{strings.sidebar.noVisibleChannelsYet}</p>
      {/if}
    </div>
  {/if}
  {#each sections as section (section.category?.id ?? "uncategorised")}
    {@const category = section.category}
    {@const isCollapsed = category !== null && collapsedCategoryIds.has(category.id)}
    {@const isCarriedCategory = category !== null && carried?.kind === "category" && carried.id === category.id}
    {#if category}
      {@const isDropTarget = dropCategoryId === category.id}
      <!-- Right-click, long press or Shift+F10: the category's menu; a manager drags it from here. -->
      <h3
        data-order-kind="category"
        data-order-id={category.id}
        class={[
          "mt-(--mw-component-category-margin-top) me-(--mw-component-channel-row-margin-inline) flex items-center gap-(--mw-component-category-title-gap) rounded-(--mw-component-channel-row-radius) ps-2xs",
          isDropTarget && "bg-(--mw-component-channel-drag-target-background)",
          isCarriedCategory && "cursor-grabbing opacity-(--mw-component-channel-drag-source-opacity)",
        ]}
        {@attach contextMenuTrigger((origin, invoker) => openCategoryMenu(category, origin, invoker))}
        {@attach canCreateChannels && untrack(() => channelDragSource(dragHandlers("category", category.id)))}
      >
        <button
          type="button"
          aria-expanded={!isCollapsed}
          class={[
            "flex min-h-(--mw-component-category-add-round-size) min-w-0 flex-1 items-center gap-(--mw-component-category-title-gap) rounded-xs text-start type-button transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) hover:text-(--mw-component-category-text-hover) focus-visible:focus-ring-inset pointer-coarse:min-h-(--mw-size-hit-web-min)",
            isDropTarget ? "text-(--mw-component-channel-drag-target-text)" : "text-(--mw-component-category-text)",
          ]}
          onclick={() => toggleCategory(category.id)}
          onkeydown={(event) => {
            if ((event.key === "ArrowLeft" && !isCollapsed) || (event.key === "ArrowRight" && isCollapsed)) {
              event.preventDefault();
              toggleCategory(category.id);
            }
          }}
        >
          <Icon name={isCollapsed ? "caret-right" : "caret-down"} class="size-(--mw-component-category-chevron-size) shrink-0" />
          <span class="min-w-0 break-words">{category.name}</span>
          <!-- The thick dotted rule runs on to the "+" (owner's validated mockup A, 2026-12-08). -->
          <span aria-hidden="true" class="category-rule min-w-(--mw-component-category-rule-spacing) flex-1"></span>
        </button>
        {#if canCreateChannels}
          <IconButton
            icon="plus"
            label={strings.sidebar.createChannelIn(category.name)}
            class="sidebar-round mw-round size-(--mw-component-category-add-round-size)"
            iconClass="size-(--mw-component-category-add-round-icon-size)"
            onclick={() => oncreatechannelin(category)}
          />
        {/if}
      </h3>
    {/if}
    <ul class={[isCarriedCategory && "opacity-(--mw-component-channel-drag-source-opacity)"]}>
      {#each section.channels as channel (channel.id)}
        {#if channel.kind === "voice"}
          {@render voiceChannelRow(guild, channel, isCollapsed)}
        {:else}
        {@const isSelected = channel.id === client.selectedChannelId}
        {@const isChannelMuted = isTargetMuted({ kind: "channel", guildId: guild.id, channelId: channel.id })}
        {@const hasUnread = !isSelected && !isChannelMuted && client.hasUnread(channel.id)}
        {@const mentionCount = isSelected ? 0 : client.mentionCount(channel.id)}
        {@const canSendMessages = canSendIn(channel.id)}
        {@const canEdit = canEditChannel(channel)}
        {@const icon = channel.icon && !failedIconIds.has(channel.icon.id) ? channel.icon : null}
        <!-- Collapsed categories still show the selected and unread channels, as on Discord. -->
        {#if !isCollapsed || isSelected || hasUnread}
          <!-- The gear sits inside the row's menu area: right-click on either opens the channel's menu. -->
          <li
            data-order-kind="channel"
            data-order-id={channel.id}
            class={[
              "group/row relative mt-(--mw-component-channel-row-pill-gap) me-(--mw-component-channel-row-margin-inline)",
              carried?.kind === "channel" &&
                carried.id === channel.id &&
                "cursor-grabbing opacity-(--mw-component-channel-drag-source-opacity)",
            ]}
            {@attach contextMenuTrigger((origin, invoker) => openChannelMenu(channel, origin, invoker))}
            {@attach canCreateChannels && untrack(() => channelDragSource(dragHandlers("channel", channel.id)))}
          >
            <button
              type="button"
              aria-current={isSelected ? "page" : undefined}
              aria-label={nameWithUnreadState(
                [
                  isChannelMuted ? strings.notifications.withMuted(channel.name) : channel.name,
                  !canSendMessages && strings.common.readOnly,
                ]
                  .filter(Boolean)
                  .join(", "),
                hasUnread,
                mentionCount,
              )}
              class={[
                pillRowClasses(isSelected, hasUnread, isChannelMuted),
                // Room for the gear, so a long name never runs under it; a pip already keeps it.
                canEdit &&
                  !hasUnread &&
                  mentionCount === 0 &&
                  "pe-[calc(var(--mw-component-channel-row-settings-button-size)+var(--mw-component-channel-row-pill-padding-end))] pointer-coarse:pe-(--mw-size-hit-web-min)",
              ]}
              onclick={() => selectChannel(channel.id)}
            >
              <span aria-hidden="true" class={["channel-disc", isSelected && "is-selected"]}>
                {#if icon}
                  {@const iconId = icon.id}
                  <!-- Channel icons are always still (DESIGN.md §6.54): a rounded square, since circles are people. -->
                  <img
                    src={iconUrl(icon, false)}
                    alt=""
                    draggable="false"
                    class="size-(--mw-component-channel-row-icon-size) rounded-(--mw-component-channel-row-image-radius) object-cover"
                    onerror={() => failedIconIds.add(iconId)}
                  />
                {:else if canSendMessages}
                  #
                {:else}
                  <Icon name="lock" class="size-(--mw-component-channel-row-disc-glyph-size)" />
                {/if}
              </span>
              <span class="min-w-0 flex-1 break-words">
                {channel.name}
              </span>
              {#if icon && !canSendMessages}
                <!-- The icon took the lock's place: it moves after the name. -->
                <Icon name="lock" class="size-(--mw-component-channel-row-trailing-icon-size) shrink-0" />
              {/if}
              {#if isChannelMuted}{@render mutedMark()}{/if}
              <!-- The gear takes the pip's place while it shows. -->
              {@render unreadPip(mentionCount, hasUnread, canEdit)}
            </button>
            {#if canEdit}
              <!-- Shown on hover, on focus within the row and on the selected row (touch has no hover). -->
              <IconButton
                icon="gear-six"
                label={strings.sidebar.editChannel(channel.name)}
                aria-haspopup="dialog"
                class={[
                  "absolute inset-y-0 end-xs my-auto size-(--mw-component-channel-row-settings-button-size) pointer-coarse:end-0",
                  isSelected
                    ? "visible text-(--mw-component-channel-row-pill-settings-icon-selected) hover:text-(--mw-component-channel-row-pill-settings-icon-selected)"
                    : "invisible text-(--mw-component-channel-row-settings-icon) group-focus-within/row:visible group-hover/row:visible hover:text-(--mw-component-channel-row-settings-icon-hover)",
                ].join(" ")}
                iconClass="size-(--mw-component-channel-row-settings-icon-size)"
                onclick={() => oneditchannel(channel)}
              />
            {/if}
          </li>
        {/if}
        {/if}
      {/each}
    </ul>
  {/each}
  {#if carried}
    {#if dropLineY !== null}
      <!-- Where the carried row lands: apricot, "you, now" (DESIGN.md §5.3). -->
      <div
        aria-hidden="true"
        class="pointer-events-none absolute start-(--mw-component-channel-row-unread-pill-offset) end-(--mw-component-channel-row-margin-inline) z-20 flex -translate-y-1/2 items-center"
        style:top="{dropLineY}px"
      >
        <span
          class="size-(--mw-component-channel-drag-indicator-dot-size) shrink-0 rounded-full border-(length:--mw-component-channel-drag-indicator-height) border-(--mw-component-channel-drag-indicator) bg-(--mw-component-navigator-background)"
        ></span>
        <span class="h-(--mw-component-channel-drag-indicator-height) flex-1 rounded-full bg-(--mw-component-channel-drag-indicator)"></span>
      </div>
    {/if}
    <!-- The carried row, lifted into the floating layer under the pointer. -->
    <div
      aria-hidden="true"
      class="channel-drag-ghost pointer-events-none absolute z-10 flex items-center gap-(--mw-component-channel-row-icon-gap) rounded-(--mw-component-channel-drag-ghost-radius) bg-(--mw-component-channel-drag-ghost-background) px-(--mw-component-channel-row-padding-inline) text-(--mw-component-channel-drag-ghost-text) shadow-high"
      style:top="{carriedY - carried.grabOffset}px"
      style:left="{carried.left}px"
      style:width="{carried.width}px"
      style:height="{carried.height}px"
    >
      {#if carried.kind === "channel"}
        <Icon name={carried.isVoice ? "speaker-high" : "hash"} class="size-(--mw-component-channel-row-icon-size) shrink-0" />
        <span class="min-w-0 truncate type-channel-name">{carried.name}</span>
      {:else}
        <Icon name="caret-down" class="size-(--mw-component-category-chevron-size) shrink-0" />
        <span class="min-w-0 truncate type-category">{carried.name}</span>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet voiceChannelRow(guild: Guild, channel: Channel, isCollapsed: boolean)}
  {@const participants = client.voiceParticipants(channel.id)}
  {@const isHere = isInVoiceChannel(channel.id)}
  {@const canConnect = canConnectTo(channel.id)}
  {@const canEdit = canEditChannel(channel)}
  {@const limit = channel.user_limit ?? null}
  <!-- Collapsed categories still show voice channels with people in them, as on Discord. -->
  {#if !isCollapsed || participants.length > 0 || isHere}
    <li
      data-order-kind="channel"
      data-order-id={channel.id}
      class={[
        "mt-(--mw-component-channel-row-pill-gap) me-(--mw-component-channel-row-margin-inline)",
        carried?.kind === "channel" && carried.id === channel.id && "cursor-grabbing opacity-(--mw-component-channel-drag-source-opacity)",
      ]}
      {@attach canCreateChannels && untrack(() => channelDragSource(dragHandlers("channel", channel.id)))}
    >
      <!-- Right-click, long press or Shift+F10: the channel's menu, with Join or Leave first. -->
      <div class="group/row relative" {@attach contextMenuTrigger((origin, invoker) => openChannelMenu(channel, origin, invoker))}>
        <button
          type="button"
          aria-label={strings.voice.rowLabel(channel.name, participants.length, limit, isHere, canConnect)}
          class={[
            // Where you are reads bright with an apricot disc, without the open pill: that stays for the open text channel.
            pillRowClasses(false, isHere, false),
            canEdit &&
              "pe-[calc(var(--mw-component-channel-row-settings-button-size)+var(--mw-component-channel-row-pill-padding-end))] pointer-coarse:pe-(--mw-size-hit-web-min)",
          ]}
          onclick={() => joinVoiceChannel(channel.id)}
          onpointerenter={() => client.voice.preloadNoiseSuppressor()}
          onpointerdown={() => client.voice.preloadNoiseSuppressor()}
          onfocus={() => client.voice.preloadNoiseSuppressor()}
        >
          <span aria-hidden="true" class={["channel-disc", isHere && "is-here"]}>
            <Icon name={canConnect ? "speaker-high" : "lock"} class="size-(--mw-component-channel-row-disc-glyph-size)" />
          </span>
          <span class="min-w-0 flex-1 break-words">{channel.name}</span>
          {#if limit !== null || participants.length > 0}
            <!-- The head count, said by the row's name; the gear takes its place while it shows. -->
            <span
              aria-hidden="true"
              class={[
                "channel-pip is-count tabular-nums",
                canEdit && "group-focus-within/row:invisible group-hover/row:invisible",
              ]}>{limit === null ? participants.length : `${participants.length}/${limit}`}</span
            >
          {/if}
        </button>
        {#if canEdit}
          <IconButton
            icon="gear-six"
            label={strings.sidebar.editChannel(channel.name)}
            aria-haspopup="dialog"
            class="absolute inset-y-0 end-xs my-auto size-(--mw-component-channel-row-settings-button-size) text-(--mw-component-channel-row-settings-icon) hover:text-(--mw-component-channel-row-settings-icon-hover) invisible group-focus-within/row:visible group-hover/row:visible pointer-coarse:end-0 pointer-coarse:visible"
            iconClass="size-(--mw-component-channel-row-settings-icon-size)"
            onclick={() => oneditchannel(channel)}
          />
        {/if}
      </div>
      {#if participants.length > 0}
        <!-- Tied to their channel by a dotted thread running down from its disc. -->
        <ul aria-label={strings.voice.participantsIn(channel.name)} class="voice-thread">

          {#each participants as state (state.user_id)}
            {@const person = voiceParticipant(guild.id, state)}
            {@const isSpeaking = client.speakingUserIds.has(state.user_id) || (state.user_id === user?.id && client.voice.isSelfSpeaking)}
            {@const isMicrophoneOff = state.self_mute || state.suppressed}
            {@const states = [
              state.self_deaf && strings.voice.soundOff,
              state.self_mute && !state.self_deaf && strings.voice.microphoneOff,
              state.suppressed && strings.voice.cannotSpeak,
              state.user_id !== user?.id && client.voice.personSetting(state.user_id).isLocallyMuted && strings.voice.mutedForYou,
              state.self_stream === true && strings.screenShare.sharesScreen,
              state.self_video === true && strings.camera.cameraOn,
            ].filter((label): label is string => typeof label === "string")}
            {@const isMutedForYou = state.user_id !== user?.id && client.voice.personSetting(state.user_id).isLocallyMuted}
            {@const liveBadge = liveBadgeOf(state, user?.id ?? null, watcher)}
            {@const soundIndicator = client.soundIndicators.get(state.user_id)}
            {@const playedSound = soundIndicator ? guild.sounds?.find((sound) => sound.id === soundIndicator.soundId) : undefined}
            <!-- The wash is the row's, so it spans the person and the live chip beside them. -->
            <li
              class={[
                "flex min-w-0 items-stretch rounded-full transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) hover:bg-(--mw-component-voice-participant-background-hover)",
                isSpeaking && "bg-(--mw-component-voice-participant-background-speaking)",
              ]}
            >
              <!-- A click, right-click, long press or Shift+F10: their menu, with volume and "Mute for me" (stage 16.3). -->
              <button
                type="button"
                aria-haspopup="menu"
                class={[
                  "flex min-h-(--mw-component-voice-participant-row-height) min-w-0 flex-1 items-center gap-(--mw-component-voice-participant-gap) rounded-full ps-(--mw-component-voice-participant-indent) text-start focus-visible:focus-ring-inset pointer-coarse:min-h-(--mw-size-hit-web-min)",
                  liveBadge !== "watch" && !(state.self_video === true && isHere) && "pe-(--mw-component-channel-row-padding-inline)",
                ]}
                onclick={(event) => openParticipantMenu(person, event.currentTarget)}
                {@attach contextMenuTrigger((origin, invoker) => personMenu?.openFor(person, origin, invoker, { isInVoice: true }) ?? false)}
                {@attach profileTrigger(person, { placement: "beside" })}
              >
              <!-- Speaking is shown, never announced (it would drown everything else out). -->
              <span class={["voice-avatar shrink-0 rounded-full", isSpeaking && "is-speaking"]}>
                <Avatar user={person} sizeToken="--mw-component-voice-participant-avatar-size" />
              </span>
              <span
                class={[
                  "min-w-0 flex-1 break-words type-body",
                  isSpeaking ? "text-(--mw-component-voice-participant-name-text-speaking)" : "text-(--mw-component-voice-participant-name-text)",
                ]}
              >
                {displayName(person)}<span class="sr-only">{states.length > 0 ? `, ${states.join(", ")}` : ""}</span>
              </span>
              {#if soundIndicator}
                <!-- The sound they just played, for its length: shown, never announced, like speaking. -->
                {#key soundIndicator}
                  <span title={strings.soundboard.plays(playedSound?.name ?? "")} class="inline-flex animate-[mw-drop-in_var(--mw-motion-duration-fast)_var(--mw-motion-easing-settle)_both]">
                    <SoundEmoji
                      emojiKey={playedSound?.emoji}
                      customEmojis={client.knownCustomEmojis}
                      sizeToken="--mw-component-reaction-emoji-size"
                      glyphClass="text-(--mw-component-voice-participant-name-text-speaking)"
                    />
                  </span>
                {/key}
              {/if}
              {#if isMicrophoneOff && !state.self_deaf}
                <Icon name="microphone-slash" class="size-(--mw-component-voice-participant-state-icon-size) shrink-0 text-(--mw-component-voice-participant-state-icon)" />
              {/if}
              {#if state.self_deaf}
                <Icon name="speaker-slash" class="size-(--mw-component-voice-participant-state-icon-size) shrink-0 text-(--mw-component-voice-participant-state-icon)" />
              {/if}
              {#if isMutedForYou}
                <Icon name="speaker-x" class="size-(--mw-component-voice-participant-state-icon-size) shrink-0 text-(--mw-component-voice-participant-local-mute-icon)" />
              {/if}
              {#if state.self_video === true && !isHere}
                <!-- Shown only outside your call, where you join first; in your call it opens the call view (after this button). -->
                <span title={state.user_id === user?.id ? strings.camera.yourCamera : strings.camera.joinToSee(channel.name)} class="inline-flex">
                  <Icon name="video-camera" class="size-(--mw-component-voice-participant-state-icon-size) shrink-0 text-(--mw-component-voice-participant-state-icon)" />
                </span>
              {/if}
              {#if liveBadge !== null && liveBadge !== "watch"}
                <!-- Shown only: your own share never loops back, and elsewhere you join first. A red
                     lamp in place of the LIVE chip (owner, 2026-12-08); "live" stays in the name. -->
                <span
                  title={liveBadge === "own"
                    ? strings.screenShare.yourShare
                    : liveBadge === "join-to-watch"
                      ? strings.screenShare.joinToWatch(channel.name)
                      : strings.screenShare.cannotWatch}
                  class="live-lamp"><span class="sr-only">, {strings.screenShare.live}</span></span
                >
              {/if}
              </button>
              {#if state.self_video === true && isHere}
                {@const seeLabel = state.user_id === user?.id ? strings.camera.yourCamera : strings.camera.show(displayName(person))}
                <IconButton
                  icon="video-camera"
                  label={seeLabel}
                  class="me-(--mw-component-channel-row-padding-inline) size-(--mw-component-button-height-small) text-(--mw-component-voice-participant-state-icon) focus-visible:focus-ring-inset"
                  iconClass="size-(--mw-component-voice-participant-state-icon-size)"
                  onclick={() => {
                    client.voice.openCallView();
                    onnavigate();
                  }}
                />
              {/if}
              {#if liveBadge === "watch"}
                {@const watchLabel = strings.screenShare.watch(displayName(person))}
                <button
                  type="button"
                  aria-label={watchLabel}
                  title={watchLabel}
                  class="live-watch group/live grid shrink-0 place-items-center rounded-full ps-(--mw-component-voice-participant-gap) pe-(--mw-component-channel-row-padding-inline) focus-visible:focus-ring-inset pointer-coarse:min-w-(--mw-size-hit-web-min)"
                  onclick={() => client.voice.watchStream(state.user_id)}
                >
                  <span aria-hidden="true" class="live-lamp"></span>
                </button>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </li>
  {/if}
{/snippet}

<!-- Rare dialogs load on first use (CLAUDE.md, quality bar: heavy UI loads lazily). -->
{#if channelDialog?.kind === "delete"}
  {@const channel = channelDialog.channel}
  <LazyComponent load={() => import("./DeleteChannelDialog.svelte")} onclose={() => (channelDialog = null)}>
    {#snippet children({ default: DeleteChannelDialog })}
      <DeleteChannelDialog
        {client}
        {channel}
        onclose={() => (channelDialog = null)}
        ondone={(sentence) => (announcement = sentence)}
        fallbackFocus={() => list?.querySelector<HTMLElement>("button")?.focus()}
      />
    {/snippet}
  </LazyComponent>
{:else if channelDialog?.kind === "rename"}
  <RenameCategoryDialog
    {client}
    category={channelDialog.channel}
    onclose={() => (channelDialog = null)}
    ondone={(sentence) => (announcement = sentence)}
  />
{/if}

{#if movingChannel}
  {@const channel = movingChannel}
  <LazyComponent load={() => import("./MoveToCategoryDialog.svelte")} onclose={() => (movingChannel = null)}>
    {#snippet children({ default: MoveToCategoryDialog })}
      <MoveToCategoryDialog
        {channel}
        {sections}
        onmove={(categoryId) => moveChannelTo(channel, categoryId)}
        onclose={() => (movingChannel = null)}
        fallbackFocus={focusMovedChannel}
      />
    {/snippet}
  </LazyComponent>
{/if}

{#if groupDialog?.kind === "rename"}
  <RenameGroupDialog
    {client}
    group={groupDialog.group}
    onclose={() => (groupDialog = null)}
    ondone={(sentence) => (announcement = sentence)}
  />
{:else if groupDialog?.kind === "delete"}
  {@const invoker = groupDialog.invoker}
  {@const group = groupDialog.group}
  <LazyComponent load={() => import("./DeleteConversationDialog.svelte")} onclose={() => (groupDialog = null)}>
    {#snippet children({ default: DeleteConversationDialog })}
      <DeleteConversationDialog
        {client}
        conversation={group}
        onclose={() => (groupDialog = null)}
        ondone={(sentence) => (announcement = sentence)}
        fallbackFocus={() => invoker.isConnected && invoker.focus()}
      />
    {/snippet}
  </LazyComponent>
{:else if groupDialog?.kind === "leave"}
  {@const invoker = groupDialog.invoker}
  <GroupConfirmDialog
    {client}
    group={groupDialog.group}
    person={null}
    onclose={() => (groupDialog = null)}
    ondone={(sentence) => (announcement = sentence)}
    fallbackFocus={() => invoker.isConnected && invoker.focus()}
  />
{/if}

<style>
  /* Dusk's lamp on whoever is talking: an apricot ring cut from the navigator, fading in and out
     over motion.duration.fast (instant under reduced motion, where the token is 0). */
  .voice-avatar {
    display: inline-flex;
    box-shadow:
      0 0 0 var(--mw-component-voice-participant-speaking-ring-gap) transparent,
      0 0 0 calc(var(--mw-component-voice-participant-speaking-ring-gap) + var(--mw-component-voice-participant-speaking-ring-width)) transparent;
    transition: box-shadow var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .voice-avatar.is-speaking {
    box-shadow:
      0 0 0 var(--mw-component-voice-participant-speaking-ring-gap) var(--mw-component-voice-participant-background-speaking),
      0 0 0 calc(var(--mw-component-voice-participant-speaking-ring-gap) + var(--mw-component-voice-participant-speaking-ring-width)) var(--mw-component-voice-participant-speaking-ring);
  }

  /* The channel list's "A · Pills" look (owner's validated mockup, 2026-12-08). */
  .server-card {
    display: flex;
    align-items: center;
    gap: var(--mw-component-sidebar-header-card-gap);
    padding: var(--mw-component-sidebar-header-card-padding);
    border-radius: var(--mw-component-sidebar-header-card-radius);
    background-color: var(--mw-component-sidebar-header-card-background);
    box-shadow: 0 var(--mw-component-sidebar-lip-height) 0 0 var(--mw-component-sidebar-lip);
  }
  .server-card-icon {
    display: grid;
    flex: none;
    place-items: center;
    overflow: hidden;
    width: var(--mw-component-sidebar-header-icon-size);
    height: var(--mw-component-sidebar-header-icon-size);
    background-color: var(--mw-component-sidebar-header-icon-background);
    color: var(--mw-component-sidebar-header-icon-text);
    font-family: var(--mw-font-family-heading);
    font-weight: var(--mw-font-weight-extrabold);
  }
  .server-card-round {
    display: grid;
    flex: none;
    place-items: center;
    width: var(--mw-component-sidebar-header-round-size);
    height: var(--mw-component-sidebar-header-round-size);
    border-radius: 9999px;
    background-color: var(--mw-component-chat-header-round-background);
    color: var(--mw-component-chat-header-round-icon);
    box-shadow: 0 var(--mw-component-sidebar-lip-height) 0 0 var(--mw-component-sidebar-lip);
  }
  :global(.sidebar-round) {
    --mw-round-lip: var(--mw-component-sidebar-lip);
  }
  .category-rule {
    height: var(--mw-component-category-rule-dot-size);
    background: radial-gradient(
        circle,
        var(--mw-component-category-rule-color) calc(var(--mw-component-category-rule-dot-size) / 2),
        transparent calc(var(--mw-component-category-rule-dot-size) / 2 + 0.5px)
      )
      0 50% / var(--mw-component-category-rule-spacing) 100% repeat-x;
  }
  .channel-disc {
    display: grid;
    flex: none;
    place-items: center;
    width: var(--mw-component-channel-row-disc-size);
    height: var(--mw-component-channel-row-disc-size);
    border-radius: 9999px;
    background-color: var(--mw-component-channel-row-disc-background);
    font-family: var(--mw-font-family-heading);
    font-size: var(--mw-component-channel-row-disc-glyph-size);
    font-weight: var(--mw-font-weight-extrabold);
    line-height: 1;
    transition: background-color var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .channel-disc.is-selected {
    background-color: var(--mw-component-channel-row-disc-background-selected);
  }
  .channel-disc.is-here {
    background-color: var(--mw-component-channel-row-disc-background-here);
    color: var(--mw-component-channel-row-disc-ink-here);
  }
  .channel-pip {
    display: grid;
    flex: none;
    place-items: center;
    min-width: var(--mw-component-channel-row-pip-size);
    height: var(--mw-component-channel-row-pip-size);
    padding-inline: var(--mw-component-channel-row-pip-padding-inline);
    border-radius: 9999px;
    background-color: var(--mw-component-channel-row-pip-background);
    color: var(--mw-component-channel-row-pip-text);
    box-shadow: 0 var(--mw-component-channel-row-pip-lip-height) 0 0 var(--mw-component-channel-row-pip-lip);
    font-size: var(--mw-type-badge-font-size);
    font-weight: var(--mw-font-weight-extrabold);
    line-height: 1;
  }
  .channel-pip.is-count {
    background-color: var(--mw-component-channel-row-pip-count-background);
    color: var(--mw-component-channel-row-pip-count-text);
    box-shadow: none;
  }
  .channel-unread-dot {
    flex: none;
    width: var(--mw-component-channel-row-unread-dot-size);
    height: var(--mw-component-channel-row-unread-dot-size);
    border-radius: 9999px;
    background-color: var(--mw-component-channel-row-unread-dot);
  }
  .voice-thread {
    display: flex;
    flex-direction: column;
    margin-inline-start: var(--mw-component-voice-participant-thread-inset);
    margin-inline-end: var(--mw-component-channel-row-margin-inline);
    padding-block: var(--mw-component-channel-row-pill-gap);
    padding-inline-start: var(--mw-component-voice-participant-thread-padding);
    background: radial-gradient(
        circle,
        var(--mw-component-voice-participant-thread-color) calc(var(--mw-component-voice-participant-thread-dot-size) / 2),
        transparent calc(var(--mw-component-voice-participant-thread-dot-size) / 2 + 0.5px)
      )
      0 0 / var(--mw-component-voice-participant-thread-dot-size) var(--mw-component-voice-participant-thread-spacing) repeat-y;
  }
  /* A red lamp with its reflection where the LIVE chip was (owner, 2026-12-08). */
  .live-lamp {
    position: relative;
    flex: none;
    width: var(--mw-component-voice-participant-live-lamp-size);
    height: var(--mw-component-voice-participant-live-lamp-size);
    border-radius: 9999px;
    background: radial-gradient(
      circle at 50% 60%,
      var(--mw-component-voice-participant-live-lamp-light),
      var(--mw-component-voice-participant-live-lamp-deep)
    );
    box-shadow: 0 0 var(--mw-component-voice-participant-live-lamp-glow-blur)
      var(--mw-component-voice-participant-live-lamp-glow-spread) var(--mw-component-voice-participant-live-lamp-glow);
    transition: scale var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .live-lamp::after {
    content: "";
    position: absolute;
    inset-inline-start: var(--mw-component-voice-participant-live-lamp-gleam-inset);
    top: var(--mw-component-voice-participant-live-lamp-gleam-top);
    width: var(--mw-component-voice-participant-live-lamp-gleam-width);
    height: var(--mw-component-voice-participant-live-lamp-gleam-height);
    border-radius: 50%;
    background-color: var(--mw-component-voice-participant-live-lamp-gleam);
  }
  .live-watch:hover .live-lamp {
    scale: var(--mw-component-icon-button-icon-hover-scale);
  }
  /* The one motion of a drag: the row lifts (DESIGN.md §5.3); reduced motion zeroes the duration. */
  .channel-drag-ghost {
    transform: scale(var(--mw-component-channel-drag-lift-scale));
    animation: channel-drag-lift var(--mw-motion-duration-fast) var(--mw-motion-easing-settle) both;
  }
  @keyframes channel-drag-lift {
    from {
      transform: scale(1);
      box-shadow: none;
    }
  }
</style>
