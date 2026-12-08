<script lang="ts">
  import { tick } from "svelte";

  import { strings } from "../i18n";
  import type { MellowClient } from "../lib/client.svelte";
  import { type Guild, type Snowflake, iconUrl } from "../lib/protocol";
  import BanSettings from "./BanSettings.svelte";
  import DeleteServerDialog from "./DeleteServerDialog.svelte";
  import EmojiSettings from "./EmojiSettings.svelte";
  import { serverInitials } from "./format";
  import type { IconName } from "./Icon.svelte";
  import InviteSettings from "./InviteSettings.svelte";
  import MemberSettings from "./MemberSettings.svelte";
  import ModerationLogSettings from "./ModerationLogSettings.svelte";
  import RoleSettings from "./RoleSettings.svelte";
  import ServerOverviewSettings from "./ServerOverviewSettings.svelte";
  import SettingsNavItem from "./SettingsNavItem.svelte";
  import SettingsSheet from "./SettingsSheet.svelte";
  import SoundSettings from "./SoundSettings.svelte";
  import { type ServerSettingsSection, isOwner, mustStayOnPage, visibleSections } from "./server-settings";

  // Server settings (DESIGN.md §5.8), over the whole window like the user settings, with the same
  // layout: the navigation on the ground and the page as a sheet beside it, or one after the other
  // on phones. Each section shows only to members holding its permission; the page follows the
  // gateway, so a lost permission or a deleted server closes what can no longer be used. A page
  // with unsaved changes keeps the reader in it: leaving shakes its bar instead.
  interface Props {
    client: MellowClient;
    guildId: Snowflake;
    isWide: boolean;
    /** Where it opens (the soundboard's "Add sounds"); the first section shown otherwise. */
    initialSection?: ServerSettingsSection | null;
    onclose: () => void;
  }

  let { client, guildId, isWide, initialSection = null, onclose }: Props = $props();

  const MODERATION_SECTIONS: readonly ServerSettingsSection[] = ["members", "bans", "moderation-log"];
  const SECTION_ICONS: Record<ServerSettingsSection, IconName> = {
    overview: "info",
    roles: "shield",
    emoji: "smiley",
    soundboard: "speaker-high",
    invites: "envelope-simple",
    members: "users",
    bans: "prohibit",
    "moderation-log": "scroll",
  };

  const id = $props.id();
  let isDeleteDialogOpen = $state(false);
  /** The page holding unsaved changes, if any; see `mustStayOnPage`. */
  let unsavedSection = $state<ServerSettingsSection | null>(null);
  let attention = $state(0);
  let hasIconFailed = $state(false);

  const guild = $derived(client.guilds.find((candidate) => candidate.id === guildId) ?? null);
  const sections = $derived(guild ? visibleSections(guild) : []);
  const canDeleteServer = $derived(guild !== null && isOwner(guild, client.user?.id));
  // svelte-ignore state_referenced_locally
  let chosenSection = $state<ServerSettingsSection | null>(initialSection);
  // svelte-ignore state_referenced_locally
  let isSectionShownOnPhone = $state(initialSection !== null && !isWide);
  // A section whose permission was lost gives way to the first one still shown.
  const section = $derived(
    chosenSection !== null && sections.includes(chosenSection) ? chosenSection : (sections[0] ?? null),
  );

  // The server was deleted, or the reader left it or lost every section: nothing is left to show.
  $effect(() => {
    if (guild === null || (sections.length === 0 && !canDeleteServer)) {
      onclose();
    }
  });

  /** Called by a page's effect, and with false when the page goes away. */
  function noteUnsavedChanges(target: ServerSettingsSection, hasChanges: boolean) {
    if (hasChanges) {
      unsavedSection = target;
    } else if (unsavedSection === target) {
      unsavedSection = null;
    }
  }

  function navItemId(target: ServerSettingsSection): string {
    return `${id}-nav-${target}`;
  }

  /** Refused while the page holds unsaved changes: the bar asks to save or reset first. */
  function canLeavePage(): boolean {
    if (mustStayOnPage(unsavedSection, section)) {
      attention += 1;
      return false;
    }
    return true;
  }

  function choose(target: ServerSettingsSection) {
    if (target !== section && !canLeavePage()) {
      return;
    }
    chosenSection = target;
    attention = 0;
    if (!isWide) {
      isSectionShownOnPhone = true;
    }
  }

  async function backToNavigation() {
    if (!canLeavePage()) {
      return;
    }
    isSectionShownOnPhone = false;
    await tick();
    if (section) {
      document.getElementById(navItemId(section))?.focus();
    }
  }

  function requestClose() {
    if (canLeavePage()) {
      onclose();
    }
  }
</script>

{#snippet navGroup(label: string | null, targets: ServerSettingsSection[])}
  {#if targets.length > 0}
    {#if label !== null}
      {@render groupTitle(label)}
    {/if}
    {#each targets as target (target)}
      <SettingsNavItem
        id={navItemId(target)}
        label={strings.serverSettings.sections[target]}
        icon={SECTION_ICONS[target]}
        isSelected={section === target}
        joinsPage={isWide}
        onclick={() => choose(target)}
      />
    {/each}
  {/if}
{/snippet}

<!-- A group's title in Baloo 2 followed by a dotted rule; without words, the rule alone. -->
{#snippet groupTitle(label: string)}
  <div
    class="mt-(--mw-component-server-settings-nav-group-margin-top) flex items-center gap-(--mw-component-server-settings-nav-group-gap) px-(--mw-component-settings-nav-section-padding-inline) py-(--mw-component-settings-nav-section-padding-block)"
  >
    {#if label}
      <h2 class="type-button text-(--mw-component-server-settings-nav-group-text)">{label}</h2>
    {/if}
    <span aria-hidden="true" class="mw-settings-rule min-w-0 flex-1"></span>
  </div>
{/snippet}

<!-- The server at the head of the navigation: its pebble icon, its name and what this is. -->
{#snippet serverCard(name: string, icon: Guild["icon"])}
  <div
    class="mw-settings-card mb-(--mw-component-server-settings-nav-card-margin-bottom) flex items-center gap-(--mw-component-server-settings-nav-card-gap) rounded-(--mw-component-server-settings-nav-card-radius) p-(--mw-component-server-settings-nav-card-padding)"
  >
    <span
      aria-hidden="true"
      class="mw-pebble-shape relative grid size-(--mw-component-server-settings-nav-card-icon-size) shrink-0 place-items-center overflow-hidden bg-(--mw-component-server-settings-disk-accent-background) type-heading-md text-(--mw-component-server-settings-disk-accent-icon)"
    >
      {#if icon && !hasIconFailed}
        <img
          src={iconUrl(icon, false)}
          alt=""
          draggable="false"
          class="absolute inset-0 size-full object-cover select-none"
          onerror={() => (hasIconFailed = true)}
        />
      {:else}
        {serverInitials(name)}
      {/if}
    </span>
    <div class="flex min-w-0 flex-col">
      <p class="break-words type-heading-md text-(--mw-component-settings-page-title-text)">{name}</p>
      <p class="type-body-sm text-(--mw-component-settings-section-label-text)">{strings.serverSettings.serverSettings}</p>
    </div>
  </div>
{/snippet}

{#if guild}
  <SettingsSheet
    label={`${strings.serverSettings.serverSettings}, ${guild.name}`}
    title={strings.serverSettings.serverSettings}
    backLabel={strings.serverSettings.backToServerSettings}
    {isWide}
    isPageShownOnPhone={isSectionShownOnPhone}
    pageTitle={section ? strings.serverSettings.sections[section] : null}
    pageIcon={section ? SECTION_ICONS[section] : undefined}
    pageDescription={section ? strings.serverSettings.descriptions[section] : undefined}
    initialFocusId={section ? navItemId(section) : null}
    onrequestclose={requestClose}
    onback={() => void backToNavigation()}
  >
    {#snippet navigation()}
      {@render serverCard(guild.name, guild.icon)}
      {@render navGroup(
        null,
        sections.filter((candidate) => !MODERATION_SECTIONS.includes(candidate)),
      )}
      {@render navGroup(
        strings.serverSettings.moderation,
        sections.filter((candidate) => MODERATION_SECTIONS.includes(candidate)),
      )}
      {#if canDeleteServer}
        {@render groupTitle("")}
        <SettingsNavItem
          label={strings.serverSettings.deleteServer}
          icon="trash"
          isDanger
          onclick={() => {
            if (canLeavePage()) {
              isDeleteDialogOpen = true;
            }
          }}
        />
      {/if}
    {/snippet}

    {#snippet page()}
      {#if section === "overview"}
        <ServerOverviewSettings
          {client}
          {guild}
          {attention}
          onunsavedchange={(hasChanges) => noteUnsavedChanges("overview", hasChanges)}
        />
      {:else if section === "roles"}
        <RoleSettings
          {client}
          {guild}
          isCompact={!isWide}
          {attention}
          onunsavedchange={(hasChanges) => noteUnsavedChanges("roles", hasChanges)}
        />
      {:else if section === "emoji"}
        <EmojiSettings {client} {guild} />
      {:else if section === "soundboard"}
        <SoundSettings {client} {guild} isCompact={!isWide} />
      {:else if section === "invites"}
        <InviteSettings {client} {guild} />
      {:else if section === "members"}
        <MemberSettings {client} {guild} />
      {:else if section === "bans"}
        <BanSettings {client} {guild} />
      {:else}
        <ModerationLogSettings {client} {guild} />
      {/if}
    {/snippet}

    {#if isDeleteDialogOpen}
      <DeleteServerDialog {client} {guild} onclose={() => (isDeleteDialogOpen = false)} />
    {/if}
  </SettingsSheet>
{/if}
