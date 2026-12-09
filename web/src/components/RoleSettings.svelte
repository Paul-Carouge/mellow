<script lang="ts">
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import { tick } from "svelte";

  import { strings } from "../i18n";
  import { type MellowClient, describeError } from "../lib/client.svelte";
  import { type Guild, MAXIMUM_ROLE_NAME_LENGTH, Permission, type Role, type Snowflake, hasPermission } from "../lib/protocol";
  import Avatar from "./Avatar.svelte";
  import Button from "./Button.svelte";
  import { displayName } from "./format";
  import Icon, { type IconName } from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import JoinRolesPanel from "./JoinRolesPanel.svelte";
  import ModalDialog from "./ModalDialog.svelte";
  import RoleIconEditor from "./RoleIconEditor.svelte";
  import {
    type MoveDirection,
    NO_ROLE_COLOR,
    PERMISSION_GROUPS,
    type PermissionKey,
    ROLE_COLOR_PRESETS,
    type RoleDraft,
    type RoleEdit,
    canManageRole,
    canMoveAnyRole,
    canTogglePermission,
    draftOf,
    isRoleEditPending,
    rebaseRoleEdit,
    roleColorHex,
    roleIdsAfterDrop,
    roleIdsAfterMove,
    roleManagerOf,
    roleMemberCount,
    roleUpdateBody,
    rolesHighestFirst,
    togglePermission,
  } from "./server-settings";
  import Switch from "./Switch.svelte";
  import TextField from "./TextField.svelte";
  import TrackTabs from "./TrackTabs.svelte";
  import UnsavedChangesBar from "./UnsavedChangesBar.svelte";
  import SettingsEmpty from "./SettingsEmpty.svelte";

  // Roles (DESIGN.md §5.8): the hierarchy on the leading side, the selected role's editor beside
  // it (below it on narrow pages). Roles above the reader's highest are shown but locked, with the
  // reason. Changes wait in a draft for the unsaved-changes bar; a change made meanwhile by someone
  // else is kept under the draft (`rebaseRoleEdit`). Moving a role saves at once, as on Discord.
  interface Props {
    client: MellowClient;
    guild: Guild;
    attention: number;
    /** True while a role differs from its stored self; false again when this page goes away. */
    onunsavedchange: (hasChanges: boolean) => void;
    /** Narrow pages: the emoji picker opens as a sheet. */
    isCompact?: boolean;
  }

  let { client, guild, attention, onunsavedchange, isCompact = false }: Props = $props();

  type Tab = "display" | "permissions" | "members";

  const PERMISSION_ICONS: Record<PermissionKey, IconName> = {
    viewChannels: "eye",
    manageChannels: "list",
    manageRoles: "shield",
    manageServer: "gear-six",
    manageExpressions: "smiley",
    viewModerationLog: "scroll",
    createInvite: "envelope-simple",
    sendMessages: "paper-plane-right",
    readMessageHistory: "clock",
    attachFiles: "paperclip",
    addReactions: "heart",
    sendPolls: "chart-bar-horizontal",
    sendChecklists: "list-checks",
    mentionEveryone: "at",
    manageMessages: "push-pin",
    connect: "headphones",
    speak: "microphone",
    useSoundboard: "speaker-high",
    stream: "monitor-arrow-up",
    kickMembers: "user-minus",
    banMembers: "prohibit",
    administrator: "crown",
  };

  const id = $props.id();
  const manager = $derived(roleManagerOf(guild, client.user?.id));
  /** The move shortcuts always describe the list; they show only while a move is possible. */
  const isMoveHintShown = $derived(canMoveAnyRole(guild, manager));
  const roles = $derived(rolesHighestFirst(guild));
  const members = $derived(client.membersByGuild.get(guild.id) ?? []);

  let selectedRoleId = $state<Snowflake | null>(null);
  // A deleted role gives way to the highest one the reader can edit.
  const selectedRole = $derived(
    roles.find((role) => role.id === selectedRoleId) ??
      roles.find((role) => canManageRole(manager, role, guild.id)) ??
      roles[0] ??
      null,
  );
  let edit = $state<RoleEdit | null>(null);
  const draft = $derived(
    edit && selectedRole && edit.roleId === selectedRole.id ? (rebaseRoleEdit(edit, selectedRole)?.draft ?? null) : null,
  );
  const shown = $derived(draft ?? (selectedRole ? draftOf(selectedRole) : null));
  const isEveryone = $derived(selectedRole?.id === guild.id);
  const isEditable = $derived(selectedRole !== null && canManageRole(manager, selectedRole, guild.id));
  const hasLockedPermissions = $derived(
    PERMISSION_GROUPS.some((group) => group.permissions.some((permission) => !canTogglePermission(manager, permission.bit))),
  );

  let tab = $state<Tab>("display");
  const shownTab = $derived<Tab>(isEveryone ? "permissions" : tab);
  let localAttention = $state(0);
  let busy = $state<"create" | "save" | "move" | "delete" | null>(null);
  let errorMessage = $state("");
  let saveError = $state("");
  let deleteError = $state("");
  let notice = $state("");
  let isDeleteDialogOpen = $state(false);
  let nameField = $state<HTMLInputElement | null>(null);

  const grantedPermissionCount = $derived(
    shown
      ? PERMISSION_GROUPS.flatMap((group) => group.permissions).filter(
          (permission) => (BigInt(shown.permissions) & permission.bit) === permission.bit,
        ).length
      : 0,
  );
  const roleMembers = $derived(
    selectedRole && !isEveryone
      ? members
          .filter((member) => member.role_ids.includes(selectedRole.id))
          .sort((left, right) => displayName(left.user).localeCompare(displayName(right.user)))
      : [],
  );
  /** The role a pointer is dragging by its grip, and the one it hovers. */
  let draggedRoleId = $state<Snowflake | null>(null);
  let dropTargetId = $state<Snowflake | null>(null);

  /** Saved and waiting for the gateway: not an unsaved change any more. */
  let isAwaitingEcho = $state(false);
  const hasChanges = $derived(draft !== null && !isAwaitingEcho);

  $effect(() => {
    onunsavedchange(hasChanges);
    return () => onunsavedchange(false);
  });

  // Saved (the gateway's echo), undone, or the role is gone: nothing is left to save.
  $effect(() => {
    if (edit && !isRoleEditPending(edit, selectedRole)) {
      edit = null;
      isAwaitingEcho = false;
    }
  });

  function rowId(roleId: Snowflake): string {
    return `${id}-role-${roleId}`;
  }

  function change(next: RoleDraft) {
    if (!selectedRole || !isEditable) {
      return;
    }
    edit = { roleId: selectedRole.id, base: draftOf(selectedRole), draft: next };
    isAwaitingEcho = false;
    saveError = "";
    notice = "";
  }

  function select(role: Role) {
    if (role.id === selectedRole?.id) {
      return;
    }
    if (hasChanges) {
      localAttention += 1;
      return;
    }
    selectedRoleId = role.id;
    edit = null;
    errorMessage = "";
    notice = "";
  }

  async function createRole() {
    if (busy || hasChanges) {
      if (hasChanges) {
        localAttention += 1;
      }
      return;
    }
    busy = "create";
    errorMessage = "";
    try {
      const role = await client.createRole(guild.id, strings.serverSettings.roles.newRoleName);
      selectedRoleId = role.id;
      edit = null;
      tab = "display";
      await tick();
      nameField?.focus();
      nameField?.select();
    } catch (error) {
      errorMessage = describeError(error, strings.serverSettings.roles.createFailed);
    } finally {
      busy = null;
    }
  }

  async function save() {
    if (!selectedRole || !draft || !hasChanges || busy) {
      return;
    }
    const body = roleUpdateBody(selectedRole, draft, isEveryone);
    if (body === null) {
      saveError = strings.serverSettings.roles.nameRequired;
      return;
    }
    busy = "save";
    saveError = "";
    try {
      await client.updateRole(guild.id, selectedRole.id, body);
      // The edit stays until the gateway brings the saved role, which ends it.
      isAwaitingEcho = true;
      notice = strings.serverSettings.unsaved.saved;
    } catch (error) {
      saveError = describeError(error, strings.serverSettings.roles.saveFailed);
    } finally {
      busy = null;
    }
  }

  async function reorder(roleIds: Snowflake[] | null) {
    if (!roleIds || busy) {
      return;
    }
    busy = "move";
    errorMessage = "";
    try {
      await client.reorderRoles(guild.id, roleIds);
    } catch (error) {
      errorMessage = describeError(error, strings.serverSettings.roles.moveFailed);
    } finally {
      busy = null;
    }
  }

  function move(role: Role, direction: MoveDirection): Promise<void> {
    return reorder(roleIdsAfterMove(guild, manager, role.id, direction));
  }

  function canDrag(role: Role): boolean {
    return role.id !== guild.id && canManageRole(manager, role, guild.id) && busy === null;
  }

  /** A drop lands only where every role passed is the reader's to move, as moving step by step. */
  function canDropOn(role: Role): boolean {
    return draggedRoleId !== null && roleIdsAfterDrop(guild, manager, draggedRoleId, role.id) !== null;
  }

  function drop(target: Role) {
    const roleIds = draggedRoleId ? roleIdsAfterDrop(guild, manager, draggedRoleId, target.id) : null;
    draggedRoleId = null;
    dropTargetId = null;
    void reorder(roleIds);
  }

  async function deleteRole() {
    if (!selectedRole) {
      return;
    }
    busy = "delete";
    deleteError = "";
    try {
      await client.deleteRole(guild.id, selectedRole.id);
      edit = null;
      selectedRoleId = null;
      isDeleteDialogOpen = false;
    } catch (error) {
      deleteError = describeError(error, strings.serverSettings.roles.deleteFailed);
    } finally {
      busy = null;
    }
  }

</script>

{#snippet gem(color: number, isLarge: boolean)}
  <span
    aria-hidden="true"
    class={["mw-gem", isLarge && "mw-gem-large", color === NO_ROLE_COLOR && "bg-(--mw-component-roles-neutral-color)"]}
    style:background-color={color === NO_ROLE_COLOR ? undefined : roleColorHex(color)}
  ></span>
{/snippet}

{#snippet swatch(color: number)}
  {@const isChosen = shown?.color === color}
  {@const name = color === NO_ROLE_COLOR ? strings.serverSettings.roles.noColor : strings.serverSettings.roles.colorOption(roleColorHex(color))}
  <!-- The radio carries the name, the gem shows the colour. -->
  <label
    class="grid size-(--mw-component-server-settings-swatch-hit-size) shrink-0 cursor-pointer place-items-center rounded-full has-[:focus-visible]:focus-ring"
    title={name}
  >
    <input
      type="radio"
      name="{id}-color"
      class="sr-only"
      value={color}
      checked={isChosen}
      aria-label={name}
      onchange={() => shown && change({ ...shown, color })}
    />
    <span
      aria-hidden="true"
      class={[
        "mw-gem",
        color === NO_ROLE_COLOR && "bg-(--mw-component-roles-neutral-color)",
        isChosen &&
          "outline-(length:--mw-component-server-settings-swatch-ring-width) outline-offset-(--mw-component-server-settings-swatch-ring-offset) outline-(--mw-component-server-settings-swatch-ring) outline-solid",
      ]}
      style:--mw-gem-size="var(--mw-component-server-settings-swatch-size)"
      style:background-color={color === NO_ROLE_COLOR ? undefined : roleColorHex(color)}
    ></span>
  </label>
{/snippet}

<!-- A switch row in a card: the icon in a disk (apricot-washed when on), the name in Baloo 2, the
     "Sensitive" tag on the name's line, the description, the switch. -->
{#snippet switchRow(
  key: string,
  icon: IconName,
  label: string,
  description: string,
  isOn: boolean,
  isLocked: boolean,
  isSensitive: boolean,
  extraDescribedBy: string,
  isFirst: boolean,
  onchange: (isOn: boolean) => void,
)}
  <li class="relative flex items-center gap-(--mw-component-server-settings-permission-gap) py-(--mw-component-server-settings-permission-padding-block)">
    {#if !isFirst}
      <span aria-hidden="true" class="mw-settings-rule absolute inset-x-0 top-0"></span>
    {/if}
    <span
      aria-hidden="true"
      class={[
        "mw-disk size-(--mw-component-server-settings-permission-disk-size)",
        isOn && "bg-(--mw-component-server-settings-disk-tint-background) text-(--mw-component-server-settings-disk-tint-icon)",
      ]}
    >
      <Icon name={icon} class="size-(--mw-component-server-settings-permission-icon-size)" />
    </span>
    <div class="min-w-0 flex-1">
      <p id="{id}-{key}" class="flex flex-wrap items-center gap-x-(--mw-component-roles-sensitive-gap) type-heading-md text-(--mw-component-roles-permission-label-text)">
        {label}
        {#if isSensitive}
          <!-- A tag, not loose red words: it names a kind of permission, so it reads as one. -->
          <span
            class="inline-flex h-(--mw-component-permission-badge-height) items-center gap-(--mw-component-permission-badge-gap) rounded-(--mw-component-permission-badge-radius) bg-(--mw-component-permission-badge-background) ps-(--mw-component-permission-badge-padding-start) pe-(--mw-component-permission-badge-padding-inline) type-badge leading-none whitespace-nowrap text-(--mw-component-permission-badge-text)"
          >
            <span
              aria-hidden="true"
              class="grid size-(--mw-component-permission-badge-disk-size) place-items-center rounded-full bg-(--mw-component-permission-badge-disk) text-(--mw-component-permission-badge-disk-icon)"
            >
              <Icon name="shield" class="size-(--mw-component-permission-badge-icon-size)" />
            </span>
            {strings.serverSettings.roles.sensitive}
          </span>
        {/if}
      </p>
      <p id="{id}-{key}-description" class="type-body text-(--mw-component-roles-permission-description-text)">{description}</p>
    </div>
    <Switch
      {isOn}
      {isLocked}
      labelledBy="{id}-{key}"
      describedBy={[`${id}-${key}-description`, extraDescribedBy].filter(Boolean).join(" ")}
      {onchange}
    />
  </li>
{/snippet}

<div class="flex flex-1 flex-col">
  <div role="alert" class="contents">
    {#if errorMessage}
      <p class="mb-(--mw-component-settings-action-gap) flex gap-(--mw-component-settings-error-icon-gap) type-body text-(--mw-component-roles-error-text)">
        <Icon name="warning-circle" class="size-(--mw-component-settings-error-icon-size) shrink-0" />
        <span>{errorMessage}</span>
      </p>
    {/if}
  </div>

  <div class="flex flex-wrap items-start gap-(--mw-component-roles-list-gap)">
    <!-- The hierarchy: drag a role by its grip, or Ctrl+Shift+Up/Down on the focused one. -->
    <div class="flex min-w-0 flex-[1_1_var(--mw-component-roles-list-width)] flex-col gap-(--mw-component-server-settings-pill-gap)">
      <h3 id="{id}-list-title" class="sr-only">{strings.serverSettings.roles.roleList}</h3>
      <ul aria-labelledby="{id}-list-title" aria-describedby="{id}-move-hint" class="mw-pill-list">
        {#each roles as role (role.id)}
          {@const isSelected = role.id === selectedRole?.id}
          {@const isLocked = !canManageRole(manager, role, guild.id)}
          {@const isDraggable = canDrag(role)}
          {@const memberCount = roleMemberCount(guild, role, members)}
          <li
            class={[
              "rounded-full",
              dropTargetId === role.id &&
                "outline-(length:--mw-component-server-settings-dashed-width) outline-offset-(--mw-component-server-settings-card-lip-height) outline-(--mw-component-server-settings-selected-background) outline-dashed",
            ]}
            ondragover={(event) => {
              if (canDropOn(role)) {
                event.preventDefault();
                dropTargetId = role.id;
              }
            }}
            ondragleave={() => {
              if (dropTargetId === role.id) dropTargetId = null;
            }}
            ondrop={(event) => {
              event.preventDefault();
              drop(role);
            }}
          >
            <button
              id={rowId(role.id)}
              type="button"
              draggable={isDraggable}
              aria-current={isSelected ? "true" : undefined}
              aria-label={isLocked ? strings.serverSettings.roles.lockedRole(role.name) : undefined}
              aria-describedby="{id}-count-{role.id}"
              class={[
                "flex min-h-(--mw-component-server-settings-role-row-height) w-full items-center gap-(--mw-component-roles-row-icon-gap) rounded-full ps-(--mw-component-server-settings-role-row-padding-start) pe-(--mw-component-server-settings-role-row-padding-end) text-start type-channel-name font-bold transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard)",
                isSelected
                  ? "bg-(--mw-component-server-settings-selected-background) text-(--mw-component-server-settings-selected-text) shadow-[0_var(--mw-component-server-settings-card-lip-height)_0_0_var(--mw-component-server-settings-selected-lip)]"
                  : "bg-(--mw-component-server-settings-pill-background) text-text-heading shadow-[0_var(--mw-component-server-settings-card-lip-height)_0_0_var(--mw-component-server-settings-card-lip)] hover:bg-(--mw-component-server-settings-pill-background-hover)",
                draggedRoleId === role.id && "opacity-(--mw-component-server-settings-grip-opacity)",
              ]}
              onclick={() => select(role)}
              ondragstart={(event) => {
                draggedRoleId = role.id;
                event.dataTransfer?.setData("text/plain", role.name);
                if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
              }}
              ondragend={() => {
                draggedRoleId = null;
                dropTargetId = null;
              }}
              onkeydown={(event) => {
                if ((event.ctrlKey || event.metaKey) && event.shiftKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
                  event.preventDefault();
                  void move(role, event.key === "ArrowUp" ? "up" : "down").then(() =>
                    document.getElementById(rowId(role.id))?.focus(),
                  );
                }
              }}
            >
              <span
                aria-hidden="true"
                class={[
                  "grid shrink-0 grid-cols-2 gap-(--mw-component-server-settings-grip-gap) opacity-(--mw-component-server-settings-grip-opacity)",
                  isDraggable ? "cursor-grab" : "invisible",
                  isSelected ? "text-(--mw-component-server-settings-selected-text)" : "text-(--mw-component-server-settings-grip)",
                ]}
              >
                {#each { length: 6 } as _, dot (dot)}
                  <i class="size-(--mw-component-server-settings-grip-dot-size) rounded-full bg-current"></i>
                {/each}
              </span>
              {@render gem(role.color, false)}
              <span class="min-w-0 flex-1 break-words">{role.name}</span>
              <span id="{id}-count-{role.id}" class="sr-only">{strings.serverSettings.roles.memberCount(memberCount)}</span>
              <span
                aria-hidden="true"
                class={[
                  "grid h-(--mw-component-server-settings-count-height) shrink-0 place-items-center rounded-full px-(--mw-component-server-settings-count-padding-inline) type-badge",
                  isSelected
                    ? "bg-(--mw-component-server-settings-selected-count-background) text-(--mw-component-server-settings-selected-text)"
                    : "bg-(--mw-component-server-settings-count-background) text-(--mw-component-server-settings-count-text)",
                ]}
              >
                {memberCount}
              </span>
              {#if isLocked}
                <Icon name="lock" class="size-(--mw-component-roles-row-lock-icon-size) shrink-0" />
              {/if}
            </button>
          </li>
        {/each}
      </ul>
      <button
        type="button"
        disabled={busy !== null}
        class="flex min-h-(--mw-component-server-settings-role-row-height) items-center justify-center gap-xs rounded-full border-(length:--mw-component-server-settings-dashed-width) border-dashed border-(--mw-component-server-settings-dashed) type-button text-(--mw-component-server-settings-dashed-text) transition-colors duration-(--mw-motion-duration-fast) hover:text-(--mw-component-server-settings-dashed-text-hover) disabled:cursor-not-allowed"
        onclick={() => {
          playInterfaceSound("press");
          void createRole();
        }}
      >
        <span aria-hidden="true" class="mw-disk size-(--mw-component-server-settings-create-disk-size)">
          <Icon name="plus" class="size-(--mw-component-server-settings-create-icon-size)" />
        </span>
        {busy === "create" ? strings.serverSettings.roles.creating : strings.serverSettings.roles.createRole}
      </button>
      {#if roles.length === 1}
        <p class="type-body text-(--mw-component-settings-body-text)">{strings.serverSettings.roles.empty}</p>
      {/if}
      <p
        id="{id}-move-hint"
        class={isMoveHintShown ? "mt-(--mw-component-settings-section-label-gap) type-body-sm text-(--mw-component-roles-note-text)" : "sr-only"}
      >
        {strings.serverSettings.roles.moveHint}
      </p>
    </div>

    {#if selectedRole && shown}
      {@const memberCount = roleMemberCount(guild, selectedRole, members)}
      <div
        class="flex min-w-0 flex-[3_1_var(--mw-component-profile-popover-width)] flex-col gap-(--mw-component-roles-editor-gap)"
        aria-busy={busy !== null}
      >
        <!-- The open role's card: its gem, name and members, its moves and its colours. -->
        <div class="mw-settings-card flex flex-wrap items-center gap-sm px-(--mw-component-server-settings-card-padding-inline) py-(--mw-component-server-settings-card-padding)">
          {@render gem(shown.color, true)}
          <div class="me-auto flex min-w-0 flex-col">
            <h3 class="break-words type-heading-lg text-(--mw-component-settings-page-title-text)">{selectedRole.name}</h3>
            <p class="type-body-sm text-(--mw-component-settings-section-label-text)">
              {strings.serverSettings.roles.memberCount(memberCount)}{#if !isEveryone && shown.isDisplayedSeparately}{` · ${strings.serverSettings.roles.shownSeparately}`}{/if}
            </p>
          </div>
          {#if !isEveryone}
            {@const canMoveUp = roleIdsAfterMove(guild, manager, selectedRole.id, "up") !== null}
            {@const canMoveDown = roleIdsAfterMove(guild, manager, selectedRole.id, "down") !== null}
            <div class="flex gap-xs">
              <IconButton
                icon="caret-up"
                label={strings.serverSettings.roles.moveUp}
                disabled={!canMoveUp || busy !== null}
                aria-keyshortcuts="Control+Shift+ArrowUp"
                class="mw-round size-(--mw-component-chat-header-round-size)"
                iconClass="size-(--mw-component-chat-header-round-icon-size)"
                onclick={() => void move(selectedRole, "up")}
              />
              <IconButton
                icon="caret-down"
                label={strings.serverSettings.roles.moveDown}
                disabled={!canMoveDown || busy !== null}
                aria-keyshortcuts="Control+Shift+ArrowDown"
                class="mw-round size-(--mw-component-chat-header-round-size)"
                iconClass="size-(--mw-component-chat-header-round-icon-size)"
                onclick={() => void move(selectedRole, "down")}
              />
            </div>
            <!-- Seven columns: "No colour" and the twenty presets fill three whole rows. -->
            <fieldset
              class="grid min-w-0 basis-full grid-cols-[repeat(7,var(--mw-component-server-settings-swatch-hit-size))] gap-(--mw-component-server-settings-swatch-gap)"
              disabled={!isEditable}
            >
              <legend class="sr-only">{strings.serverSettings.roles.color}</legend>
              {@render swatch(NO_ROLE_COLOR)}
              {#each ROLE_COLOR_PRESETS as color (color)}
                {@render swatch(color)}
              {/each}
            </fieldset>
          {/if}
        </div>

        {#if !isEditable}
          <p class="flex gap-(--mw-component-settings-error-icon-gap) type-body text-(--mw-component-roles-note-text)">
            <Icon name="lock" class="size-(--mw-component-settings-error-icon-size) shrink-0" />
            <span>{strings.serverSettings.roles.locked}</span>
          </p>
        {/if}

        {#if isEveryone}
          <p class="type-body text-(--mw-component-settings-body-text)">{strings.serverSettings.roles.everyoneNote}</p>
        {:else}
          <TrackTabs
            label={selectedRole.name}
            idPrefix={id}
            panelId="{id}-panel"
            selected={shownTab}
            tabs={[
              { id: "display", label: strings.serverSettings.roles.display },
              {
                id: "permissions",
                label: strings.serverSettings.roles.permissions,
                count: grantedPermissionCount,
                accessibleLabel: strings.serverSettings.roles.grantedPermissions(grantedPermissionCount),
              },
              { id: "members", label: strings.serverSettings.roles.members },
            ]}
            onselect={(target) => (tab = target)}
          />
        {/if}

        <div
          id="{id}-panel"
          role={isEveryone ? undefined : "tabpanel"}
          aria-labelledby={isEveryone ? undefined : `${id}-tab-${shownTab}`}
          class="flex flex-col gap-(--mw-component-roles-editor-gap)"
        >
          {#if shownTab === "display"}
            <div class="max-w-(--mw-component-dialog-width)">
              <TextField
                id="{id}-name"
                label={strings.serverSettings.roles.roleName}
                maxlength={MAXIMUM_ROLE_NAME_LENGTH}
                autocomplete="off"
                readonly={!isEditable}
                bind:element={nameField}
                bind:value={() => shown.name, (name) => change({ ...shown, name })}
              />
            </div>

            <ul class="mw-settings-card px-(--mw-component-server-settings-card-padding-inline)">
              {@render switchRow(
                "displayed-separately",
                "users",
                strings.serverSettings.roles.displayedSeparately,
                strings.serverSettings.roles.displayedSeparatelyDescription,
                shown.isDisplayedSeparately,
                !isEditable,
                false,
                "",
                true,
                (isOn) => change({ ...shown, isDisplayedSeparately: isOn }),
              )}
              <!-- ADR-0040: on the Display tab, which @everyone never shows. -->
              {@render switchRow(
                "mentionable",
                "at",
                strings.serverSettings.roles.mentionable,
                strings.serverSettings.roles.mentionableDescription,
                shown.isMentionable,
                !isEditable,
                false,
                "",
                false,
                (isOn) => change({ ...shown, isMentionable: isOn }),
              )}
            </ul>

            <!-- Saved at once (ADR-0050), like moving a role: a picture is not a draft. -->
            <RoleIconEditor {client} {guild} role={selectedRole} {isEditable} {isCompact} />

            {#if isEditable}
              <div>
                <Button variant="danger" icon="trash" isDisabled={busy !== null} onclick={() => (isDeleteDialogOpen = true)}>
                  {strings.serverSettings.roles.deleteRole}
                </Button>
              </div>
            {/if}
          {:else if shownTab === "members"}
            <p class="type-body text-(--mw-component-roles-note-text)">{strings.serverSettings.roles.roleMembersNote}</p>
            {#if roleMembers.length === 0}
              <SettingsEmpty text={strings.serverSettings.roles.roleMembersEmpty} />
            {:else}
              <ul aria-label={strings.serverSettings.roles.members} class="mw-pill-list">
                {#each roleMembers as member (member.user.id)}
                  <li class="mw-pill-row flex min-h-(--mw-component-server-settings-role-row-height) items-center gap-(--mw-component-server-settings-row-gap) py-(--mw-component-server-settings-row-padding-block)">
                    <Avatar user={member.user} sizeToken="--mw-component-server-settings-avatar-size" />
                    <span class="min-w-0 break-words type-member-name text-text-heading">{displayName(member.user)}</span>
                  </li>
                {/each}
              </ul>
            {/if}
          {:else}
            {#if isEditable && hasLockedPermissions}
              <p id="{id}-locked-permissions" class="flex gap-(--mw-component-settings-error-icon-gap) type-body text-(--mw-component-roles-note-text)">
                <Icon name="lock" class="size-(--mw-component-settings-error-icon-size) shrink-0" />
                <span>{strings.serverSettings.roles.permissionLocked}</span>
              </p>
            {/if}
            {#each PERMISSION_GROUPS as group (group.group)}
              <section
                aria-labelledby="{id}-group-{group.group}"
                class="mw-settings-card px-(--mw-component-server-settings-card-padding-inline) pt-(--mw-component-server-settings-permission-group-title-margin-top)"
              >
                <h4 id="{id}-group-{group.group}" class="type-button text-(--mw-component-server-settings-nav-group-text)">
                  {strings.serverSettings.roles.groups[group.group]}
                </h4>
                <ul>
                  {#each group.permissions as permission, index (permission.key)}
                    {@const words = strings.serverSettings.permissions[permission.key]}
                    {@const isPermissionLocked = !isEditable || !canTogglePermission(manager, permission.bit)}
                    {@render switchRow(
                      `permission-${permission.key}`,
                      PERMISSION_ICONS[permission.key],
                      words.label,
                      words.description,
                      (BigInt(shown.permissions) & permission.bit) === permission.bit,
                      isPermissionLocked,
                      permission.isSensitive,
                      isEditable && isPermissionLocked ? `${id}-locked-permissions` : "",
                      index === 0,
                      () => change(togglePermission(shown, permission.bit)),
                    )}
                  {/each}
                </ul>
              </section>
            {/each}
          {/if}
        </div>
      </div>
    {/if}
  </div>

  {#if hasPermission(guild.my_permissions, Permission.MANAGE_ROLES)}
    <div class="mt-(--mw-component-roles-editor-gap)">
      <JoinRolesPanel {client} {guild} />
    </div>
  {/if}

  <p role="status" class="sr-only">{notice}</p>
  <div class="flex-1"></div>
  {#if hasChanges}
    <UnsavedChangesBar
      attention={attention + localAttention}
      isSaving={busy === "save"}
      errorMessage={saveError}
      onreset={() => {
        edit = null;
        isAwaitingEcho = false;
        saveError = "";
      }}
      onsave={() => void save()}
    />
  {/if}
</div>

{#if isDeleteDialogOpen && selectedRole}
  <ModalDialog
    title={strings.serverSettings.roles.deleteTitle(selectedRole.name)}
    subtitle={strings.serverSettings.roles.deleteBody(selectedRole.name)}
    errorMessage={deleteError}
    isBusy={busy === "delete"}
    submitLabel={busy === "delete" ? strings.serverSettings.roles.deleting : strings.serverSettings.roles.deleteRole}
    isSubmitDanger
    onclose={() => {
      isDeleteDialogOpen = false;
      deleteError = "";
    }}
    onsubmit={() => void deleteRole()}
  />
{/if}
