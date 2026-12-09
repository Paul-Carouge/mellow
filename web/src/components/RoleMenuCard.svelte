<script lang="ts">
  import { strings } from "../i18n";
  import type { CustomEmoji, Role, RoleMenu, Snowflake } from "../lib/protocol";
  import Button from "./Button.svelte";
  import CustomEmojiImage from "./CustomEmojiImage.svelte";
  import { reactionAppearance } from "./custom-emoji";
  import Icon from "./Icon.svelte";
  import { MESSAGE_CARD_CHIP_CLASS, MESSAGE_CARD_CLASS } from "./message-card";
  import MessageCardHeading from "./MessageCardHeading.svelte";
  import { knownRoleMenuMode } from "./role-menu-form";
  import { roleColorHex } from "./server-access";

  // A role menu in a message (ADR-0069, `component.role-menu.*`): the raised card, its people glyph
  // and title with the mode in a chip ("Closed" with a lock once closed), the description, then one
  // pill per role that wraps to the next line. A pill is a toggle button: a role the reader holds is
  // apricot on its lip with a check, one they can take a hollow in the card with a plus on the
  // role's colour. A click shows its pill where it goes at once; a refusal puts it back and says why
  // under the roles. The footer says how the menu works and, for managers, edits, closes or
  // reopens it (design/mockups/soft-anime-role-menu.html).
  interface Props {
    roleMenu: RoleMenu;
    /** Still in the outbox: shown as it will arrive, nothing to press yet. */
    isPending?: boolean;
    /** The roles the reader knows (`MellowClient.knownRoles`): options whose role is gone are left out. */
    roles: ReadonlyMap<Snowflake, Role>;
    /** The reader's roles in the menu's server. */
    heldRoleIds: readonly Snowflake[];
    customEmojis: ReadonlyMap<Snowflake, CustomEmoji>;
    /** "Manage roles" in the menu's server. */
    canManage: boolean;
    /** Resolves `null` once the instance took the change, else the sentence saying why not. */
    ontake?: (roleId: Snowflake, isTaken: boolean) => Promise<string | null>;
    onedit?: () => void;
    onsetclosed?: (isClosed: boolean) => void;
  }

  let {
    roleMenu,
    isPending = false,
    roles,
    heldRoleIds,
    customEmojis,
    canManage,
    ontake,
    onedit,
    onsetclosed,
  }: Props = $props();

  const id = $props.id();
  const isClosed = $derived(roleMenu.is_closed === true);
  // A newer server's mode: shown, never clicked, never edited (ADR-0069).
  const mode = $derived(knownRoleMenuMode(roleMenu.mode));
  const isUnknownMode = $derived(mode === "unknown");
  const options = $derived(roleMenu.options.filter((option) => roles.has(option.role_id)));
  /** The click waiting for the instance: its pill shows where it goes, and is not pressed again meanwhile. */
  let asked = $state<{ roleId: Snowflake; isTaken: boolean } | null>(null);
  let refusal = $state("");

  function isShownTaken(roleId: Snowflake): boolean {
    if (asked?.roleId === roleId) {
      return asked.isTaken;
    }
    // Taking a role in a one-at-a-time menu gives back the others.
    if (asked?.isTaken && mode === "single") {
      return false;
    }
    return heldRoleIds.includes(roleId);
  }

  /** Taken for good: a verification menu never gives a role back. */
  function isKeptForGood(roleId: Snowflake): boolean {
    return mode === "verification" && heldRoleIds.includes(roleId);
  }

  async function press(roleId: Snowflake) {
    if (isPending || isClosed || isUnknownMode || asked !== null || isKeptForGood(roleId) || !ontake) {
      return;
    }
    const isTaken = !heldRoleIds.includes(roleId);
    asked = { roleId, isTaken };
    refusal = "";
    try {
      refusal = (await ontake(roleId, isTaken)) ?? "";
    } finally {
      asked = null;
    }
  }
</script>

<section
  aria-labelledby="{id}-title"
  class="mt-3xs mb-(--mw-component-message-card-lip-height) max-w-(--mw-component-role-menu-max-width) {MESSAGE_CARD_CLASS}"
>
  <MessageCardHeading id="{id}-title" icon="users" title={roleMenu.title}>
    {#snippet trailing()}
      <span class={MESSAGE_CARD_CHIP_CLASS}>
        {#if isClosed}
          <Icon name="lock" class="size-(--mw-component-message-card-chip-icon-size)" />
          {strings.roleMenus.closed}
        {:else}
          {strings.roleMenus.modes[mode]}
        {/if}
      </span>
    {/snippet}
  </MessageCardHeading>

  {#if roleMenu.description}
    <p
      class="type-body break-words whitespace-pre-line text-(--mw-component-role-menu-description-text)"
    >{roleMenu.description}</p>
  {/if}

  {#if options.length === 0}
    <p class="type-body-sm text-(--mw-component-role-menu-hint-text)">{strings.roleMenus.noRoleLeft}</p>
  {:else}
    <ul aria-labelledby="{id}-title" class="flex flex-wrap gap-(--mw-component-role-menu-options-gap)">
      {#each options as option (option.role_id)}
        {@const role = roles.get(option.role_id)}
        {@const isTaken = isShownTaken(option.role_id)}
        {@const isKept = isKeptForGood(option.role_id)}
        {@const isAsked = asked?.roleId === option.role_id}
        {@const isInert = isPending || isClosed || isUnknownMode || isKept || !ontake}
        {@const appearance = option.emoji ? reactionAppearance(option.emoji, customEmojis) : null}
        {@const hasColor = role !== undefined && role.color !== 0}
        <li class="flex max-w-full">
          <button
            type="button"
            aria-pressed={isTaken}
            aria-disabled={isInert || isAsked || undefined}
            aria-busy={isAsked || undefined}
            aria-describedby={isKept ? `${id}-kept` : `${id}-hint`}
            title={isKept ? strings.roleMenus.takenForGood : undefined}
            class={[
              "group/pill flex min-h-(--mw-component-role-menu-option-min-height) max-w-full min-w-0 items-center gap-(--mw-component-role-menu-option-inner-gap) rounded-(--mw-component-role-menu-option-radius) ps-(--mw-component-role-menu-option-padding-inline-start) pe-(--mw-component-role-menu-option-padding-inline-end) py-(--mw-component-role-menu-option-padding-block) text-start transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) focus-visible:focus-ring",
              isTaken
                ? "bg-(--mw-component-role-menu-option-taken-background) text-(--mw-component-role-menu-option-taken-text) shadow-[0_var(--mw-component-role-menu-option-lip-height)_0_0_var(--mw-component-role-menu-option-taken-lip)]"
                : "bg-(--mw-component-role-menu-option-background) text-(--mw-component-role-menu-option-text) shadow-[inset_0_var(--mw-component-message-card-well-inset-height)_0_0_var(--mw-component-message-card-well-inset)]",
              !isInert && !isAsked && "cursor-pointer",
              !isInert &&
                !isAsked &&
                (isTaken
                  ? "hover:bg-(--mw-component-role-menu-option-taken-background-hover)"
                  : "hover:bg-(--mw-component-role-menu-option-background-hover)"),
              isInert && "cursor-default",
              isAsked && "cursor-progress",
              isInert && !isPending && "opacity-(--mw-component-role-menu-option-disabled-opacity)",
            ]}
            onclick={() => void press(option.role_id)}
          >
            <span
              aria-hidden="true"
              class={[
                "grid size-(--mw-component-role-menu-mark-size) shrink-0 place-items-center rounded-full",
                isTaken
                  ? "bg-(--mw-component-role-menu-mark-taken-background) text-(--mw-component-role-menu-mark-taken-glyph)"
                  : "text-(--mw-component-role-menu-mark-glyph)",
                !isTaken && !hasColor && "bg-(--mw-component-role-menu-mark-background)",
              ]}
              style:background-color={!isTaken && hasColor && role ? roleColorHex(role.color) : undefined}
            >
              <Icon name={isTaken ? "check" : "plus"} class="size-(--mw-component-role-menu-mark-glyph-size)" />
            </span>
            {#if appearance?.kind === "unicode"}
              <span aria-hidden="true" class="shrink-0 text-(length:--mw-component-role-menu-emoji-size) leading-none">{appearance.emoji}</span>
            {:else if appearance?.kind === "custom"}
              <CustomEmojiImage emoji={appearance.emoji} class="size-(--mw-component-role-menu-emoji-size) shrink-0" isDecorative />
            {/if}
            <span class="min-w-0 type-message font-bold break-words">{option.label}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <div role="alert" class="contents">
    {#if refusal}
      <p class="flex items-center gap-2xs type-body-sm font-bold text-(--mw-component-composer-error-text)">
        <Icon name="warning-circle" class="size-(--mw-component-message-card-chip-icon-size) shrink-0" />
        <span>{refusal}</span>
      </p>
    {/if}
  </div>

  <div class="flex flex-wrap items-center justify-between gap-x-sm gap-y-2xs">
    <p id="{id}-hint" class="basis-full type-body-sm text-(--mw-component-role-menu-hint-text)">
      {isClosed ? strings.roleMenus.closedHint : strings.roleMenus.hints[mode]}
    </p>
    <span id="{id}-kept" hidden>{strings.roleMenus.takenForGood}</span>
    {#if canManage && !isPending && !isUnknownMode}
      <div class="ms-auto flex flex-wrap gap-x-sm gap-y-2xs">
        <Button variant="dark" size="small" icon="pencil-simple" onclick={() => onedit?.()}>{strings.roleMenus.edit}</Button>
        <Button variant="dark" size="small" icon="lock" onclick={() => onsetclosed?.(!isClosed)}>
          {isClosed ? strings.roleMenus.reopen : strings.roleMenus.close}
        </Button>
      </div>
    {/if}
  </div>
</section>
