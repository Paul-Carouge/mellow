<script lang="ts">
  import { tick } from "svelte";

  import { strings } from "../i18n";
  import {
    MAXIMUM_PURGED_MESSAGES,
    MAXIMUM_PURGE_CONTAINS_LENGTH,
    type PublicUser,
    type PurgeMessagesRequest,
  } from "../lib/protocol";
  import Icon from "./Icon.svelte";
  import ModalDialog from "./ModalDialog.svelte";
  import {
    PURGE_PERIODS_IN_HOURS,
    emptyPurgeDraft,
    hasPurgeDraftProblems,
    purgeAuthorOf,
    purgeDraftProblems,
    purgeRequestOf,
  } from "./purge-form";
  import Switch from "./Switch.svelte";

  // "/clear" (ADR-0068): how many of the channel's newest messages go, optionally only one
  // person's, those holding some text, with a link or a file, or sent lately. While the filters
  // hold, the instance counts what would go ("12 messages will be deleted", the body's first line),
  // asked again a moment after each change; "Delete" then purges for everyone. A wrong number is
  // said once "Delete" is pressed.
  interface Props {
    channelName: string;
    /** The server's members and the channel's authors: who "From" can name. */
    people: readonly PublicUser[];
    /** Asks the instance: `dry_run` counts, otherwise deletes; answers the count. */
    purge: (request: PurgeMessagesRequest) => Promise<number>;
    /** After the instance purged: how many went. */
    ondone: (count: number) => void;
    onclose: () => void;
    fallbackFocus: () => void;
  }

  let { channelName, people, purge, ondone, onclose, fallbackFocus }: Props = $props();

  /** Long enough to let a number or a word be typed whole before counting. */
  const PREVIEW_DELAY_MILLISECONDS = 400;
  const FIELD_CLASS =
    "flex h-(--mw-component-text-field-height) min-w-0 items-center gap-xs rounded-(--mw-component-text-field-radius) border-(length:--mw-component-text-field-border-width) border-(--mw-component-text-field-border) bg-(--mw-component-text-field-background) px-(--mw-component-text-field-padding-inline) focus-within:focus-ring has-[input[aria-invalid=true]]:border-(--mw-component-dialog-error-text)";
  const INPUT_CLASS =
    "h-full min-w-0 flex-1 bg-transparent type-body-lg text-(--mw-component-text-field-text) outline-none placeholder:text-(--mw-component-text-field-placeholder)";

  const id = $props.id();
  const draft = $state(emptyPurgeDraft());
  let hasTriedDeleting = $state(false);
  // Plain: read by the dialog when it closes, after this component stopped updating.
  let hasSucceeded = false;
  const author = $derived(purgeAuthorOf(draft.author, people));
  const problems = $derived(purgeDraftProblems(draft, author));
  const countMessage = $derived(
    problems.isCountInvalid && hasTriedDeleting ? strings.purge.wholeNumberUpTo(MAXIMUM_PURGED_MESSAGES) : "",
  );
  const authorMessage = $derived(problems.isAuthorUnknown ? strings.purge.authorUnknown(draft.author.trim()) : "");
  const containsMessage = $derived(problems.isContainsTooLong ? strings.polls.textTooLong(MAXIMUM_PURGE_CONTAINS_LENGTH) : "");

  // The preview: `null` while counting or when the filters do not hold.
  let previewCount = $state<number | null>(null);
  let isCounting = $state(false);
  let previewGeneration = 0;
  /** The question being counted, as text: a change of anything else asks nothing new. */
  const previewKey = $derived.by(() => {
    const request = purgeRequestOf(draft, author, 0, true);
    return request === null ? null : JSON.stringify(request);
  });

  $effect(() => {
    const key = previewKey;
    previewGeneration += 1;
    const generation = previewGeneration;
    previewCount = null;
    isCounting = key !== null;
    if (key === null) {
      return;
    }
    const timer = setTimeout(() => {
      // The period counts back from now, so the time is read when the question is sent.
      const request = purgeRequestOf($state.snapshot(draft), author, Date.now(), true);
      if (request === null) {
        return;
      }
      purge(request).then(
        (count) => {
          if (generation === previewGeneration) {
            previewCount = count;
            isCounting = false;
          }
        },
        () => {
          // A failed count says nothing: "Delete" still says why if it fails too.
          if (generation === previewGeneration) {
            isCounting = false;
          }
        },
      );
    }, PREVIEW_DELAY_MILLISECONDS);
    return () => clearTimeout(timer);
  });

  async function deleteMessages() {
    const request = purgeRequestOf($state.snapshot(draft), author, Date.now(), false);
    if (request === null || hasPurgeDraftProblems(problems)) {
      hasTriedDeleting = true;
      await tick();
      const firstWithProblem = problems.isCountInvalid ? "count" : problems.isAuthorUnknown ? "author" : "contains";
      document.getElementById(`${id}-${firstWithProblem}`)?.focus();
      return;
    }
    const count = await purge(request);
    hasSucceeded = true;
    ondone(count);
    onclose();
  }
</script>

{#snippet fieldMessage(fieldId: string, message: string)}
  <p id="{fieldId}-message" role="status" class="type-body-sm text-(--mw-component-dialog-error-text) empty:hidden">{message}</p>
{/snippet}

{#snippet textField(field: "count" | "author" | "contains", label: string, placeholder: string, message: string, hint: string)}
  <div class="flex min-w-0 flex-col gap-(--mw-component-text-field-label-gap)">
    <label for="{id}-{field}" class="type-category text-(--mw-component-text-field-label-text)">{label}</label>
    <div class={FIELD_CLASS}>
      <input
        id="{id}-{field}"
        bind:value={draft[field]}
        class={[INPUT_CLASS, field === "count" && "tabular-nums"]}
        {placeholder}
        inputmode={field === "count" ? "numeric" : undefined}
        autocomplete="off"
        spellcheck="false"
        aria-invalid={message !== "" || undefined}
        aria-describedby="{hint === '' ? '' : `${id}-${field}-hint `}{id}-{field}-message"
        data-initial-focus={field === "count" ? "" : undefined}
      />
    </div>
    {#if hint !== ""}
      <p id="{id}-{field}-hint" class="type-body-sm text-(--mw-component-text-field-helper-text)">{hint}</p>
    {/if}
    {@render fieldMessage(`${id}-${field}`, message)}
  </div>
{/snippet}

{#snippet toggle(field: "hasLink" | "hasFile", label: string)}
  <div class="flex items-center gap-md">
    <p id="{id}-{field}" class="min-w-0 flex-1 type-channel-name text-text-heading">{label}</p>
    <Switch isOn={draft[field]} labelledBy="{id}-{field}" onchange={(isOn) => (draft[field] = isOn)} />
  </div>
{/snippet}

<ModalDialog
  shouldReturnFocusToOpener={() => !hasSucceeded}
  title={strings.purge.title}
  subtitle={strings.purge.subtitle(channelName)}
  submitLabel={strings.purge.submit}
  busySubmitLabel={strings.purge.deleting}
  failureSummary={strings.purge.failed}
  isSubmitDanger
  {onclose}
  onsubmit={deleteMessages}
  {fallbackFocus}
>
  <!-- First, where it stays in view however the body scrolls; its line stays reserved while empty,
       so the fields do not move as the count comes and goes. -->
  <p role="status" aria-live="polite" class="min-h-lh type-body text-text-heading tabular-nums">
    {#if previewCount !== null}{strings.purge.preview(previewCount)}{:else if isCounting}{strings.purge.counting}{/if}
  </p>

  <div class="grid grid-cols-1 gap-sm sm:grid-cols-2">
    {@render textField(
      "count",
      strings.purge.count,
      "",
      countMessage,
      strings.purge.countHint(MAXIMUM_PURGED_MESSAGES),
    )}
    {@render textField("author", strings.purge.author, strings.purge.authorPlaceholder, authorMessage, "")}
  </div>
  {@render textField("contains", strings.purge.contains, strings.purge.containsPlaceholder, containsMessage, "")}

  <div class="flex flex-col gap-(--mw-component-text-field-label-gap)">
    <label for="{id}-period" class="type-category text-(--mw-component-text-field-label-text)">{strings.purge.period}</label>
    <div class="relative">
      <select
        id="{id}-period"
        class="h-(--mw-component-text-field-height) w-full cursor-pointer appearance-none rounded-(--mw-component-text-field-radius) border-(length:--mw-component-text-field-border-width) border-(--mw-component-text-field-border) bg-(--mw-component-text-field-background) ps-(--mw-component-text-field-padding-inline) pe-[calc(2*var(--mw-component-text-field-padding-inline)_+_var(--mw-component-text-field-icon-size))] type-body-lg text-(--mw-component-text-field-text) focus-visible:focus-ring"
        bind:value={draft.periodHours}
      >
        {#each PURGE_PERIODS_IN_HOURS as hours (hours)}
          <option value={hours}>{strings.purge.periodOption(hours)}</option>
        {/each}
      </select>
      <Icon
        name="caret-down"
        class="pointer-events-none absolute end-(--mw-component-text-field-padding-inline) top-1/2 size-(--mw-component-text-field-icon-size) -translate-y-1/2 text-(--mw-component-invite-select-icon)"
      />
    </div>
  </div>

  {@render toggle("hasLink", strings.purge.withLinks)}
  {@render toggle("hasFile", strings.purge.withFiles)}

</ModalDialog>
