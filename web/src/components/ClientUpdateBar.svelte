<script lang="ts">
  import { strings } from "../i18n";
  import Button from "./Button.svelte";
  import Icon from "./Icon.svelte";

  // A new build of the client was deployed while this page stayed open: the page keeps the old one
  // (its lazy parts are gone from the instance) until it reloads, which the reader starts here, so
  // a half-written message is never lost to a reload they did not ask for. Phones only (the wide
  // layout is unchanged).
</script>

<section
  aria-label={strings.clientUpdate.ready}
  class="flex items-center gap-xs border-s-(length:--mw-component-notice-bar-invite-bar-width) border-(--mw-component-notice-bar-invite-bar) bg-(--mw-component-notice-bar-invite-background) py-3xs ps-(--mw-component-notice-bar-padding-inline) pe-2xs text-(--mw-component-notice-bar-invite-text)"
>
  <p class="flex min-w-0 flex-[1_1_auto] items-center gap-(--mw-component-notice-bar-icon-gap) type-body">
    <Icon name="download-simple" class="size-(--mw-component-notice-bar-icon-size) shrink-0" />
    <!-- Hidden from screen readers: the section's name already says the sentence. -->
    <span class="min-w-0" aria-hidden="true">{strings.clientUpdate.readyShort}</span>
  </p>
  <Button variant="primary" onclick={() => window.location.reload()}>{strings.clientUpdate.apply}</Button>
</section>
