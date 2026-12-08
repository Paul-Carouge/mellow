<script lang="ts">
  import Melli from "./Melli.svelte";

  // An empty list of the server settings (owner's mockups, 2026-12-08): Melli above the sentence,
  // in a card. Focusable by script, so focus has somewhere to land when a removal empties a list.
  interface Props {
    text: string;
    id?: string;
  }

  let { text, id }: Props = $props();
</script>

<div
  {id}
  tabindex="-1"
  class="mw-settings-card flex flex-col items-center gap-(--mw-component-server-settings-empty-gap) p-(--mw-component-server-settings-empty-padding) text-center outline-none"
>
  <Melli sizeToken="--mw-component-server-settings-empty-melli-size" />
  <p class="type-body-lg text-(--mw-component-settings-body-text)">{text}</p>
</div>
