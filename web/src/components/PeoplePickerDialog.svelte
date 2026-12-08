<script lang="ts">
  import { strings } from "../i18n";
  import { ApiError } from "../lib/api";
  import { type MellowClient, describeError } from "../lib/client.svelte";
  import {
    type DirectMessageChannel,
    MAXIMUM_GROUP_CONVERSATION_NAME_LENGTH,
    type PublicUser,
    type Snowflake,
  } from "../lib/protocol";
  import Avatar from "./Avatar.svelte";
  import { displayName } from "./format";
  import Icon, { type IconName } from "./Icon.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import Melli from "./Melli.svelte";
  import { conversationDisplayName, friendsMatching, participantCount, pickerRoom } from "./group-conversations";
  import ModalDialog from "./ModalDialog.svelte";
  import TextField from "./TextField.svelte";

  // "New message" and "Add friends" (DESIGN.md §5.6, ADR-0026, owner's mockup of 2026-12-08), in
  // ModalDialog's frame: your friends as pills with their status, a pill search holding the ones
  // picked as apricot chips, how many a group holds, then one action that says what it does. One
  // friend opens (or finds) your conversation with them; several make a new group, with an
  // optional name. In a group, the friends already in it are left out and the picked ones are
  // added. With no friends yet, Melli's card and "Add friend" as the action.
  interface Props {
    client: MellowClient;
    /** The group to add to; `null` starts a conversation. */
    group: DirectMessageChannel | null;
    onclose: () => void;
    /** "Add friend" from the empty state: the Friends space's Add friend tab. */
    onaddfriend: () => void;
    /** After people joined the group: their names, for the shell's live region. */
    onadded: (names: string[]) => void;
    fallbackFocus: () => void;
  }

  let { client, group, onclose, onaddfriend, onadded, fallbackFocus }: Props = $props();

  const id = $props.id();
  let query = $state("");
  let groupName = $state("");
  let pickedIds = $state<Snowflake[]>([]);
  let isBusy = $state(false);
  let errorMessage = $state("");
  let searchField = $state<HTMLInputElement | null>(null);
  // Plain: read by the dialog when it closes, after this component stopped updating.
  let hasSucceeded = false;

  const currentUserId = $derived(client.user?.id ?? null);
  const friends = $derived(client.relationshipsOfKind("friend").map((relationship) => relationship.user));
  const alreadyInIds = $derived(new Set(group?.recipients.map((recipient) => recipient.id) ?? []));
  const candidates = $derived(friends.filter((friend) => !alreadyInIds.has(friend.id)));
  // Someone who stopped being a friend, or joined meanwhile, leaves the selection by themselves.
  const picked = $derived(
    pickedIds.flatMap((userId) => candidates.find((candidate) => candidate.id === userId) ?? []),
  );
  const shown = $derived(friendsMatching(friends, query, alreadyInIds));
  const room = $derived(pickerRoom(group ? participantCount(group, currentUserId) : 1, picked.length));
  const isCreatingGroup = $derived(group === null && picked.length >= 2);
  /** The most people the picker may pick: the counter's "of 9". */
  const pickableCount = $derived(picked.length + room);

  const title = $derived(
    group ? strings.groups.addTitle(conversationDisplayName(group, currentUserId)) : strings.groups.newMessage,
  );
  /** The action says what it will do: "Message Bruno", "Create group". */
  const submitLabel = $derived.by(() => {
    if (friends.length === 0) {
      return strings.groups.addFriend;
    }
    if (candidates.length === 0) {
      return "";
    }
    if (group) {
      return isBusy ? strings.groups.adding : strings.groups.addToGroup;
    }
    if (isCreatingGroup) {
      return isBusy ? strings.groups.creating : strings.groups.createGroup;
    }
    if (isBusy) {
      return strings.members.opening;
    }
    const only = picked.at(0);
    return only ? strings.groups.messageTo(displayName(only)) : strings.groups.message;
  });
  const submitIcon = $derived<IconName>(friends.length === 0 || group ? "user-plus" : "chat-circle");

  function isPicked(userId: Snowflake): boolean {
    return picked.some((person) => person.id === userId);
  }

  function togglePick(person: PublicUser, isChecked: boolean) {
    playInterfaceSound(isChecked ? "switchOn" : "switchOff");
    pickedIds = isChecked ? [...pickedIds, person.id] : pickedIds.filter((userId) => userId !== person.id);
  }

  /**
   * Enter after a search picks the first friend it found and clears it, so names can be typed one
   * after the other; with nothing typed, Enter does the dialog's action. Backspace in an empty
   * search takes back the last friend picked, as in Discord's field.
   */
  function pickFromSearch(event: KeyboardEvent) {
    if (event.key === "Enter" && query.trim() !== "") {
      event.preventDefault();
      const first = shown.find((person) => !isPicked(person.id));
      if (first && room > 0) {
        togglePick(first, true);
        query = "";
      }
      return;
    }
    const last = picked.at(-1);
    if (event.key === "Backspace" && query === "" && last) {
      event.preventDefault();
      togglePick(last, false);
    }
  }

  function unpick(person: PublicUser) {
    togglePick(person, false);
    // The chip pressed is gone: the field keeps the keyboard in the picker.
    searchField?.focus();
  }

  function errorSentence(error: unknown, summary: string, reasonByCode: Partial<Record<ApiError["code"], string>>) {
    const reason = error instanceof ApiError ? reasonByCode[error.code] : undefined;
    return reason ? strings.errors.withReason(summary, reason) : describeError(error, summary);
  }

  async function submit() {
    if (friends.length === 0) {
      onaddfriend();
      return;
    }
    if (picked.length === 0) {
      return;
    }
    isBusy = true;
    errorMessage = "";
    try {
      if (group) {
        await addToGroup(group);
      } else {
        await startConversation();
      }
    } finally {
      isBusy = false;
    }
  }

  async function startConversation() {
    try {
      await client.startConversation(
        picked.map((person) => person.id),
        isCreatingGroup ? groupName : "",
      );
    } catch (error) {
      errorMessage = isCreatingGroup
        ? errorSentence(error, strings.groups.createFailed, { NOT_FOUND: strings.groups.cannotJoin })
        : describeError(error, strings.members.openConversationFailed);
      return;
    }
    hasSucceeded = true;
    onclose();
  }

  /** One request per person, in the order picked; on a refusal the rest stay picked. */
  async function addToGroup(target: DirectMessageChannel) {
    const added: string[] = [];
    for (const person of picked) {
      try {
        await client.addGroupParticipant(target.id, person.id);
        added.push(displayName(person));
      } catch (error) {
        const refusal = errorSentence(error, strings.groups.addFailed(displayName(person)), {
          NOT_FOUND: strings.groups.addNotFound,
          LIMIT_REACHED: strings.groups.addFull,
        });
        // The page behind the dialog is inert: who joined is said in the dialog's own alert.
        errorMessage = added.length > 0 ? `${strings.groups.added(added)} ${refusal}` : refusal;
        return;
      }
    }
    onadded(added);
    hasSucceeded = true;
    onclose();
  }
</script>

<ModalDialog
  {title}
  frameIcon={group ? "user-plus" : "chat-circle"}
  subtitle={candidates.length === 0 ? "" : group ? strings.groups.addSubtitle : strings.groups.pickerSubtitle}
  {errorMessage}
  {isBusy}
  {submitLabel}
  {submitIcon}
  isSubmitEnabled={friends.length === 0 || picked.length > 0}
  shouldReturnFocusToOpener={() => !hasSucceeded}
  {onclose}
  onsubmit={() => void submit()}
  {fallbackFocus}
>
  {#if friends.length === 0}
    <!-- Nobody to pick yet: Melli, and the way to get someone as the dialog's action. -->
    <div class="picker-card flex flex-wrap items-center gap-(--mw-component-people-picker-empty-gap) rounded-(--mw-component-people-picker-empty-radius) bg-(--mw-component-people-picker-empty-background) p-(--mw-component-people-picker-empty-padding)">
      <Melli sizeToken="--mw-component-people-picker-empty-melli-size" />
      <div class="flex min-w-0 flex-[1_1_12rem] flex-col gap-2xs">
        <p class="type-heading-md text-(--mw-component-people-picker-empty-title)">{strings.groups.noFriendsTitle}</p>
        <p class="type-body text-(--mw-component-people-picker-empty-text)">{strings.groups.noFriends}</p>
      </div>
    </div>
  {:else if candidates.length === 0}
    <p class="type-body-lg text-text-secondary">{strings.groups.everyoneIsIn}</p>
  {:else}
    <div class="flex flex-col">
      <!-- The friends picked sit in the field as chips, on the typing's baseline. -->
      <div
        class="picker-search flex min-h-(--mw-component-people-picker-search-height) flex-wrap items-baseline gap-(--mw-component-people-picker-chip-gap) rounded-[calc(var(--mw-component-people-picker-search-height)/2)] bg-(--mw-component-people-picker-search-background) ps-(--mw-component-people-picker-search-padding-start) pe-(--mw-component-people-picker-search-padding-end) py-[calc((var(--mw-component-people-picker-search-height)-var(--mw-component-people-picker-chip-height))/2)]"
      >
        {#if picked.length > 0}
          <ul aria-label={strings.groups.picked} class="contents">
            {#each picked as person (person.id)}
              <li class="contents">
                <button
                  type="button"
                  aria-label={strings.groups.unpick(displayName(person))}
                  class="picker-chip inline-flex min-h-(--mw-component-people-picker-chip-height) max-w-full items-center gap-(--mw-component-people-picker-chip-content-gap) rounded-[calc(var(--mw-component-people-picker-chip-height)/2)] bg-(--mw-component-people-picker-chip-background) ps-(--mw-component-people-picker-chip-padding-start) pe-(--mw-component-people-picker-chip-padding-end) text-start type-user-panel-name text-(--mw-component-people-picker-chip-text) hover:bg-(--mw-component-people-picker-chip-background-hover) focus-visible:focus-ring"
                  onclick={() => unpick(person)}
                >
                  <Avatar user={person} sizeToken="--mw-component-people-picker-chip-avatar-size" />
                  <span class="min-w-0 break-words">{displayName(person)}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
        <input
          bind:this={searchField}
          bind:value={query}
          type="search"
          autocomplete="off"
          data-initial-focus=""
          aria-label={strings.groups.search}
          placeholder={strings.groups.searchPlaceholder}
          aria-describedby="{id}-room"
          aria-controls="{id}-list"
          class="h-(--mw-component-people-picker-chip-height) min-w-(--mw-component-people-picker-search-min-width) flex-1 bg-transparent type-body-lg text-(--mw-component-people-picker-search-text) outline-none placeholder:text-(--mw-component-people-picker-search-placeholder)"
          onkeydown={pickFromSearch}
        />
      </div>

      <!-- On a short window the panel scrolls alone: a list scrolling inside it would make two. -->
      <div
        id="{id}-list"
        class="mt-(--mw-component-people-picker-list-margin-top) [@media(min-height:44rem)]:max-h-(--mw-component-people-picker-list-max-height) [@media(min-height:44rem)]:overflow-y-auto pb-(--mw-component-people-picker-row-lip-height) [scrollbar-width:thin]"
      >
        {#if shown.length === 0}
          <p class="type-body text-text-muted">{strings.groups.noMatch(query.trim())}</p>
        {:else}
          <ul aria-label={strings.groups.search} class="flex flex-col gap-(--mw-component-people-picker-list-gap)">
            {#each shown as person (person.id)}
              {@const isChecked = isPicked(person.id)}
              {@const isFull = room === 0 && !isChecked}
              {@const presence = client.presenceOf(person.id)}
              {@const name = displayName(person)}
              <li>
                <label
                  class={[
                    "picker-row flex min-h-(--mw-component-people-picker-row-min-height) items-center gap-(--mw-component-people-picker-row-content-gap) rounded-[calc(var(--mw-component-people-picker-row-min-height)/2)] bg-(--picker-row-fill) ps-(--mw-component-people-picker-row-padding-start) pe-(--mw-component-people-picker-row-padding-end) has-[:focus-visible]:focus-ring",
                    isChecked && "is-picked",
                    isFull ? "cursor-not-allowed opacity-(--mw-component-button-disabled-opacity)" : "cursor-pointer",
                  ]}
                >
                  <Avatar
                    user={person}
                    sizeToken="--mw-component-people-picker-friend-avatar-size"
                    {presence}
                    ringColorToken="--picker-row-fill"
                    statusSizeToken="--mw-component-people-picker-status-size"
                  />
                  <span aria-hidden="true" class="flex min-w-0 flex-1 flex-col">
                    <span class="picker-name break-words type-heading-md">{name}</span>
                    <span class="picker-status type-body-sm">{strings.presence[presence]}</span>
                  </span>
                  <!-- Native, so Space, the screen reader's "checked" and forced colours come free. -->
                  <input
                    type="checkbox"
                    class="sr-only"
                    aria-label="{name}, {strings.presence[presence]}"
                    checked={isChecked}
                    disabled={isFull}
                    aria-describedby={isFull ? `${id}-room` : undefined}
                    onchange={(event) => togglePick(person, event.currentTarget.checked)}
                  />
                  <span
                    aria-hidden="true"
                    class="picker-check grid size-(--mw-component-people-picker-check-size) shrink-0 place-items-center rounded-full"
                  >
                    {#if isChecked}
                      <Icon name="check" class="picker-check-icon size-(--mw-component-people-picker-check-icon-size)" />
                    {/if}
                  </span>
                </label>
              </li>
            {/each}
          </ul>
        {/if}
      </div>

      <p id="{id}-room" aria-live="polite" class="mt-xs px-(--mw-component-people-picker-counter-padding-inline) type-body text-(--mw-component-people-picker-counter-text)">
        <b class="font-bold text-(--mw-component-people-picker-counter-number)">{picked.length}</b>
        {group ? strings.groups.pickedOutOfRoom(pickableCount) : strings.groups.pickedOutOf(pickableCount)}
      </p>
    </div>

    {#if isCreatingGroup}
      <TextField
        id="{id}-name"
        label={strings.groups.groupName}
        bind:value={groupName}
        helper={strings.groups.groupNameHelper}
        placeholder={strings.groups.participantNames(picked.map(displayName))}
        maxlength={MAXIMUM_GROUP_CONVERSATION_NAME_LENGTH}
        autocomplete="off"
      />
    {/if}
  {/if}
</ModalDialog>

<style>
  .picker-card {
    box-shadow: 0 var(--mw-component-people-picker-empty-lip-height) 0 0 var(--mw-component-people-picker-empty-lip);
  }
  /* The search's sunken top edge; focused, a ring all the way round, bottom included. */
  .picker-search {
    box-shadow: inset 0 var(--mw-component-people-picker-search-inset-height) 0 0 var(--mw-component-people-picker-search-inset);
  }
  .picker-search:has(input:focus) {
    box-shadow:
      inset 0 var(--mw-component-people-picker-search-inset-height) 0 0 var(--mw-component-people-picker-search-inset),
      0 0 0 var(--mw-component-people-picker-focus-ring-width) var(--mw-component-people-picker-focus-ring);
  }
  .picker-chip {
    box-shadow: 0 var(--mw-component-people-picker-chip-lip-height) 0 0 var(--mw-component-people-picker-chip-lip);
    animation: picker-pop-in calc(2 * var(--mw-component-icon-button-icon-spring-response)) var(--mw-icon-spring) both;
  }
  /* The row's fill is a variable: the status shape's cut-out ring follows it under the pointer. */
  .picker-row {
    --picker-row-fill: var(--mw-component-people-picker-row-background);
    box-shadow: 0 var(--mw-component-people-picker-row-lip-height) 0 0 var(--mw-component-people-picker-row-lip);
    transition: background-color var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .picker-row:not(.cursor-not-allowed):hover {
    --picker-row-fill: var(--mw-component-people-picker-row-fill-hover);
  }
  .picker-row.is-picked {
    --picker-row-fill: var(--mw-component-people-picker-row-background-selected);
    box-shadow: 0 var(--mw-component-people-picker-row-lip-height) 0 0 var(--mw-component-people-picker-row-lip-selected);
  }
  .picker-row.is-picked:hover {
    --picker-row-fill: var(--mw-component-people-picker-row-background-selected-hover);
  }
  .picker-name {
    color: var(--mw-component-people-picker-name-text);
  }
  .picker-status {
    color: var(--mw-component-people-picker-status-text);
  }
  .is-picked .picker-name {
    color: var(--mw-component-people-picker-name-text-selected);
  }
  .is-picked .picker-status {
    color: var(--mw-component-people-picker-status-text-selected);
  }
  .picker-check {
    background: var(--mw-component-people-picker-check-background);
    box-shadow: inset 0 var(--mw-component-people-picker-check-inset-height) 0 0 var(--mw-component-people-picker-check-inset);
  }
  .is-picked .picker-check {
    background: var(--mw-component-people-picker-check-background-selected);
    color: var(--mw-component-people-picker-check-icon);
    box-shadow: none;
  }
  /* The check springs in, as a chip does; reduced motion: at once. */
  .picker-check :global(.picker-check-icon) {
    animation: picker-pop-in calc(2 * var(--mw-component-icon-button-icon-spring-response)) var(--mw-icon-spring) both;
  }
  @media (prefers-reduced-motion: reduce) {
    .picker-chip,
    .picker-check :global(.picker-check-icon) {
      animation: none;
    }
  }
  @keyframes picker-pop-in {
    from {
      scale: 0.6;
      opacity: 0;
    }
    40% {
      opacity: 1;
    }
  }
</style>
