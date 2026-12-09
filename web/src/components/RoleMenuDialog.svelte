<script lang="ts">
  import { tick, untrack } from "svelte";

  import { strings } from "../i18n";
  import {
    type CustomEmoji,
    type Guild,
    MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH,
    MAXIMUM_ROLE_MENU_OPTIONS,
    MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH,
    MAXIMUM_ROLE_MENU_TITLE_LENGTH,
    type NewRoleMenu,
    type RoleMenu,
    type RoleMenuMode,
    type Snowflake,
    customEmojiReactionKey,
  } from "../lib/protocol";
  import { reactionKey } from "../lib/reactions";
  import Button from "./Button.svelte";
  import ChoiceOption from "./ChoiceOption.svelte";
  import CustomEmojiImage from "./CustomEmojiImage.svelte";
  import { reactionAppearance } from "./custom-emoji";
  import EmojiPicker from "./EmojiPicker.svelte";
  import Icon from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import ModalDialog from "./ModalDialog.svelte";
  import { characterCount } from "./poll-form";
  import {
    type RoleMenuDraft,
    addedOptionDraft,
    hasRoleMenuDraftProblems,
    labelAfterRoleChange,
    newRoleMenuOf,
    roleMenuDraftOf,
    roleMenuDraftProblems,
    rolesOfferedInRow,
  } from "./role-menu-form";
  import {
    NO_ROLE_COLOR,
    canGrantWithoutModeration,
    roleColorHex,
    roleManagerOf,
    rolesGrantableWithoutModeration,
  } from "./server-settings";

  // Creating a role menu from the "/" menu, or editing one from its card (ADR-0069): a title, an
  // optional description, how roles are taken, then up to 20 roles, each with its label (the role's
  // name to start with) and an optional emoji from the composer's picker. Only roles the writer may
  // hand out without moderation are offered. Problems are said once "Send" or "Save" is pressed,
  // except a too long text, said as it is typed.
  interface Props {
    /** The menu being edited; `null` to create one. */
    roleMenu: RoleMenu | null;
    guild: Guild;
    userId: Snowflake | undefined;
    customEmojis: ReadonlyMap<Snowflake, CustomEmoji>;
    /** Narrow pages: the emoji picker opens as a sheet. */
    isCompact: boolean;
    onsend: (roleMenu: NewRoleMenu) => void;
    onclose: () => void;
    fallbackFocus: () => void;
  }

  let { roleMenu, guild, userId, customEmojis, isCompact, onsend, onclose, fallbackFocus }: Props = $props();

  const MODES: readonly RoleMenuMode[] = ["multiple", "single", "verification"];
  const FIELD_CLASS =
    "flex h-(--mw-component-text-field-height) min-w-0 items-center gap-xs rounded-(--mw-component-text-field-radius) border-(length:--mw-component-text-field-border-width) border-(--mw-component-text-field-border) bg-(--mw-component-text-field-background) px-(--mw-component-text-field-padding-inline) focus-within:focus-ring has-[[aria-invalid=true]]:border-(--mw-component-dialog-error-text)";
  const INPUT_CLASS =
    "h-full min-w-0 flex-1 bg-transparent type-body-lg text-(--mw-component-text-field-text) outline-none placeholder:text-(--mw-component-text-field-placeholder)";

  const id = $props.id();
  const manager = $derived(roleManagerOf(guild, userId));
  const knownRoles = $derived(new Map(guild.roles.map((role) => [role.id, role])));
  const grantable = $derived(rolesGrantableWithoutModeration(guild, manager));
  // The menu as it was when the dialog opened: a later event does not move what is being typed.
  const draft = $state<RoleMenuDraft>(
    untrack(() => roleMenuDraftOf(roleMenu, new Set(guild.roles.map((role) => role.id)), grantable)),
  );
  let nextOptionKey = untrack(() => draft.options.length);
  /** The chosen mode as the radios give it, read back as a mode when sending. */
  let modeChoice = $state<string>(untrack(() => draft.mode));
  let hasTriedSending = $state(false);
  let optionList = $state<HTMLElement | null>(null);
  let emojiButtons = $state<Record<number, HTMLButtonElement>>({});
  /** The row whose emoji picker is open. */
  let pickerRowKey = $state<number | null>(null);
  const pickerAnchor = $derived(pickerRowKey === null ? null : (emojiButtons[pickerRowKey] ?? null));

  const problems = $derived(
    roleMenuDraftProblems(draft, (roleId) => {
      const role = knownRoles.get(roleId);
      return role !== undefined && canGrantWithoutModeration(manager, role, guild.id);
    }),
  );
  const titleMessage = $derived(
    problems.title === "tooLong"
      ? strings.polls.textTooLong(MAXIMUM_ROLE_MENU_TITLE_LENGTH)
      : problems.title === "empty" && hasTriedSending
        ? strings.roleMenus.titleEmpty
        : "",
  );
  const descriptionMessage = $derived(
    problems.isDescriptionTooLong ? strings.polls.textTooLong(MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH) : "",
  );
  const optionsMessage = $derived(problems.hasNoOption && hasTriedSending ? strings.roleMenus.tooFewRoles : "");
  const canAddOption = $derived(addedOptionDraft(draft, grantable, nextOptionKey) !== null);

  function optionMessage(index: number): string {
    const problem = problems.options[index];
    if (!problem) {
      return "";
    }
    if (problem.isRoleNotGrantable) {
      return strings.roleMenus.roleNotGrantable;
    }
    if (problem.isRoleRepeated) {
      return strings.roleMenus.roleRepeated;
    }
    if (problem.label === "tooLong") {
      return strings.polls.textTooLong(MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH);
    }
    return problem.label === "empty" && hasTriedSending ? strings.roleMenus.labelEmpty : "";
  }

  function rowSelects(): HTMLSelectElement[] {
    return [...(optionList?.querySelectorAll<HTMLSelectElement>("select") ?? [])];
  }

  async function addOption() {
    const added = addedOptionDraft(draft, grantable, nextOptionKey);
    if (!added) {
      return;
    }
    nextOptionKey += 1;
    draft.options.push(added);
    await tick();
    rowSelects().at(-1)?.focus();
  }

  async function removeOption(index: number) {
    draft.options.splice(index, 1);
    await tick();
    const selects = rowSelects();
    (selects[index] ?? selects[index - 1])?.focus();
  }

  function changeRole(index: number, roleId: Snowflake) {
    const option = draft.options[index];
    const next = knownRoles.get(roleId);
    if (!option || !next) {
      return;
    }
    option.label = labelAfterRoleChange(option.label, knownRoles.get(option.roleId)?.name, next.name);
    option.roleId = roleId;
  }

  function pickEmoji(emoji: string | CustomEmoji) {
    const key = pickerRowKey;
    const option = draft.options.find((candidate) => candidate.key === key);
    if (option) {
      option.emoji = typeof emoji === "string" ? reactionKey(emoji) : customEmojiReactionKey(emoji);
    }
    pickerRowKey = null;
    if (key !== null) {
      emojiButtons[key]?.focus();
    }
  }

  async function removeEmoji(key: number) {
    const option = draft.options.find((candidate) => candidate.key === key);
    if (option) {
      option.emoji = null;
    }
    await tick();
    emojiButtons[key]?.focus();
  }

  async function send() {
    if (hasRoleMenuDraftProblems(problems)) {
      hasTriedSending = true;
      await tick();
      const firstOptionWithProblem = problems.options.findIndex(
        (option) => option.isRoleNotGrantable || option.isRoleRepeated || option.label !== null,
      );
      if (problems.title !== null) {
        document.getElementById(`${id}-title`)?.focus();
      } else if (problems.isDescriptionTooLong) {
        document.getElementById(`${id}-description`)?.focus();
      } else if (firstOptionWithProblem >= 0) {
        const option = problems.options[firstOptionWithProblem];
        const key = draft.options[firstOptionWithProblem]?.key;
        document.getElementById(option?.label !== null ? `${id}-label-${key}` : `${id}-role-${key}`)?.focus();
      } else {
        document.getElementById(`${id}-add`)?.focus();
      }
      return;
    }
    const mode = MODES.find((candidate) => candidate === modeChoice) ?? draft.mode;
    onsend(newRoleMenuOf({ ...$state.snapshot(draft), mode }));
  }
</script>

{#snippet counter(fieldId: string, used: number, maximum: number)}
  <span
    id="{fieldId}-count"
    class={[
      "shrink-0 type-body-sm tabular-nums",
      used > maximum ? "text-(--mw-component-dialog-error-text)" : "text-(--mw-component-text-field-helper-text)",
    ]}
    ><span aria-hidden="true">{strings.polls.charactersUsed(used, maximum)}</span><span class="sr-only"
      >{strings.polls.charactersUsedSpoken(used, maximum)}</span
    ></span
  >
{/snippet}

{#snippet fieldMessage(fieldId: string, message: string)}
  <!-- Kept in the page, so a message that appears is announced. -->
  <p id="{fieldId}-message" role="status" class="type-body-sm text-(--mw-component-dialog-error-text) empty:hidden">{message}</p>
{/snippet}

<ModalDialog
  title={roleMenu ? strings.roleMenus.editTitle : strings.roleMenus.create}
  subtitle={strings.roleMenus.createSubtitle}
  submitLabel={roleMenu ? strings.roleMenus.save : strings.roleMenus.send}
  {onclose}
  onsubmit={() => void send()}
  {fallbackFocus}
>
  <div class="flex flex-col gap-(--mw-component-text-field-label-gap)">
    <div class="flex items-baseline justify-between gap-xs">
      <label for="{id}-title" class="type-category text-(--mw-component-text-field-label-text)">{strings.roleMenus.title}</label>
      {@render counter(`${id}-title`, characterCount(draft.title), MAXIMUM_ROLE_MENU_TITLE_LENGTH)}
    </div>
    <div class={FIELD_CLASS}>
      <input
        id="{id}-title"
        bind:value={draft.title}
        class={INPUT_CLASS}
        placeholder={strings.roleMenus.titlePlaceholder}
        autocomplete="off"
        aria-invalid={titleMessage !== "" || undefined}
        aria-describedby="{id}-title-count {id}-title-message"
        data-initial-focus=""
      />
    </div>
    {@render fieldMessage(`${id}-title`, titleMessage)}
  </div>

  <div class="flex flex-col gap-(--mw-component-text-field-label-gap)">
    <div class="flex items-baseline justify-between gap-xs">
      <label for="{id}-description" class="type-category text-(--mw-component-text-field-label-text)">{strings.roleMenus.description}</label>
      {@render counter(`${id}-description`, characterCount(draft.description), MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH)}
    </div>
    <textarea
      id="{id}-description"
      bind:value={draft.description}
      rows="3"
      aria-invalid={descriptionMessage !== "" || undefined}
      aria-describedby="{id}-description-hint {id}-description-count {id}-description-message"
      class="block w-full resize-y rounded-(--mw-component-choice-radius) border-(length:--mw-component-text-field-border-width) border-(--mw-component-text-field-border) bg-(--mw-component-text-field-background) px-(--mw-component-text-field-padding-inline) py-xs type-body-lg text-(--mw-component-text-field-text) outline-none focus-visible:focus-ring aria-invalid:border-(--mw-component-dialog-error-text)"
    ></textarea>
    <p id="{id}-description-hint" class="type-body-sm text-(--mw-component-text-field-helper-text)">{strings.roleMenus.descriptionHint}</p>
    {@render fieldMessage(`${id}-description`, descriptionMessage)}
  </div>

  <fieldset class="flex min-w-0 flex-col gap-(--mw-component-text-field-helper-gap)">
    <legend class="mb-(--mw-component-text-field-label-gap) type-category text-(--mw-component-text-field-label-text)">
      {strings.roleMenus.mode}
    </legend>
    {#each MODES as mode (mode)}
      <ChoiceOption
        name="{id}-mode"
        value={mode}
        bind:group={modeChoice}
        label={strings.roleMenus.modes[mode]}
        description={strings.roleMenus.modeDescriptions[mode]}
      />
    {/each}
  </fieldset>

  <fieldset class="flex min-w-0 flex-col gap-(--mw-component-text-field-label-gap)">
    <legend class="mb-(--mw-component-text-field-label-gap) type-category text-(--mw-component-text-field-label-text)">
      {strings.roleMenus.roles}
    </legend>
    <ol bind:this={optionList} class="flex flex-col gap-sm">
      {#each draft.options as option, index (option.key)}
        {@const message = optionMessage(index)}
        {@const offered = rolesOfferedInRow(draft, index, grantable, knownRoles)}
        {@const appearance = option.emoji ? reactionAppearance(option.emoji, customEmojis) : null}
        {@const shownRole = knownRoles.get(option.roleId)}
        <li class="flex flex-col gap-2xs">
          <div class="flex items-center gap-2xs">
            <div class="relative min-w-0 flex-1">
              <span
                aria-hidden="true"
                class={[
                  "pointer-events-none absolute start-(--mw-component-text-field-padding-inline) top-1/2 size-(--mw-component-server-settings-chip-dot-size) -translate-y-1/2 rounded-full",
                  (shownRole?.color ?? NO_ROLE_COLOR) === NO_ROLE_COLOR && "bg-(--mw-component-roles-neutral-color)",
                ]}
                style:background-color={shownRole && shownRole.color !== NO_ROLE_COLOR ? roleColorHex(shownRole.color) : undefined}
              ></span>
              <select
                id="{id}-role-{option.key}"
                aria-label={strings.roleMenus.role(index + 1)}
                aria-invalid={problems.options[index]?.isRoleNotGrantable || problems.options[index]?.isRoleRepeated || undefined}
                aria-describedby="{id}-option-{option.key}-message"
                class="h-(--mw-component-text-field-height) w-full cursor-pointer appearance-none rounded-(--mw-component-text-field-radius) border-(length:--mw-component-text-field-border-width) border-(--mw-component-text-field-border) bg-(--mw-component-text-field-background) ps-[calc(2*var(--mw-component-text-field-padding-inline)_+_var(--mw-component-server-settings-chip-dot-size))] pe-[calc(2*var(--mw-component-text-field-padding-inline)_+_var(--mw-component-text-field-icon-size))] type-body-lg text-(--mw-component-text-field-text) focus-visible:focus-ring aria-invalid:border-(--mw-component-dialog-error-text)"
                onchange={(event) => changeRole(index, event.currentTarget.value)}
              >
                {#each offered as role (role.id)}
                  <option value={role.id} selected={role.id === option.roleId}>{role.name}</option>
                {/each}
              </select>
              <Icon
                name="caret-down"
                class="pointer-events-none absolute end-(--mw-component-text-field-padding-inline) top-1/2 size-(--mw-component-text-field-icon-size) -translate-y-1/2 text-(--mw-component-invite-select-icon)"
              />
            </div>
            <IconButton
              icon="x"
              label={strings.roleMenus.removeRole(index + 1)}
              class="size-(--mw-size-hit-web-min) text-(--mw-component-text-field-icon) hover:bg-state-hover hover:text-(--mw-component-text-field-icon-hover) focus-visible:focus-ring"
              iconClass="size-(--mw-component-text-field-icon-size)"
              onclick={() => void removeOption(index)}
            />
          </div>
          <div class="flex items-center gap-2xs">
            <button
              bind:this={emojiButtons[option.key]}
              type="button"
              aria-haspopup="dialog"
              aria-expanded={pickerRowKey === option.key}
              aria-label={appearance
                ? strings.roleMenus.changeEmoji(index + 1, appearance.label)
                : strings.roleMenus.chooseEmoji(index + 1)}
              title={appearance ? appearance.label : strings.roleMenus.chooseEmoji(index + 1)}
              class="grid size-(--mw-component-text-field-height) shrink-0 place-items-center rounded-full border-(length:--mw-component-text-field-border-width) border-(--mw-component-text-field-border) bg-(--mw-component-text-field-background) text-(--mw-component-text-field-icon) hover:border-(--mw-component-custom-emoji-settings-name-border-hover) focus-visible:focus-ring"
              onclick={() => (pickerRowKey = option.key)}
            >
              {#if appearance?.kind === "unicode"}
                <span aria-hidden="true" class="text-(length:--mw-component-role-menu-emoji-size) leading-none">{appearance.emoji}</span>
              {:else if appearance?.kind === "custom"}
                <CustomEmojiImage emoji={appearance.emoji} class="size-(--mw-component-role-menu-emoji-size)" isDecorative />
              {:else}
                <Icon name="smiley" class="size-(--mw-component-text-field-icon-size)" />
              {/if}
            </button>
            <div class={[FIELD_CLASS, "flex-1"]}>
              <input
                id="{id}-label-{option.key}"
                bind:value={option.label}
                class={INPUT_CLASS}
                aria-label={strings.roleMenus.label(index + 1)}
                autocomplete="off"
                aria-invalid={problems.options[index]?.label === "tooLong" ||
                  (problems.options[index]?.label === "empty" && hasTriedSending) ||
                  undefined}
                aria-describedby="{id}-option-{option.key}-message"
              />
            </div>
            {#if option.emoji}
              <Button variant="ghost" size="small" onclick={() => void removeEmoji(option.key)}>
                {strings.roleMenus.noEmoji}<span class="sr-only">, {strings.roleMenus.role(index + 1)}</span>
              </Button>
            {/if}
          </div>
          {@render fieldMessage(`${id}-option-${option.key}`, message)}
        </li>
      {/each}
    </ol>
    {@render fieldMessage(`${id}-options`, optionsMessage)}
    <div class="flex flex-wrap items-center gap-x-sm gap-y-2xs">
      {#if canAddOption}
        <Button id="{id}-add" variant="dark" icon="plus" onclick={() => void addOption()}>{strings.roleMenus.addRole}</Button>
      {/if}
      <p class="type-body-sm text-(--mw-component-text-field-helper-text)" aria-live="polite">
        {#if grantable.length === 0}
          {strings.roleMenus.noGrantableRole}
        {:else if !canAddOption && draft.options.length < MAXIMUM_ROLE_MENU_OPTIONS}
          {strings.roleMenus.everyRoleChosen}
        {:else}
          {strings.roleMenus.rolesLeft(MAXIMUM_ROLE_MENU_OPTIONS - draft.options.length)}
        {/if}
      </p>
    </div>
  </fieldset>

  <!-- Inside the dialog, so the modal dialog does not make it inert. -->
  {#if pickerAnchor}
    <EmojiPicker
      anchor={pickerAnchor}
      {isCompact}
      server={{ name: guild.name, emojis: guild.emojis ?? [] }}
      onpick={pickEmoji}
      onclose={(shouldReturnFocus) => {
        const key = pickerRowKey;
        pickerRowKey = null;
        if (shouldReturnFocus && key !== null) {
          emojiButtons[key]?.focus();
        }
      }}
    />
  {/if}
</ModalDialog>
