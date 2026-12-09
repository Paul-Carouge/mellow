<script lang="ts">
  import { strings } from "../i18n";
  import { type MellowClient, describeError } from "../lib/client.svelte";
  import type { Channel, Guild, Member, PermissionBits, Snowflake } from "../lib/protocol";
  import AddOverwriteTargetDialog from "./AddOverwriteTargetDialog.svelte";
  import Avatar from "./Avatar.svelte";
  import Button from "./Button.svelte";
  import {
    channelPermissionGroupsFor,
    OVERWRITE_STATES,
    type OverwriteBits,
    type OverwriteEdit,
    type OverwriteState,
    type OverwriteTarget,
    canChangeChannelPermission,
    canEditTarget,
    canRemoveOverwrite,
    inheritedPermissionsOf,
    overriddenCountOf,
    overwriteStateOf,
    overwriteTargets,
    rebaseOverwriteEdit,
    storedOverwriteOf,
    withOverwriteState,
  } from "./channel-settings";
  import { displayName } from "./format";
  import Icon, { type IconName } from "./Icon.svelte";
  import { NO_ROLE_COLOR, type PermissionKey, roleColorHex, roleManagerOf } from "./server-settings";
  import { pillRowClasses } from "./SidebarRowParts.svelte";
  import UnsavedChangesBar from "./UnsavedChangesBar.svelte";

  // Channel Permissions (DESIGN.md §5.8, owner's validated mockup A « Pilule à trois crans »): the
  // roles and members with an overwrite here as Navigator pills on the leading side (`@everyone`
  // always), the chosen one's channel permissions beside it (below it on narrow pages), each a card
  // ending with the three-notch Deny / Inherit / Allow pill. Adding a role or member and removing
  // one save at once, as on Discord; changes to the states wait for the unsaved-changes bar,
  // rebased on any change made meanwhile (`rebaseOverwriteEdit`). Locked rows and states say why.
  interface Props {
    client: MellowClient;
    guild: Guild;
    channel: Channel;
    /** The reader's permissions in this channel, overwrites included. */
    channelPermissions: PermissionBits | null;
    attention: number;
    onunsavedchange: (hasChanges: boolean) => void;
  }

  let { client, guild, channel, channelPermissions, attention, onunsavedchange }: Props = $props();

  const STATE_ICONS: Record<OverwriteState, IconName> = { deny: "x", inherit: "minus", allow: "check" };
  /** Channel words where the server-wide ones would mislead ("View channels" → "View channel"). */
  const CHANNEL_WORDS: Partial<Record<PermissionKey, { label: string; description: string }>> =
    strings.channelSettings.permissions.channelWords;

  const id = $props.id();
  const words = strings.channelSettings.permissions;
  const manager = $derived(roleManagerOf(guild, client.user?.id));
  const targets = $derived(overwriteTargets(guild, channel));
  const members = $derived(client.membersByGuild.get(guild.id));

  let selectedTargetId = $state<Snowflake | null>(null);
  /** Just added, until the gateway brings its overwrite: nothing else is shown in its place. */
  let addedTargetId = $state<Snowflake | null>(null);
  // A removed target gives way to the first one, `@everyone` at worst; one just added is waited for,
  // so the toggles never edit another target meanwhile.
  const selectedTarget = $derived(
    targets.find((target) => target.id === selectedTargetId) ??
      (selectedTargetId !== null && selectedTargetId === addedTargetId ? null : (targets[0] ?? null)),
  );
  $effect(() => {
    if (addedTargetId !== null && targets.some((target) => target.id === addedTargetId)) {
      addedTargetId = null;
    }
  });
  let edit = $state<OverwriteEdit | null>(null);
  const stored = $derived(selectedTarget ? storedOverwriteOf(channel, selectedTarget.id) : null);
  const draft = $derived(
    edit && stored && selectedTarget && edit.target.id === selectedTarget.id
      ? (rebaseOverwriteEdit(edit, stored)?.draft ?? null)
      : null,
  );
  const shown = $derived(draft ?? stored);
  const inherited = $derived(selectedTarget ? inheritedPermissionsOf(guild, channel, selectedTarget, members) : null);
  const isEditable = $derived(selectedTarget !== null && canEditTarget(guild, manager, selectedTarget));
  const permissionGroups = $derived(channelPermissionGroupsFor(channel.kind));
  const hasLockedPermissions = $derived(
    permissionGroups.some((group) =>
      group.permissions.some((permission) => !canChangeChannelPermission(channelPermissions, permission.bit)),
    ),
  );

  let isAwaitingEcho = $state(false);
  const hasChanges = $derived(draft !== null && !isAwaitingEcho);
  let localAttention = $state(0);
  let busy = $state<"save" | "remove" | null>(null);
  let saveError = $state("");
  let errorMessage = $state("");
  let notice = $state("");
  let isAddDialogOpen = $state(false);

  $effect(() => {
    onunsavedchange(hasChanges);
    return () => onunsavedchange(false);
  });

  // Saved (the gateway's echo), undone, or the target left the list: nothing is left to save.
  $effect(() => {
    if (
      edit &&
      (!targets.some((target) => target.id === edit?.target.id) ||
        rebaseOverwriteEdit(edit, storedOverwriteOf(channel, edit.target.id)) === null)
    ) {
      edit = null;
      isAwaitingEcho = false;
    }
  });

  function member(userId: Snowflake): Member | undefined {
    return members?.find((candidate) => candidate.user.id === userId);
  }

  function targetName(target: OverwriteTarget): string {
    if (target.kind === "role") {
      return guild.roles.find((role) => role.id === target.id)?.name ?? strings.serverSettings.moderationLog.deletedRole;
    }
    const found = member(target.id);
    return found ? displayName(found.user) : strings.serverSettings.moderationLog.formerMember;
  }

  function targetKindWords(target: OverwriteTarget): string {
    if (target.kind === "member") {
      return words.targetKinds.member;
    }
    return target.id === guild.id ? words.targetKinds.everyone : words.targetKinds.role;
  }

  function rowId(targetId: Snowflake): string {
    return `${id}-target-${targetId}`;
  }

  function select(target: OverwriteTarget) {
    if (target.id === selectedTarget?.id) {
      return;
    }
    if (hasChanges) {
      localAttention += 1;
      return;
    }
    selectedTargetId = target.id;
    edit = null;
    errorMessage = "";
    notice = "";
  }

  function change(next: OverwriteBits) {
    if (!selectedTarget || !stored || !isEditable) {
      return;
    }
    edit = { target: selectedTarget, base: stored, draft: next };
    isAwaitingEcho = false;
    saveError = "";
    notice = "";
  }

  async function save() {
    if (!selectedTarget || !draft || !hasChanges || busy) {
      return;
    }
    busy = "save";
    saveError = "";
    try {
      await client.setPermissionOverwrite(channel.id, { ...selectedTarget, ...draft });
      // The edit stays until the gateway brings the saved overwrite, which ends it.
      isAwaitingEcho = true;
      notice = strings.serverSettings.unsaved.saved;
    } catch (error) {
      saveError = describeError(error, words.saveFailed);
    } finally {
      busy = null;
    }
  }

  async function remove(target: OverwriteTarget) {
    if (busy) {
      return;
    }
    busy = "remove";
    errorMessage = "";
    try {
      await client.deletePermissionOverwrite(channel.id, target.id);
      edit = null;
      // `@everyone` always stays: it is shown and takes focus, whatever the list's order.
      selectedTargetId = guild.id;
      document.getElementById(rowId(guild.id))?.focus();
    } catch (error) {
      errorMessage = describeError(error, words.removeFailed);
    } finally {
      busy = null;
    }
  }
</script>

<!-- A role's colour dot in a disc, or a member's avatar, at the list's size or the head's. -->
{#snippet targetMark(target: OverwriteTarget, isLarge: boolean, isSelected: boolean)}
  {@const discSize = isLarge ? "--mw-component-channel-settings-target-disc-size-large" : "--mw-component-channel-settings-target-disc-size"}
  {#if target.kind === "role"}
    {@const color = guild.roles.find((role) => role.id === target.id)?.color ?? NO_ROLE_COLOR}
    <span
      aria-hidden="true"
      class={[
        "grid shrink-0 place-items-center rounded-full transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard)",
        isSelected
          ? "bg-(--mw-component-channel-settings-target-disc-background-selected)"
          : "bg-(--mw-component-channel-settings-target-disc-background)",
      ]}
      style:width="var({discSize})"
      style:height="var({discSize})"
    >
      <span
        class={[
          "rounded-full",
          isLarge ? "size-(--mw-component-channel-settings-target-dot-size-large)" : "size-(--mw-component-channel-settings-target-dot-size)",
          color === NO_ROLE_COLOR && "bg-(--mw-component-roles-neutral-color)",
        ]}
        style:background-color={color === NO_ROLE_COLOR ? undefined : roleColorHex(color)}
      ></span>
    </span>
  {:else}
    {@const found = member(target.id)}
    {#if found}
      <Avatar user={found.user} sizeToken={discSize} />
    {:else}
      <span
        aria-hidden="true"
        class="shrink-0 rounded-full bg-(--mw-component-roles-neutral-color)"
        style:width="var({discSize})"
        style:height="var({discSize})"
      ></span>
    {/if}
  {/if}
{/snippet}

<div class="flex flex-1 flex-col">
  <p class="type-body text-(--mw-component-settings-body-text)">{words.intro(channel.name)}</p>
  <Button
    variant="primary"
    icon="plus"
    isFullWidth
    class="mt-(--mw-component-settings-action-gap)"
    isDisabled={busy !== null}
    aria-haspopup="dialog"
    onclick={() => {
      if (hasChanges) {
        localAttention += 1;
      } else {
        isAddDialogOpen = true;
      }
    }}
  >
    {words.add}
  </Button>
  <div role="alert" class="contents">
    {#if errorMessage}
      <p class="mt-(--mw-component-settings-action-gap) flex gap-(--mw-component-settings-error-icon-gap) type-body text-(--mw-component-roles-error-text)">
        <Icon name="warning-circle" class="size-(--mw-component-settings-error-icon-size) shrink-0" />
        <span>{errorMessage}</span>
      </p>
    {/if}
  </div>

  <div class="mt-(--mw-component-settings-page-title-gap) flex flex-wrap items-start gap-(--mw-component-roles-list-gap)">
    <div class="flex min-w-0 flex-[1_1_var(--mw-component-roles-list-width)] flex-col">
      <div class="flex items-center gap-(--mw-component-channel-settings-list-title-gap)">
        <h3 id="{id}-list-title" class="type-category text-(--mw-component-settings-section-label-text)">{words.targets}</h3>
        <span aria-hidden="true" class="mw-settings-rule flex-1"></span>
      </div>
      <ul
        aria-labelledby="{id}-list-title"
        class="mt-(--mw-component-settings-section-label-gap) flex flex-col gap-(--mw-component-channel-settings-card-spacing) pb-(--mw-component-channel-row-pill-lip-height)"
      >
        {#each targets as target (target.id)}
          {@const isSelected = target.id === selectedTarget?.id}
          {@const isLocked = !canEditTarget(guild, manager, target)}
          {@const name = targetName(target)}
          {@const overridden = overriddenCountOf(isSelected && shown ? shown : storedOverwriteOf(channel, target.id))}
          <li>
            <button
              id={rowId(target.id)}
              type="button"
              aria-current={isSelected ? "true" : undefined}
              aria-label={isLocked
                ? words.lockedTargetRow(
                    [name, targetKindWords(target), overridden > 0 ? words.setCount(overridden) : ""]
                      .filter(Boolean)
                      .join(", "),
                  )
                : undefined}
              class={[pillRowClasses(isSelected, false, false), "font-bold pointer-coarse:min-h-(--mw-size-hit-web-min)"]}
              onclick={() => select(target)}
            >
              {@render targetMark(target, false, isSelected)}
              <!-- The count rides on the second line, so the name keeps the pill's whole width. -->
              <span class="flex min-w-0 flex-1 flex-col gap-(--mw-component-channel-settings-target-text-gap) break-words">
                <span>{name}</span>
                <span class="flex flex-wrap items-center gap-(--mw-component-channel-settings-target-text-gap)">
                  <span
                    class={[
                      "me-(--mw-component-channel-settings-list-title-gap) type-body-sm",
                      isSelected
                        ? "text-(--mw-component-channel-settings-target-subtitle-text-selected)"
                        : "text-(--mw-component-channel-settings-target-subtitle-text)",
                    ]}
                  >
                    {targetKindWords(target)}
                  </span>
                  {#if overridden > 0}
                    <span
                      class={[
                        "grid h-(--mw-component-server-settings-count-height) place-items-center rounded-full px-(--mw-component-server-settings-count-padding-inline) type-badge whitespace-nowrap",
                        isSelected
                          ? "bg-(--mw-component-server-settings-selected-count-background) text-(--mw-component-server-settings-selected-text)"
                          : "bg-(--mw-component-server-settings-count-background) text-(--mw-component-server-settings-count-text)",
                      ]}
                    >
                      {words.setCount(overridden)}
                    </span>
                  {/if}
                </span>
              </span>
              {#if isLocked}
                <Icon name="lock" class="size-(--mw-component-roles-row-lock-icon-size) shrink-0 text-(--mw-component-roles-row-lock-icon)" />
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    </div>

    {#if selectedTarget && shown}
      {@const selectedName = targetName(selectedTarget)}
      <div
        class="flex min-w-0 flex-[3_1_var(--mw-component-profile-popover-width)] flex-col gap-(--mw-component-roles-editor-gap)"
        aria-busy={busy !== null}
      >
        <div class="flex flex-wrap items-center gap-(--mw-component-settings-account-button-gap)">
          <div class="me-auto flex min-w-0 flex-1 items-center gap-(--mw-component-channel-row-pill-icon-gap)">
            {@render targetMark(selectedTarget, true, false)}
            <div class="flex min-w-0 flex-col gap-(--mw-component-channel-settings-target-text-gap)">
              <h3 class="break-words type-heading-lg text-(--mw-component-settings-page-title-text)">{selectedName}</h3>
              {#if selectedTarget.id === guild.id}
                <p class="type-body text-(--mw-component-channel-settings-target-subtitle-text)">{words.everyoneNote}</p>
              {/if}
            </div>
          </div>
          {#if canRemoveOverwrite(guild, manager, channelPermissions, channel, selectedTarget)}
            <Button
              variant="ghost"
              aria-label={words.removeLabel(selectedName)}
              isDisabled={busy !== null}
              onclick={() => void remove(selectedTarget)}
            >
              {busy === "remove" ? words.removing : words.remove}
            </Button>
          {/if}
        </div>

        {#if !isEditable}
          <p class="flex gap-(--mw-component-settings-error-icon-gap) type-body text-(--mw-component-roles-note-text)">
            <Icon name="lock" class="size-(--mw-component-settings-error-icon-size) shrink-0" />
            <span>{words.lockedTarget}</span>
          </p>
        {:else if hasLockedPermissions}
          <p id="{id}-locked-permissions" class="flex gap-(--mw-component-settings-error-icon-gap) type-body text-(--mw-component-roles-note-text)">
            <Icon name="lock" class="size-(--mw-component-settings-error-icon-size) shrink-0" />
            <span>{words.lockedPermissions}</span>
          </p>
        {/if}

        {#each permissionGroups as group (group.group)}
          <section aria-labelledby="{id}-group-{group.group}">
            <div class="flex items-center gap-(--mw-component-channel-settings-list-title-gap)">
              <h4 id="{id}-group-{group.group}" class="type-button text-(--mw-component-channel-settings-group-title-text)">
                {strings.serverSettings.roles.groups[group.group]}
              </h4>
              <span aria-hidden="true" class="mw-settings-rule flex-1"></span>
            </div>
            <ul class="mt-(--mw-component-channel-settings-card-spacing) flex flex-col gap-(--mw-component-channel-settings-card-spacing) pb-(--mw-component-server-settings-card-lip-height)">
              {#each group.permissions as permission (permission.key)}
                {@const permissionWords = CHANNEL_WORDS[permission.key] ?? strings.serverSettings.permissions[permission.key]}
                {@const isPermissionLocked = !isEditable || !canChangeChannelPermission(channelPermissions, permission.bit)}
                {@const current = overwriteStateOf(shown, permission.bit)}
                <li
                  class="mw-settings-card flex flex-wrap items-center gap-(--mw-component-channel-settings-card-gap) py-(--mw-component-channel-settings-card-padding-block) ps-(--mw-component-channel-settings-card-padding-start) pe-(--mw-component-channel-settings-card-padding-end)"
                >
                  <div class="min-w-0 flex-[1_1_var(--mw-component-roles-list-width)]">
                    <p id="{id}-permission-{permission.key}" class="break-words type-heading-md text-(--mw-component-roles-permission-label-text)">
                      {permissionWords.label}
                    </p>
                    <p id="{id}-permission-{permission.key}-description" class="type-body text-(--mw-component-roles-permission-description-text)">
                      {permissionWords.description}
                    </p>
                    {#if inherited !== null}
                      {@const isInheritedAllowed = (inherited & permission.bit) !== 0n}
                      <p
                        id="{id}-permission-{permission.key}-inherited"
                        class="mt-(--mw-component-channel-settings-inherited-chip-margin-top) inline-flex rounded-full bg-(--mw-component-channel-settings-inherited-chip-background) px-(--mw-component-channel-settings-inherited-chip-padding-inline) py-(--mw-component-channel-settings-inherited-chip-padding-block) type-badge text-(--mw-component-channel-settings-inherited-chip-text)"
                      >
                        <span>
                          {words.inherited.before}<span
                            class={isInheritedAllowed
                              ? "text-(--mw-component-channel-settings-inherited-chip-allowed-text)"
                              : "text-(--mw-component-channel-settings-inherited-chip-denied-text)"}
                            >{isInheritedAllowed ? words.inherited.allowed : words.inherited.denied}</span
                          >{words.inherited.after}
                        </span>
                      </p>
                    {/if}
                  </div>
                  <!-- Native radios: arrow keys move between the three, the group is read with its permission. -->
                  <div
                    role="radiogroup"
                    aria-labelledby="{id}-permission-{permission.key}"
                    aria-describedby={[
                      `${id}-permission-${permission.key}-description`,
                      inherited !== null ? `${id}-permission-${permission.key}-inherited` : "",
                      isEditable && isPermissionLocked ? `${id}-locked-permissions` : "",
                    ].filter(Boolean).join(" ")}
                    class={["mw-tri", isPermissionLocked && "opacity-(--mw-component-switch-disabled-opacity)"]}
                  >
                    {#each OVERWRITE_STATES as state (state)}
                      {@const isChosen = current === state}
                      <label
                        data-chosen={isChosen ? state : undefined}
                        data-locked={isPermissionLocked || undefined}
                        class="mw-tri-option type-button has-[:focus-visible]:focus-ring-inset pointer-coarse:min-h-(--mw-size-hit-web-min)"
                      >
                        <input
                          type="radio"
                          class="sr-only"
                          name="{id}-{permission.key}"
                          value={state}
                          checked={isChosen}
                          disabled={isPermissionLocked}
                          onchange={() => change(withOverwriteState(shown, permission.bit, state))}
                        />
                        <Icon name={STATE_ICONS[state]} class="size-(--mw-component-permission-toggle-option-icon-size) shrink-0" />
                        <span>{words.states[state]}</span>
                      </label>
                    {/each}
                  </div>
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      </div>
    {/if}
  </div>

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

{#if isAddDialogOpen}
  <AddOverwriteTargetDialog
    {client}
    {guild}
    {channel}
    {manager}
    members={members ?? null}
    onclose={() => (isAddDialogOpen = false)}
    onadded={(target) => {
      selectedTargetId = target.id;
      addedTargetId = target.id;
      isAddDialogOpen = false;
    }}
  />
{/if}
