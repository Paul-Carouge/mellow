<script lang="ts">
  import { strings } from "../i18n";
  import {
    INTERFACE_SOUND_GROUPS,
    INTERFACE_SOUND_VOLUME_STEP_PERCENT,
    type InterfaceSoundGroup,
    SAMPLE_OF_GROUP,
  } from "../lib/interface-sounds";
  import { prepareChimeSound } from "./chime-sound";
  import IconButton from "./IconButton.svelte";
  import {
    areInterfaceSoundsOff,
    interfaceSoundVolumePercent,
    isInterfaceSoundGroupOn,
    previewInterfaceSound,
    setInterfaceSoundGroupOn,
    setInterfaceSoundVolumePercent,
    setInterfaceSoundsOff,
  } from "./interface-sounds.svelte";
  import RangeField from "./RangeField.svelte";
  import Switch from "./Switch.svelte";

  // User settings → Sounds (DESIGN.md 2.11): the interface sounds all at once, then one group at a
  // time, each with a key to hear it first. They stay in this browser.

  const id = $props.id();
  const areAllOff = $derived(areInterfaceSoundsOff());

  const GROUP_WORDS: Record<InterfaceSoundGroup, { name: string; description: string }> = {
    clicks: { name: strings.sounds.clicks, description: strings.sounds.clicksDescription },
    typing: { name: strings.sounds.typing, description: strings.sounds.typingDescription },
    send: { name: strings.sounds.send, description: strings.sounds.sendDescription },
    attach: { name: strings.sounds.attach, description: strings.sounds.attachDescription },
    reactions: { name: strings.sounds.reactions, description: strings.sounds.reactionsDescription },
    navigation: { name: strings.sounds.navigation, description: strings.sounds.navigationDescription },
    menus: { name: strings.sounds.menus, description: strings.sounds.menusDescription },
    switches: { name: strings.sounds.switches, description: strings.sounds.switchesDescription },
    errors: { name: strings.sounds.errors, description: strings.sounds.errorsDescription },
    "screen-share": { name: strings.sounds.screenShare, description: strings.sounds.screenShareDescription },
  };

  async function listen(group: InterfaceSoundGroup) {
    // The click is the gesture that allows audio.
    await prepareChimeSound();
    previewInterfaceSound(SAMPLE_OF_GROUP[group]);
  }
</script>

<h2 class="type-heading-lg text-(--mw-component-settings-page-title-text)">{strings.settings.sounds}</h2>
<p class="mt-(--mw-component-settings-page-title-gap) type-body-lg text-(--mw-component-settings-body-text)">
  {strings.sounds.intro}
</p>
<ul class="mt-(--mw-component-settings-section-gap)">
  <li class="flex items-center gap-md border-b border-border-divider py-sm">
    <div class="min-w-0 flex-1">
      <p id="{id}-all" class="type-channel-name text-text-heading">{strings.sounds.all}</p>
      <p id="{id}-all-description" class="type-body text-text-muted">{strings.sounds.allDescription}</p>
    </div>
    <Switch
      isOn={!areAllOff}
      labelledBy="{id}-all"
      describedBy="{id}-all-description"
      onchange={(isOn) => setInterfaceSoundsOff(!isOn)}
    />
  </li>
  {#if !areAllOff}
    <li class="border-b border-border-divider py-sm">
      <RangeField
        label={strings.sounds.volume}
        value={interfaceSoundVolumePercent()}
        min={0}
        max={100}
        step={INTERFACE_SOUND_VOLUME_STEP_PERCENT}
        valueText={strings.voiceSettings.percent}
        describedBy="{id}-volume-description"
        oninput={setInterfaceSoundVolumePercent}
      />
      <p id="{id}-volume-description" class="type-body text-text-muted">{strings.sounds.volumeDescription}</p>
    </li>
    {#each INTERFACE_SOUND_GROUPS as group (group)}
      {@const words = GROUP_WORDS[group]}
      <li class="flex items-center gap-sm border-b border-border-divider py-sm">
        <IconButton
          icon="play"
          iconClass="size-(--mw-component-button-icon-size-small)"
          label={strings.sounds.listen(words.name)}
          class="size-(--mw-component-button-height-small) text-text-secondary hover:bg-state-hover hover:text-text-normal"
          onclick={() => void listen(group)}
        />
        <div class="min-w-0 flex-1">
          <p id="{id}-{group}" class="type-channel-name text-text-heading">{words.name}</p>
          <p id="{id}-{group}-description" class="type-body text-text-muted">{words.description}</p>
        </div>
        <Switch
          isOn={isInterfaceSoundGroupOn(group)}
          labelledBy="{id}-{group}"
          describedBy="{id}-{group}-description"
          onchange={(isOn) => setInterfaceSoundGroupOn(group, isOn)}
        />
      </li>
    {/each}
  {/if}
</ul>
