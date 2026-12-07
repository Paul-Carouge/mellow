<script lang="ts">
  import Icon, { type IconName } from "./Icon.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";

  // DESIGN.md §6.55: one radio card of a choice (a channel type, a server template, a theme). The
  // radio is native but unseen, so arrows, Space, "checked" and forced colours come free; the whole
  // card is its label, drawn as a pill on a well with a round knob at its end that fills apricot,
  // its dot springing in, as the card takes the accent wash.
  interface Props {
    /** The radio group's name, shared by its rows. */
    name: string;
    value: string;
    /** The group's chosen value. */
    group: string;
    label: string;
    description?: string;
    icon?: IconName;
    /** The first row of a dialog's choice may take focus first. */
    isInitialFocus?: boolean;
  }

  let { name, value, group = $bindable(), label, description = "", icon, isInitialFocus = false }: Props = $props();

  const id = $props.id();
  const isChecked = $derived(group === value);
</script>

<label
  class={[
    "relative flex min-h-(--mw-component-choice-min-height) cursor-pointer items-center gap-(--mw-component-choice-gap) rounded-(--mw-component-choice-radius) px-(--mw-component-choice-padding-inline) py-(--mw-component-choice-padding-block) transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) has-[input:focus-visible]:focus-ring",
    isChecked
      ? "bg-(--mw-component-choice-background-checked)"
      : "bg-(--mw-component-choice-background) hover:bg-(--mw-component-choice-background-hover)",
  ]}
>
  <input
    type="radio"
    {name}
    {value}
    checked={isChecked}
    aria-describedby={description ? `${id}-description` : undefined}
    data-initial-focus={isInitialFocus ? "" : undefined}
    class="sr-only"
    onchange={() => {
      playInterfaceSound("press");
      group = value;
    }}
  />
  {#if icon}
    <Icon name={icon} class="size-(--mw-component-choice-icon-size) shrink-0 text-(--mw-component-choice-icon)" />
  {/if}
  <span class="flex min-w-0 flex-1 flex-col">
    <span class="type-channel-name text-(--mw-component-choice-name-text)">{label}</span>
    {#if description}
      <span
        id="{id}-description"
        class={[
          "type-body-sm",
          isChecked ? "text-(--mw-component-choice-description-text-checked)" : "text-(--mw-component-choice-description-text)",
        ]}>{description}</span
      >
    {/if}
  </span>
  <span
    aria-hidden="true"
    class={[
      "flex size-(--mw-component-choice-knob-size) shrink-0 items-center justify-center rounded-full border-(length:--mw-component-choice-knob-ring-width) transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard)",
      isChecked
        ? "border-(--mw-component-choice-knob-checked) bg-(--mw-component-choice-knob-checked)"
        : "border-(--mw-component-choice-knob-ring) bg-(--mw-component-choice-knob-background)",
    ]}
  >
    <span
      class={[
        "mw-choice-dot size-(--mw-component-choice-knob-dot-size) rounded-full bg-(--mw-component-choice-knob-dot)",
        !isChecked && "scale-0",
      ]}
    ></span>
  </span>
</label>
