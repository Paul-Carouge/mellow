<script lang="ts">
  import { strings } from "../i18n";
  import type { MellowClient } from "../lib/client.svelte";
  import type { Guild } from "../lib/protocol";
  import Avatar from "./Avatar.svelte";
  import Button from "./Button.svelte";
  import { contextMenuTrigger } from "./context-menu-trigger";
  import { displayName } from "./format";
  import Icon from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import { canMemberViewChannel, memberListGroups, membersSortedByDisplayName } from "./member-order";
  import { nameColorsByUserId } from "./name-colors.svelte";
  import PersonContextMenu from "./PersonContextMenu.svelte";
  import { openProfileModal, profileTrigger } from "./profile-surfaces.svelte";
  import RoleIcon from "./RoleIcon.svelte";
  import { roleIconsByUserId } from "./role-icons";
  import { roleColorHex } from "./server-access";

  // The members side sheet (DESIGN.md §5.7, ADR-0022 §1): Online then Offline, offline avatars
  // dimmed while names keep full contrast. Choosing a member opens their profile modal; resting on
  // one shows their hover card beside the sheet (§5.7.1 to §5.7.3). The sheet stays the list.
  interface Props {
    client: MellowClient;
    guild: Guild;
    /** Docked beside the conversation, or over it in a drawer (which handles Esc itself). */
    isDocked: boolean;
    /** The phone layout: the sheet covers the window, without corners. */
    isFullWindow?: boolean;
    onclose: () => void;
    /** After "Send message" in a person's menu opened a conversation (the overlay closes). */
    onopenedconversation: () => void;
  }

  let { client, guild, isDocked, isFullWindow = false, onclose, onopenedconversation }: Props = $props();

  const members = $derived(client.membersByGuild.get(guild.id) ?? null);
  // Role colours on names, readable on a hovered card, the sheet's least contrasting background,
  // in the current theme (DESIGN.md §2.3).
  const nameColors = $derived(
    nameColorsByUserId(guild, members ?? undefined, "component-member-card-background-hover"),
  );
  // Each member's highest role with an icon, beside their name (ADR-0050).
  const roleIcons = $derived(roleIconsByUserId(guild, members ?? undefined));
  const isOnline = (userId: string) => client.presenceOf(userId) !== "offline";
  // Sorted only when the members change: a presence update just splits the sorted list again.
  // A private channel lists only the people who see it, as on Discord.
  const channel = $derived(client.selectedChannel);
  // A channel without overwrites shows everyone, with no permission sums per member (as the
  // desktop's member sheet).
  const seeingMembers = $derived(
    channel === null || channel.permission_overwrites.length === 0
      ? (members ?? [])
      : (members ?? []).filter((member) =>
          canMemberViewChannel(member, guild.id, guild.owner_id, guild.roles, channel.permission_overwrites),
        ),
  );
  const sortedMembers = $derived(membersSortedByDisplayName(seeingMembers));
  // Roles displayed separately first, then Online and Offline (DESIGN.md §5.7).
  const groups = $derived(
    memberListGroups(sortedMembers, guild.roles, isOnline).map((group) => ({
      key: group.kind === "role" ? group.role.id : group.kind,
      label:
        group.kind === "role" ? group.role.name : group.kind === "online" ? strings.common.online : strings.common.offline,
      /** Its icon goes before its name (ADR-0050). */
      role: group.kind === "role" ? group.role : null,
      /** The header's dot: the role's colour, else the status colour of Online and Offline. */
      dotColor:
        group.kind === "role"
          ? group.role.color === 0
            ? "var(--mw-component-roles-neutral-color)"
            : roleColorHex(group.role.color)
          : `var(--mw-color-status-${group.kind})`,
      isOnline: group.kind !== "offline",
      members: group.members,
    })),
  );

  let personMenu = $state<PersonContextMenu | null>(null);

  const headButtonClass =
    "size-(--mw-component-user-panel-button-size) text-(--mw-component-user-panel-button-icon) hover:bg-state-hover hover:text-text-normal";
  const headIconClass = "size-(--mw-component-user-panel-button-icon-size)";
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside
  aria-label={strings.shell.membersOf(guild.name)}
  data-hover-card-column
  class={[
    "flex h-full shrink-0 flex-col overflow-hidden bg-(--mw-component-side-sheet-background)",
    isFullWindow ? "w-full safe-area-padding" : "w-(--mw-component-side-sheet-width) rounded-(--mw-component-side-sheet-radius)",
    isDocked && "side-sheet-docked",
  ]}
  onkeydown={(event) => {
    if (isDocked && event.key === "Escape") {
      event.preventDefault();
      onclose();
    }
  }}
>
  <div class="flex h-(--mw-component-chat-header-height) shrink-0 items-center gap-2xs ps-md pe-2xs text-text-heading">
    <h2 class="min-w-0 flex-1 truncate type-heading-md">{strings.members.members}</h2>
    <!-- Docked, the header's members key (lit while open) closes the list: no second cross. A call or
         a watched screen covers that key, so the cross comes back then. -->
    {#if !isDocked || client.voice.isCallViewOpen || client.voice.watchedStreamUserId !== null}
      <IconButton icon="x" isClose label={strings.common.close} class={headButtonClass} iconClass={headIconClass} onclick={onclose} />
    {/if}
  </div>

  <div class="min-h-0 flex-1 overflow-y-auto pb-md [scrollbar-width:thin]">
    {#if members === null && client.failedMemberGuildIds.has(guild.id)}
      <div role="alert" class="flex flex-col items-start gap-sm px-md pt-xs">
        <p class="type-body text-text-muted">{strings.members.loadFailed}</p>
        <Button onclick={() => client.retryLoadingMembers()}>{strings.common.tryAgain}</Button>
      </div>
    {:else if members === null}
      <p role="status" class="px-md pt-xs type-body text-text-muted">{strings.members.loading}</p>
    {/if}
    {#each groups as group (group.key)}
      <!-- A pill with the group's colour and name, a dotted rule, then the count in its own pill
           (owner's mockup 8B, 2026-12-08); sentence case (ADR-0022 §3). -->
      <h3
        aria-label={strings.members.groupLabel(group.label, group.members.length)}
        class="mx-(--mw-component-member-card-margin-inline) mt-(--mw-component-member-card-group-margin-top) mb-(--mw-component-member-card-group-margin-bottom) flex items-center gap-(--mw-component-member-card-group-gap) type-category"
      >
        <span
          class="inline-flex min-w-0 items-center gap-(--mw-component-member-card-group-pill-gap) rounded-full bg-(--mw-component-member-card-group-pill-background) py-(--mw-component-member-card-group-pill-padding-block) ps-(--mw-component-member-card-group-pill-padding-start) pe-(--mw-component-member-card-group-pill-padding-end) font-bold text-(--mw-component-member-card-group-pill-text)"
        >
          <span
            aria-hidden="true"
            class="size-(--mw-component-member-card-group-dot-size) shrink-0 rounded-full"
            style:background-color={group.dotColor}
          ></span>
          {#if group.role}<RoleIcon
              role={group.role}
              sizeToken="--mw-component-role-icon-group-size"
              isDecorative
            />{/if}<span class="min-w-0 break-words">{group.label}</span>
        </span>
        <span aria-hidden="true" class="mw-settings-rule min-w-(--mw-space-xs) flex-1"></span>
        <span
          aria-hidden="true"
          class="inline-grid h-(--mw-component-member-card-group-count-height) min-w-(--mw-component-member-card-group-count-height) shrink-0 place-items-center rounded-full bg-(--mw-component-server-settings-count-background) px-(--mw-component-server-settings-count-padding-inline) font-bold text-(--mw-component-server-settings-count-text) tabular-nums"
          >{group.members.length}</span
        >
      </h3>
      <ul
        class="mx-(--mw-component-member-card-margin-inline) flex flex-col gap-(--mw-component-member-card-spacing) pb-(--mw-component-member-card-lip-height)"
      >
        {#each group.members as member (member.user.id)}
          {@const isOnline = group.isOnline}
          {@const presence = client.presenceOf(member.user.id)}
          {@const customStatus = client.customStatusOf(member.user.id)}
          {@const roleIcon = roleIcons.get(member.user.id)}
          {@const isOwner = member.user.id === guild.owner_id}
          <li>
            <!-- Online: a raised card on its lip; offline: a hollow without one, the face dimmed
                 while the names keep their contrast. The status ring takes the card's colour. -->
            <button
              type="button"
              aria-haspopup="dialog"
              aria-label={strings.members.memberLabel(
                displayName(member.user),
                strings.presence[presence],
                isOwner,
                customStatus,
              ) + (roleIcon ? `, ${roleIcon.name}` : "")}
              class={[
                "member-card flex w-full items-center gap-(--mw-component-member-card-gap) rounded-(--mw-component-member-card-radius) py-(--mw-component-member-card-padding-block) ps-(--mw-component-member-card-padding-start) pe-(--mw-component-member-card-padding-end) text-start text-(--mw-component-member-row-name-text) transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) hover:text-(--mw-component-member-row-name-text-hover) focus-visible:focus-ring-inset pointer-coarse:min-h-(--mw-size-hit-web-min)",
                !isOnline && "member-card-offline",
              ]}
              onclick={(event) => openProfileModal(member.user, event.currentTarget)}
              {@attach profileTrigger(member.user, { placement: "beside" })}
              {@attach contextMenuTrigger((origin, invoker) => personMenu?.openFor(member.user, origin, invoker) ?? false)}
            >
              <Avatar
                user={member.user}
                sizeToken="--mw-component-member-card-avatar-size"
                presence={isOnline ? presence : null}
                ringColorToken="--member-card-surface"
                isDimmed={!isOnline}
              />
              <span class="flex min-w-0 flex-1 flex-col">
                <span class="flex min-w-0 flex-wrap items-center gap-x-(--mw-component-role-icon-gap)">
                  <span class="min-w-0 break-words type-member-name font-bold" style:color={nameColors.get(member.user.id)}
                    >{displayName(member.user)}</span
                  >
                  {#if isOwner}<Icon
                      name="crown"
                      class="size-(--mw-component-member-card-crown-size) shrink-0 text-(--mw-component-member-card-crown)"
                    />{/if}
                  {#if roleIcon}<RoleIcon role={roleIcon} sizeToken="--mw-component-role-icon-member-size" />{/if}
                </span>
                {#if customStatus}
                  <span class="min-w-0 break-words type-body-sm text-(--mw-component-member-card-status-text)">{customStatus}</span>
                {/if}
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/each}
  </div>
</aside>

<PersonContextMenu bind:this={personMenu} {client} {onopenedconversation} />

<style>
  .member-card {
    --member-card-surface: var(--mw-component-member-card-background);
    background-color: var(--member-card-surface);
    box-shadow: 0 var(--mw-component-member-card-lip-height) 0 0 var(--mw-component-member-card-lip);
  }
  .member-card-offline {
    --member-card-surface: var(--mw-component-member-card-background-offline);
    box-shadow: none;
  }
  .member-card:hover {
    --member-card-surface: var(--mw-component-member-card-background-hover);
  }
  .side-sheet-docked {
    animation: mw-slide-from-end var(--mw-motion-duration-slow) var(--mw-motion-easing-enter) both;
  }
</style>
