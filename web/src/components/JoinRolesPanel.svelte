<script lang="ts">
  import { strings } from "../i18n";
  import { type MellowClient, describeError } from "../lib/client.svelte";
  import { type Guild, MAXIMUM_JOIN_ROLES, type Snowflake } from "../lib/protocol";
  import Button from "./Button.svelte";
  import { buttonVariantClasses } from "./button-variants";
  import Icon from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import { NO_ROLE_COLOR, roleColorHex, roleManagerOf, rolesGrantableWithoutModeration, rolesHighestFirst } from "./server-settings";
  import SettingsListStatus from "./SettingsListStatus.svelte";

  // "Roles on join" in the Roles section (ADR-0069, design/mockups/soft-anime-role-menu.html §4):
  // the roles every member joining through an invite receives, as removable pills, "Add a role"
  // listing those the reader may hand out without moderation, the count out of 10, and Save. Shown
  // only to those holding "Manage roles"; the instance checks every role again.
  interface Props {
    client: MellowClient;
    guild: Guild;
  }

  let { client, guild }: Props = $props();

  const id = $props.id();
  const manager = $derived(roleManagerOf(guild, client.user?.id));
  /** What the instance said last; `null` while loading, `"failed"` when it could not be read. */
  let savedRoleIds = $state<Snowflake[] | "failed" | null>(null);
  /** The reader's changes, until saved; `null` while there are none. */
  let draftRoleIds = $state<Snowflake[] | null>(null);
  let isSaving = $state(false);
  let errorMessage = $state("");
  let notice = $state("");
  let picker = $state<HTMLSelectElement | null>(null);

  // A role deleted meanwhile is gone from the instance's list too.
  const chosenRoles = $derived.by(() => {
    const roleIds = draftRoleIds ?? (Array.isArray(savedRoleIds) ? savedRoleIds : []);
    return rolesHighestFirst(guild).filter((role) => roleIds.includes(role.id));
  });
  const addableRoles = $derived(
    rolesGrantableWithoutModeration(guild, manager).filter((role) => !chosenRoles.includes(role)),
  );
  const hasChanges = $derived.by(() => {
    const saved = Array.isArray(savedRoleIds) ? savedRoleIds : [];
    return draftRoleIds !== null && (draftRoleIds.length !== saved.length || draftRoleIds.some((roleId) => !saved.includes(roleId)));
  });

  // Only another server reloads the list: a guild update (a role renamed, an icon) keeps the draft.
  const guildId = $derived(guild.id);

  async function load(forGuildId: Snowflake) {
    savedRoleIds = null;
    draftRoleIds = null;
    try {
      const roleIds = await client.joinRoleIds(forGuildId);
      // The panel moved to another server meanwhile: that one's answer is the one to show.
      if (forGuildId === guildId) {
        savedRoleIds = roleIds;
      }
    } catch (error) {
      console.warn("couldn't load the roles on join", error);
      if (forGuildId === guildId) {
        savedRoleIds = "failed";
      }
    }
  }

  $effect(() => {
    void load(guildId);
  });

  async function save() {
    if (draftRoleIds === null) {
      return;
    }
    isSaving = true;
    errorMessage = "";
    notice = "";
    try {
      const savedFor = guildId;
      const roleIds = await client.setJoinRoleIds(savedFor, draftRoleIds);
      if (savedFor !== guildId) {
        return;
      }
      savedRoleIds = roleIds;
      draftRoleIds = null;
      notice = strings.serverSettings.roles.joinRoles.saved;
      playInterfaceSound("send");
    } catch (error) {
      playInterfaceSound("error");
      errorMessage = describeError(error, strings.serverSettings.roles.joinRoles.saveFailed);
    } finally {
      isSaving = false;
    }
  }

  function add(roleId: Snowflake) {
    if (picker) {
      picker.selectedIndex = 0;
    }
    if (roleId !== "" && chosenRoles.length < MAXIMUM_JOIN_ROLES) {
      draftRoleIds = [...chosenRoles.map((role) => role.id), roleId];
    }
  }

  function remove(roleId: Snowflake) {
    draftRoleIds = chosenRoles.filter((role) => role.id !== roleId).map((role) => role.id);
    // The pill and its button are gone: the picker keeps the focus in the panel.
    queueMicrotask(() => picker?.focus());
  }
</script>

<section
  aria-labelledby="{id}-title"
  aria-busy={isSaving}
  class="mw-settings-card flex flex-col gap-sm px-(--mw-component-server-settings-card-padding-inline) py-(--mw-component-server-settings-card-padding)"
>
  <div class="flex flex-col gap-3xs">
    <h3 id="{id}-title" class="type-heading-md text-(--mw-component-settings-page-title-text)">
      {strings.serverSettings.roles.joinRoles.title}
    </h3>
    <p id="{id}-description" class="type-body text-(--mw-component-settings-body-text)">
      {strings.serverSettings.roles.joinRoles.description}
    </p>
  </div>

  {#if savedRoleIds === null || savedRoleIds === "failed"}
    <SettingsListStatus
      status={savedRoleIds === null ? "loading" : "failed"}
      failureText={strings.serverSettings.roles.joinRoles.loadFailed}
      onretry={() => void load(guildId)}
    />
  {:else}
    {#if chosenRoles.length === 0}
      <p class="type-body text-(--mw-component-roles-note-text)">{strings.serverSettings.roles.joinRoles.empty}</p>
    {/if}
    <div class="flex flex-wrap items-center gap-(--mw-component-server-settings-chip-gap)">
      {#if chosenRoles.length > 0}
        <ul aria-label={strings.serverSettings.roles.joinRoles.chosen} class="contents">
          {#each chosenRoles as role (role.id)}
            <li
              class="inline-flex min-h-(--mw-size-hit-web-min) max-w-full items-center gap-(--mw-component-server-settings-chip-gap) rounded-full bg-(--mw-component-server-settings-pill-background) ps-(--mw-component-server-settings-chip-padding-inline) type-body font-bold text-text-heading shadow-[0_var(--mw-component-server-settings-card-lip-height)_0_0_var(--mw-component-server-settings-card-lip)]"
            >
              <span
                aria-hidden="true"
                class={[
                  "size-(--mw-component-server-settings-chip-dot-size) shrink-0 rounded-full",
                  role.color === NO_ROLE_COLOR && "bg-(--mw-component-roles-neutral-color)",
                ]}
                style:background-color={role.color === NO_ROLE_COLOR ? undefined : roleColorHex(role.color)}
              ></span>
              <span class="min-w-0 break-words">{role.name}</span>
              <IconButton
                icon="x"
                label={strings.serverSettings.roles.joinRoles.remove(role.name)}
                disabled={isSaving}
                class="size-(--mw-size-hit-web-min) shrink-0 text-(--mw-component-server-settings-chip-text) hover:bg-state-hover focus-visible:focus-ring"
                iconClass="size-(--mw-component-server-settings-chip-icon-size)"
                onclick={() => remove(role.id)}
              />
            </li>
          {/each}
        </ul>
      {/if}
      {#if chosenRoles.length < MAXIMUM_JOIN_ROLES && addableRoles.length > 0}
        <!-- A native list box drawn as a dark pill, so phones show their own picker. -->
        <div class="relative">
          <Icon
            name="plus"
            class="pointer-events-none absolute start-(--mw-component-button-padding-inline) top-1/2 size-(--mw-component-text-field-icon-size) -translate-y-1/2 text-(--mw-component-button-dark-text)"
          />
          <select
            bind:this={picker}
            aria-label={strings.serverSettings.roles.joinRoles.add}
            aria-describedby="{id}-description"
            disabled={isSaving}
            class={[
              "min-h-(--mw-size-hit-web-min) cursor-pointer appearance-none rounded-full ps-[calc(var(--mw-component-button-padding-inline)+var(--mw-component-text-field-icon-size)+var(--mw-space-2xs))] pe-(--mw-component-button-padding-inline) type-button focus-visible:focus-ring disabled:cursor-default",
              buttonVariantClasses("dark", isSaving),
            ]}
            onchange={(event) => add(event.currentTarget.value)}
          >
            <option value="" selected>{strings.serverSettings.roles.joinRoles.add}</option>
            {#each addableRoles as role (role.id)}
              <option value={role.id}>{role.name}</option>
            {/each}
          </select>
        </div>
      {/if}
    </div>
    <p class="type-body-sm text-(--mw-component-roles-note-text)" aria-live="polite">
      {chosenRoles.length >= MAXIMUM_JOIN_ROLES
        ? strings.serverSettings.roles.joinRoles.limitReached(MAXIMUM_JOIN_ROLES)
        : addableRoles.length === 0
          ? strings.serverSettings.roles.joinRoles.noRoleToAdd
          : strings.serverSettings.roles.joinRoles.count(chosenRoles.length, MAXIMUM_JOIN_ROLES)}
    </p>
    {#if hasChanges}
      <div>
        <Button variant="primary" size="small" isDisabled={isSaving} onclick={() => void save()}>
          {isSaving ? strings.serverSettings.roles.joinRoles.saving : strings.serverSettings.roles.joinRoles.save}
        </Button>
      </div>
    {/if}
  {/if}

  <div role="alert" class="contents">
    {#if errorMessage}
      <p class="flex gap-(--mw-component-settings-error-icon-gap) type-body text-(--mw-component-roles-error-text)">
        <Icon name="warning-circle" class="size-(--mw-component-settings-error-icon-size) shrink-0" />
        <span>{errorMessage}</span>
      </p>
    {/if}
  </div>
  <p role="status" class="sr-only">{notice}</p>
</section>
