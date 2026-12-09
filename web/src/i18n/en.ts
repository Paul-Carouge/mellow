// The English catalogue: the source of truth for every string the web client shows or announces
// (ADR-0022 §7). `fr.ts` is typed against it, so a key missing there fails `npm run check`.

import type { ApiError } from "../lib/api";
import {
  MAXIMUM_COUNTED_UNREAD_MENTIONS,
  MAXIMUM_EMOJIS_PER_GUILD_AND_KIND,
  MAXIMUM_EMOJI_NAME_LENGTH,
  MAXIMUM_EMOJI_UPLOAD_BYTES,
  MAXIMUM_SOUNDS_PER_GUILD,
  MAXIMUM_SOUND_NAME_LENGTH,
  MINIMUM_EMOJI_NAME_LENGTH,
  MINIMUM_SOUND_NAME_LENGTH,
} from "../lib/protocol";
import { MAXIMUM_SOUND_SOURCE_BYTES } from "../lib/soundboard";
import { ENGLISH_SLASH_COMMANDS } from "./english-slash-commands";
import { pluralChooser } from "./plural";

const plural = pluralChooser("en");
const count = (value: number) => value.toLocaleString("en");
const EMOJI_UPLOAD_KILOBYTES = MAXIMUM_EMOJI_UPLOAD_BYTES / 1024;
const EMOJI_NAME_LENGTHS = `${MINIMUM_EMOJI_NAME_LENGTH} to ${MAXIMUM_EMOJI_NAME_LENGTH}`;
const SOUND_NAME_LENGTHS = `${MINIMUM_SOUND_NAME_LENGTH} to ${MAXIMUM_SOUND_NAME_LENGTH}`;
const SOUND_SOURCE_MEGABYTES = MAXIMUM_SOUND_SOURCE_BYTES / (1024 * 1024);

/** "#general", "#general and Ana", "#general, Ana and #news": a forward's places (at most five). */
function placesInEnglish(places: readonly string[]): string {
  return places.length <= 1 ? (places[0] ?? "") : `${places.slice(0, -1).join(", ")} and ${places.at(-1) ?? ""}`;
}

/** "Ana", "Ana and Bob", "Ana, Bob and Chloé", then "Ana, Bob and 2 others"; "Just you" for nobody. */
function participantNamesInEnglish(names: readonly string[]): string {
  const [first, second, third] = names;
  if (first === undefined) {
    return "Just you";
  }
  if (second === undefined) {
    return first;
  }
  if (names.length === 2) {
    return `${first} and ${second}`;
  }
  if (names.length === 3 && third !== undefined) {
    return `${first}, ${second} and ${third}`;
  }
  const others = names.length - 2;
  return `${first}, ${second} and ${count(others)} ${plural(others, { one: "other", other: "others" })}`;
}

function memberCountInEnglish(members: number): string {
  return `${count(members)} ${plural(members, { one: "member", other: "members" })}`;
}

export const en = {
  common: {
    cancel: "Cancel",
    close: "Close",
    tryAgain: "Try again",
    save: "Save",
    saving: "Saving…",
    edit: "Edit",
    delete: "Delete",
    online: "Online",
    offline: "Offline",
    /** A name followed by its unread state, for screen readers. */
    withUnread: (name: string) => `${name}, unread`,
    unreadSuffix: ", unread",
    /** A name followed by its red badge's count, for screen readers: "general, 3 mentions". */
    withMentions: (name: string, mentions: number) =>
      mentions >= MAXIMUM_COUNTED_UNREAD_MENTIONS
        ? `${name}, ${count(MAXIMUM_COUNTED_UNREAD_MENTIONS - 1)}+ mentions`
        : `${name}, ${plural(mentions, { one: `${count(mentions)} mention`, other: `${count(mentions)} mentions` })}`,
    readOnly: "read-only",
    someone: "Someone",
  },

  /** Status names, keyed by the protocol's values (DESIGN.md §2.3). */
  presence: {
    online: "Online",
    idle: "Idle",
    do_not_disturb: "Do not disturb",
    offline: "Offline",
    invisible: "Invisible",
  },

  errors: {
    /** "Couldn't sign in: the login or the password is wrong." */
    withReason: (summary: string, reason: string) => `${summary}: ${reason}`,
    unknownReason: "something went wrong. Try again.",
    reasons: {
      NETWORK: "the instance could not be reached. Try again.",
      INVALID_CREDENTIALS: "the login or the password is wrong.",
      USERNAME_TAKEN: "this name is taken.",
      EMAIL_TAKEN: "this email already has an account.",
      REGISTRATION_CLOSED: "this instance does not accept new accounts.",
      VALIDATION_FAILED: "the instance refused what was entered.",
      RATE_LIMITED: "too many attempts. Wait a moment and try again.",
      SERVER_BUSY: "the instance is busy. Try again in a moment.",
      MISSING_PERMISSIONS: "you don't have the permission to do that here.",
      NOT_FOUND: "it no longer exists, or you can't see it.",
      INVALID_INVITE: "this invite is unknown, expired or used up.",
      BANNED: "you are banned from this server.",
      OWNER_CANNOT_LEAVE: "the owner cannot leave their own server.",
      LIMIT_REACHED: "a limit of this instance is reached.",
      FILE_TOO_LARGE: "the file is larger than this instance accepts.",
      CONFLICT: "someone else changed it at the same time. Try again.",
      INVALID_TWO_FACTOR_CODE: "the code is wrong, already used or too old.",
      OFFERED_ROLE_ABOVE_STAFF: "this role is offered in a role menu or on joining: it must stay below the moderation roles.",
    } satisfies Partial<Record<ApiError["code"], string>>,
  },

  app: {
    unreachableTitle: "This instance can't be reached right now.",
    unreachableBody: "Check your connection, then try again.",
    /** While a part of the client loaded on demand (the settings, some dialogs) downloads. */
    loadingPart: "Loading…",
    /** That part could not download: usually the instance was updated since this tab opened. */
    partUnavailableTitle: "Mellow needs to reload",
    partUnavailableBody: "This part couldn't load, most likely because the instance was updated. Reload the page to continue.",
    reload: "Reload",
  },

  connection: {
    connecting: "Connecting…",
    reconnecting: "Connection lost. Reconnecting…",
    stillReconnecting: "Still trying to reconnect. Messages you send will wait until you're back.",
    retryNow: "Retry now",
    offline: "You're offline. Showing saved messages.",
    backOnline: "Back online",
  },

  clientUpdate: {
    ready: "A new version of Mellow is ready.",
    readyShort: "New version ready",
    apply: "Update",
  },

  time: {
    todayAt: (time: string) => `Today at ${time}`,
    yesterdayAt: (time: string) => `Yesterday at ${time}`,
  },

  fileSize: {
    // Below 1024, so never grouped: "1023 bytes".
    bytes: (bytes: number) => plural(bytes, { one: `${bytes} byte`, other: `${bytes} bytes` }),
    inUnit: (value: string, unit: "KB" | "MB" | "GB") => `${value} ${unit}`,
  },

  /** After the faces, before the dots (owner's mockup 9A, 2026-12-08): the dots say "…". */
  typing: {
    isTyping: " is typing",
    and: " and ",
    areTyping: " are typing",
    listSeparator: ", ",
    andOthersAreTyping: (others: number) =>
      ` and ${count(others)} ${plural(others, { one: "other", other: "others" })} are typing`,
    /** The disc after the first three faces: "+6". */
    moreFaces: (others: number) => `+${count(others)}`,
  },

  signIn: {
    signInTitle: (instance: string) => `Sign in to ${instance}`,
    registerTitle: (instance: string) => `Create an account on ${instance}`,
    signInSubtitle: "Your account is hosted on this instance.",
    registerSubtitle: "Your account will live on this instance.",
    email: "Email",
    username: "Name",
    usernameHelper: "2 to 32 characters: letters, digits, spaces, dots, dashes and underscores. Nobody else here can have it, whatever the capitals or accents.",
    password: "Password",
    passwordLengthHelper: (minimum: number) => `At least ${count(minimum)} characters.`,
    login: "Name or email",
    signIn: "Sign in",
    signingIn: "Signing in…",
    createAccount: "Create account",
    creatingAccount: "Creating account…",
    hasAccount: "Already have an account?",
    hasNoAccount: "No account yet?",
    createAnAccount: "Create an account",
    signInFailed: "Couldn't sign in",
    registerFailed: "Couldn't create your account",
    showPassword: "Show password",
    /** Replaces the subtitle when the instance ended the session (expired, or signed out elsewhere). */
    sessionEnded: (instance: string) => `Your session on ${instance} has ended. Sign in again to keep chatting.`,
    loginMissing: "Enter your name or email.",
    passwordMissing: "Enter your password.",
    emailMissing: "Enter your email.",
    emailMalformed: "Enter an email address, like ana@example.org.",
    usernameMissing: "Choose a name.",
    newPasswordMissing: "Choose a password.",
  },

  rail: {
    servers: "Servers",
    directMessages: "Direct messages",
    addServer: "Add a server",
  },

  shell: {
    serversAndChannels: "Servers and channels",
    membersOf: (server: string) => `Members of ${server}`,
    /** The handles between the columns of the wide layout (DESIGN.md 4.5). */
    resizeChannels: "Resize the channel list",
    resizeMembers: "Resize the member list",
    resizeSearchResults: "Resize the search results",
    columnWidth: (pixels: number) => `${count(pixels)} pixels wide`,
  },

  sidebar: {
    directMessages: "Direct messages",
    serverMenu: "Server menu",
    invitePeople: "Invite people",
    createChannel: "Create channel",
    createCategory: "Create category",
    serverSettings: "Server settings",
    leaveServer: "Leave server",
    channelsIn: (server: string) => `Channels in ${server}`,
    noConversationsTitle: "No conversations yet",
    noConversations: "Message a friend, or someone from a server's member list.",
    friends: "Friends",
    /** The Friends entry's name, with the count its red badge shows. */
    friendsWithRequests: (incoming: number) =>
      incoming > 0
        ? `Friends, ${count(incoming)} ${plural(incoming, { one: "friend request", other: "friend requests" })}`
        : "Friends",
    noChannelsYet: "No channels yet. Create the first one to get the conversation going.",
    createAChannel: "Create a channel",
    noVisibleChannelsYet: "No channels you can see yet. Ask a moderator for access.",
    createChannelIn: (category: string) => `Create a channel in ${category}`,
    editChannel: (channel: string) => `Edit channel ${channel}`,
  },

  /** Moving channels and categories (DESIGN.md §5.3): what is read out, and what went wrong. */
  channelOrder: {
    channelMovedUp: (channel: string) => `Moved #${channel} up.`,
    channelMovedDown: (channel: string) => `Moved #${channel} down.`,
    channelMovedTo: (channel: string, category: string) => `Moved #${channel} to ${category}.`,
    channelMovedOut: (channel: string) => `Moved #${channel} out of any category.`,
    categoryMovedUp: (category: string) => `Moved ${category} up.`,
    categoryMovedDown: (category: string) => `Moved ${category} down.`,
    categoryMoved: (category: string) => `Moved ${category}.`,
    channelMoveFailed: "Couldn't move the channel",
    categoryMoveFailed: "Couldn't move the category",
    moveTitle: (channel: string) => `Move #${channel}`,
    moveSubtitle: "It goes to the end of the category you choose.",
    destination: "Category",
    noCategory: "No category",
    currentPlace: "Here now",
    move: "Move channel",
    moving: "Moving…",
  },

  /** Deleting a channel or a category, and renaming a category (DESIGN.md §5.3, §8). */
  channelRemoval: {
    deleteChannel: "Delete channel",
    deleteCategory: "Delete category",
    renameCategory: "Rename category",
    channelTitle: (channel: string) => `Delete #${channel}?`,
    channelBody: "All messages in this channel will be deleted for everyone. This can't be undone.",
    confirmLabel: (channel: string) => `Type ${channel} to confirm`,
    categoryTitle: (category: string) => `Delete the category ${category}?`,
    categoryBody: "Its channels stay, without a category. This can't be undone.",
    deleting: "Deleting…",
    channelDeleteFailed: "Couldn't delete the channel",
    categoryDeleteFailed: "Couldn't delete the category",
    channelDeleted: (channel: string) => `Deleted #${channel}.`,
    categoryDeleted: (category: string) => `Deleted the category ${category}.`,
    renaming: "Renaming…",
    renameFailed: "Couldn't rename the category",
    categoryRenamed: (category: string) => `Category renamed to ${category}.`,
  },

  userCard: {
    muteMicrophone: "Mute microphone",
    unmuteMicrophone: "Unmute microphone",
    deafen: "Deafen",
    undeafen: "Undeafen",
    userSettings: "User settings",
    /** The avatar and name button that opens the status menu. */
    statusButtonLabel: (person: string, status: string, customStatus: string | null) =>
      `${person}, ${status}${customStatus ? `, ${customStatus}` : ""}. Set your status`,
    statusMenu: "Your status",
    doNotDisturbHint: "You won't get notifications",
    invisibleHint: "You'll look offline",
    setCustomStatus: "Set a custom status",
    editCustomStatus: "Edit custom status",
    copyUserId: "Copy user ID",
    userIdCopied: "User ID copied",
    copyUserIdFailed: "Couldn't copy your user ID. Allow clipboard access and try again.",
    statusFailed: "Couldn't change your status",
  },

  /** Voice channels (DESIGN.md §5.3, docs/design/web-voice-channels.md, ADR-0030). */
  voice: {
    someone: "Someone",
    voiceChannel: "Voice channel",
    voiceChannelDescription: "Talk together, live.",
    /** A voice channel row: "lounge, voice channel, 2 of 5 people, you're here". */
    rowLabel: (channel: string, people: number, limit: number | null, isHere: boolean, canConnect: boolean) =>
      [
        `${channel}, voice channel`,
        people > 0 || limit !== null
          ? limit !== null
            ? `${count(people)} of ${count(limit)} people`
            : `${count(people)} ${plural(people, { one: "person", other: "people" })}`
          : "",
        isHere ? "you're here. Show the call" : "",
        canConnect ? "" : "you can't connect",
      ]
        .filter(Boolean)
        .join(", "),
    /** The participants list under a voice channel. */
    participantsIn: (channel: string) => `In ${channel}`,
    microphoneOff: "microphone off",
    soundOff: "sound off",
    cannotSpeak: "can't speak here",
    /** "Ana, microphone off". */
    participantLabel: (person: string, states: readonly string[]) => [person, ...states].join(", "),
    peerJoined: (person: string, channel: string) => `${person} joined ${channel}.`,
    peerLeft: (person: string, channel: string) => `${person} left ${channel}.`,
    panel: "Voice connection",
    connecting: "Connecting…",
    connected: "Voice connected",
    reconnecting: "Reconnecting…",
    /** Read out as the panel's state changes. */
    connectingTo: (channel: string) => `Connecting to ${channel}…`,
    connectedTo: (channel: string) => `Voice connected to ${channel}.`,
    reconnectingTo: (channel: string) => `Voice reconnecting to ${channel}…`,
    disconnected: "Voice disconnected.",
    /** The panel's channel line, a button to the server. */
    openServer: (channel: string, server: string) => `${channel} in ${server}. Open ${server}`,
    latency: (milliseconds: number) => `Latency: ${count(milliseconds)} ms`,
    latencyMeasuring: "Measuring latency…",
    latencyQuality: { good: "good connection", medium: "fair connection", poor: "poor connection" },
    disconnect: "Disconnect",
    join: "Join",
    leave: "Leave",
    userLimit: "User limit",
    userLimitHelper: "How many people can be in the channel at once.",
    unlimited: "Unlimited",
    userLimitOption: (limit: number) => `${count(limit)} ${plural(limit, { one: "person", other: "people" })}`,
    microphoneProblems: {
      denied: "Your browser blocks the microphone. Allow it in the site settings next to the address, then unmute.",
      missing: "No microphone found: you can listen. Plug one in, then unmute.",
      busy: "Another app is using your microphone. Close it, then unmute.",
      unavailable: "This page can't use a microphone. Open Mellow over HTTPS to speak.",
    },
    couldNotJoin: (channel: string) => `Couldn't join ${channel}`,
    disconnectedFrom: (channel: string) => `Disconnected from ${channel}`,
    movedElsewhere: "Voice moved",
    unsupportedTitle: "Voice isn't available in this browser",
    unsupported: "Use a recent version of Firefox, Chrome, Edge or Safari.",
    noAnswer: "The instance didn't answer. Check your connection, then try again.",
    unreachable: "Sound couldn't reach the instance. Its voice port may be closed: tell its administrator.",
    connectionLost: "The connection was lost and didn't come back.",
    refusals: {
      missing_permissions: "You don't have permission to connect to this channel.",
      channel_full: "The channel is full. Try again when someone leaves.",
      instance_full: "This instance has as many people in voice as it allows. Try again later.",
      invalid_offer: "The instance refused your browser's audio setup. Reload the page, then try again.",
      voice_unavailable: "Voice isn't turned on on this instance. Its administrator can turn it on.",
      rate_limited: "Too many attempts. Wait a few seconds, then try again.",
    },
    disconnections: {
      moved_elsewhere: "You joined voice from another tab or device.",
      permissions_changed: "Your permissions in this channel changed.",
      channel_deleted: "The channel was deleted.",
      removed_from_guild: "You're no longer a member of this server.",
      media_timeout: "Your sound stopped reaching the instance.",
      call_ended: "The call ended: nobody answered.",
      server_stopping: "The instance is restarting.",
    },
    /** A reason a newer instance sends that this client does not know. */
    unknownReason: "The instance ended the connection.",
    // Stage 16.3: the panel's hints, and a participant's menu.
    mutedForYou: "muted for you",
    pushToTalkHint: (key: string) => `Push to talk: ${key}`,
    pushToTalkNoKey: "Push to talk has no key yet: choose one in User settings, Voice.",
    inputDeviceMissing: "Your chosen microphone is unplugged: Mellow uses the default one until it's back.",
    outputDeviceMissing: "Your chosen output is unplugged: sound plays through the default one until it's back.",
    userVolume: "User volume",
    muteForMe: "Mute for me",
  },

  // Screen sharing in voice channels (ADR-0037, docs/design/web-screen-sharing.md).
  screenShare: {
    share: "Share your screen",
    stop: "Stop sharing",
    /** The chip beside someone who shares, as on Discord. */
    live: "LIVE",
    youAreSharing: "You're sharing your screen",
    /** Read after a participant's name. */
    sharesScreen: "sharing their screen",
    watch: (person: string) => `Watch ${person}'s screen`,
    yourShare: "Your screen is shared",
    joinToWatch: (channel: string) => `Join ${channel} to watch`,
    cannotWatch: "This browser can't show shared screens.",
    screenOf: (person: string) => `${person}'s screen`,
    connecting: "Connecting to the screen…",
    ended: (person: string) => `${person} stopped sharing their screen.`,
    close: "Stop watching",
    fullscreen: "Full screen",
    exitFullscreen: "Exit full screen",
    /** The picture is late, paused by the instance, or the stream's sound. */
    slow: (person: string) => `${person}'s picture isn't coming through. Check your connection, or close and reopen their screen.`,
    paused: "Your connection is too slow for this picture. It comes back as soon as it can.",
    /** The screen is sent in H.264 (ADR-0052), which this browser does not decode. */
    undecodable: "This browser can't play this screen's picture (H.264). Watch it from another browser.",
    streamVolume: "Stream volume",
    muteStream: "Mute the stream",
    hasSound: "With sound",
    noSound: "No sound",
    noSoundDetail: (person: string) => `No sound is coming from ${person}'s screen.`,
    deafened: "Deafened",
    /** The share pill's menu: what is shared, its quality, its sound, and Stop. */
    optionsMenu: "Screen share options",
    /** The live share pill and its menu (voice panel v2, owner 2026-12-08). */
    yourScreen: "Your screen",
    livePillLabel: (quality: string) => `Your screen, ${quality}: share options`,
    qualityValue: (quality: string) => `${quality} · 30 fps`,
    sharedSoundRow: "Shared sound",
    backToOptions: "Back to the share options",
    qualityGroup: "Quality",
    qualityHints: { "720p": "30 fps, the lightest", "1080p": "30 fps, sharp text", "1440p": "30 fps, for large screens" },
    soundGroup: "Sound",
    soundFromScreen: "Shared screen",
    soundFromScreenHint: "If you tick “Share audio”",
    systemSoundHint: "Everything your computer plays",
    /** Under a microphone or other input: the share's sound is not a voice, so muting does not stop it. */
    heardWhenMutedHint: "Heard even with your mic muted",
    mutedMicrophoneHeard: "Your muted mic can still be heard in your share",
    audioInputHint: "An audio input",
    /** What your share sends as sound, under the live line. */
    sharedSound: { screen: "Sound: shared screen", input: (source: string) => `Sound: ${source}`, none: "No sound" },
    soundNotices: {
      "no-sound": {
        "tab-or-screen": "To add some, share a tab or your entire screen and tick “Share audio”, or choose a sound source.",
        tab: "Your browser only shares a tab's sound (tick “Share tab audio”). For an app or your whole computer, choose a sound source.",
        "sound-source": "Your browser doesn't share a screen's sound. Choose a sound source to add some.",
      },
      "source-unavailable": "The chosen sound source couldn't open. Your share uses the shared screen's sound, if it has any.",
    },
    soundHelp: {
      open: "Share one app's sound",
      title: "Share sound on Linux",
      wholeComputerTitle: "Everything your computer plays",
      wholeComputer:
        "Choose “Monitor of …” followed by your output as the share's sound. It also picks up the call's voices: send Mellow's sound to another output, such as headphones, to keep them out.",
      oneAppTitle: "One app only",
      createOutput: "In a terminal, create an output named Partage-Mellow:",
      keepHearing: "To keep hearing the app, send that output on to your speakers:",
      moveApp: "In your sound settings (or pavucontrol), send the app to “Partage-Mellow”.",
      chooseMonitor: "Here, choose “Monitor of Partage-Mellow” as the share's sound.",
      footnote: "These commands work with PipeWire and PulseAudio. The output goes away when you restart: run them again then.",
      copy: "Copy",
      copied: "Copied",
      copyCommand: (step: number) => `Copy the command of step ${step}`,
      commandCopied: "Command copied",
      copyFailed: "Couldn't copy the command. Select it and copy it by hand.",
      close: "Close",
    },
    problems: {
      denied: "Screen sharing cancelled.",
      unsupported: "This browser couldn't share your screen. Try a recent Firefox, Chrome or Edge.",
      stopped: "The instance stopped your screen share, perhaps because your Video permission was removed. Share again to carry on.",
      missing_permissions: "You need the Video permission in this channel to share your screen. Ask someone who manages the server.",
      too_many_cameras: "Too many videos are already shared in this channel or on this instance. Try again when one ends.",
      video_unavailable: "Video is turned off on this instance. Its administrator can turn it on.",
    },
  },

  camera: {
    turnOn: "Turn on camera",
    turnOff: "Turn off camera",
    starting: "Starting camera…",
    /** Read out once the camera is on. */
    isOn: "Your camera is on",
    optionsMenu: "Camera options",
    /** The camera pebble's tooltip: its choice opens on a right-click or a long press. */
    chooseHint: "Right-click to choose your camera",
    chooseGroup: "Camera",
    defaultCamera: "Default camera",
    namesHidden: "Names show once a camera is allowed",
    /** Read after a participant's name. */
    cameraOn: "camera on",
    show: (person: string) => `See ${person}'s camera`,
    yourCamera: "Your camera is on",
    joinToSee: (channel: string) => `Join ${channel} to see it`,
    problems: {
      denied: "Your browser blocks the camera. Allow it in the site settings, next to the address, then turn it on again.",
      "not-found": "No camera found. Plug one in, then turn it on again.",
      "in-use": "Another application is using your camera. Close it, then turn it on again.",
      unsupported: "This browser couldn't send your camera. Try a recent Firefox, Chrome or Edge.",
      ended: "Your camera was unplugged or taken by another application, so it turned off.",
      stopped: "The instance stopped your camera, perhaps because your Video permission was removed. Turn it on again to carry on.",
      missing_permissions: "You need the Video permission in this channel to turn on your camera. Ask someone who manages the server.",
      too_many_cameras: "Too many cameras are already on in this channel or on this instance. Try again when one turns off.",
      video_unavailable: "Video is turned off on this instance. Its administrator can turn it on.",
    },
  },

  /** Private calls in conversations (ADR-0062, DESIGN.md §5.6.3). */
  calls: {
    /** The header's and the profile's key; its name says whom. */
    call: "Call",
    /** A call's message where one line stands for it: a reply's quote, a notification. */
    callNoun: "Call",
    callPerson: (person: string) => `Call ${person}`,
    callGroup: (group: string) => `Call ${group}`,
    join: "Join",
    joinCall: "Join the call",
    showCall: "Show the call",
    /** The incoming call card, a landmark of its own. */
    incoming: "Incoming call",
    callsYou: (person: string) => `${person} is calling you`,
    callsYouIn: (person: string, group: string) => `${person} is calling you in ${group}`,
    isCallingYou: "is calling you",
    inGroup: (group: string) => `in ${group}`,
    answer: "Answer",
    decline: "Decline",
    /** Answering moves the user's voice: said before they press it. */
    answerLeaves: (place: string) => `Answering leaves ${place}.`,
    silentForDoNotDisturb: "Do not disturb: no ringtone",
    /** Read out when the card appears; the shortcut works wherever focus is. */
    announcement: (sentence: string) => `${sentence}. Ctrl+Enter to answer.`,
    /** The caller's view while others are rung. */
    ringing: (people: string) => `Ringing ${people}…`,
    hangUp: "Hang up",
    callWith: (place: string) => `Call with ${place}`,
    openConversation: (place: string) => `Call with ${place}. Open the conversation`,
    ongoing: "Ongoing call",
    peopleInCall: (people: number) => `${count(people)} ${plural(people, { one: "person", other: "people" })} in it`,
    missed: "Missed call",
    /** The caller's own call that nobody answered. */
    unanswered: "Unanswered call",
    ended: (duration: string) => `Call · ${duration}`,
    underAMinute: "under a minute",
    minutes: (minutes: number) => `${count(minutes)} min`,
    /** `minutes` comes with its two digits ("05"). */
    hoursAndMinutes: (hours: number, minutes: string) => `${count(hours)} h ${minutes}`,
    peerJoined: (person: string) => `${person} joined the call.`,
    peerLeft: (person: string) => `${person} left the call.`,
    couldNotCall: (place: string) => `Couldn't call ${place}`,
    failures: {
      "already-calling": "One of your calls is still ringing. Hang it up, or wait for an answer.",
      "rate-limited": "Too many calls at once. Wait a minute, then try again.",
      unreachable: "You can no longer call this conversation.",
      "voice-unavailable": "Voice is off on this instance. Its administrator can turn it on.",
      other: "The instance couldn't start the call. Check your connection, then try again.",
    },
    interruptedTitle: "Call interrupted",
    interrupted: "The instance is restarting and ended the call. Call again in a moment.",
    /** Refused, or cut off, because the conversation is no longer theirs to call in. */
    cannotJoin: "You can no longer take part in this call.",
    noAnswerTitle: "Nobody answered",
    noAnswer: "The call ended unanswered: declined, or 30 seconds of ringing without an answer.",
    callAgain: "Call again",
    /** The browser notification while the window is in the background. */
    notificationBody: "Incoming call on Mellow",
  },

  call: {
    viewOf: (channel: string) => `Call in ${channel}`,
    close: "Back to the chat",
    layout: "Layout",
    grid: "Grid",
    speaker: "Speaker",
    /** A toggle on each tile: the speaker view keeps that person large. */
    feature: (person: string) => `Put ${person} forward`,
    you: (person: string) => `${person} (you)`,
    startingCamera: "Starting your camera…",
    paused: "Connection too slow",
    /** The picture is sent in H.264 (ADR-0052), which this browser does not decode. */
    undecodable: "Picture not supported by this browser",
    overflow: (people: number) => `${count(people)} more in the call`,
    controls: "Call controls",
    shareScreen: "Share your screen",
    /** The pill counting since you joined, for screen readers; the pill itself shows the time. */
    length: (time: string) => `Call length: ${time}`,
    alone: "You're alone here for now.",
    /** Opens the server's invite dialog, or a group's "Add friends". */
    invite: "Invite someone",
    voiceSettings: "Voice settings",
  },

  soundboard: {
    soundboard: "Soundboard",
    open: "Open the soundboard",
    sounds: (server: string) => `${server}'s sounds`,
    help: "Enter plays a sound for everyone in the channel. Shift+F10 opens its options.",
    hint: "Right-click a sound to preview it or make it your join sound.",
    empty: (server: string) => `${server} has no sounds yet.`,
    emptyCanAdd: "Upload one and everyone in voice can play it.",
    emptyAsk: "Someone who manages expressions can add some.",
    addSounds: "Add sounds",
    blocks: {
      "not-connected": "Sounds play once you're connected.",
      "no-permission": "You don't have permission to use the soundboard in this channel.",
      "cannot-speak": "You can't speak in this channel, so your sounds wouldn't play.",
      deafened: "Turn your sound back on to play sounds.",
      "cooling-down": "Wait a moment between two sounds.",
    },
    soundLabel: (name: string, isJoinSound: boolean) => (isJoinSound ? `${name}, your join sound` : name),
    soundOptions: (name: string) => `Options for ${name}`,
    preview: "Preview for me",
    previewLabel: (name: string) => `Preview ${name}, for you only`,
    setJoinSound: "Make it my join sound",
    clearJoinSound: "Remove my join sound",
    joinSound: "Join sound",
    yourJoinSound: (name: string) => `Your join sound here: ${name}`,
    yourJoinSoundNotHere: (name: string) => `Your join sound, ${name}, doesn't play in this channel.`,
    joinSoundSet: (name: string) => `${name} now plays when you join a voice channel here.`,
    joinSoundCleared: "Join sound removed: the usual chime plays again.",
    joinSoundFailed: "Couldn't change your join sound",
    plays: (name: string) => (name ? `plays ${name}` : "plays a sound"),
    duration: (milliseconds: number) =>
      `${(milliseconds / 1000).toLocaleString("en", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} s`,
  },

  customStatus: {
    field: "Custom status",
    placeholder: "What are you up to?",
    charactersLeft: (left: number) =>
      left >= 0
        ? `${count(left)} ${plural(left, { one: "character", other: "characters" })} left`
        : `${count(-left)} ${plural(-left, { one: "character", other: "characters" })} too many`,
    save: "Save status",
    clear: "Clear status",
    failed: "Couldn't save your custom status",
    refused: "Couldn't save your custom status: remove line breaks and invisible characters, then try again.",
  },

  chat: {
    chat: "Chat",
    openNavigation: "Open servers and channels",
    goToLabel: "Go to a channel, server or person",
    goTo: "Go anywhere",
    memberList: "Member list",
    channelSettings: "Channel settings",
    /** Phones: the header's menu holding "Go anywhere", the pins and the channel settings. */
    moreOptions: "More options",
    markAsRead: "Mark as read",
    newMessagesSince: (newCount: number, isPartial: boolean, since: string) =>
      `${count(newCount)}${isPartial ? "+" : ""} new ${plural(isPartial ? 2 : newCount, { one: "message", other: "messages" })} since ${since}`,
    /** The unread bar on phones, where the sentence would wrap; screen readers still hear it whole. */
    newMessagesShort: (newCount: number, isPartial: boolean) => `${count(newCount)}${isPartial ? "+" : ""} new`,
    composerInChannel: (channel: string) => `Message #${channel}`,
    composerToPerson: (person: string) => `Message @${person}`,
    welcomeToChannel: (channel: string) => `Welcome to #${channel}`,
    channelStart: (channel: string) => `This is the start of the #${channel} channel.`,
    conversationStart: (person: string) => `This is the beginning of your direct message history with ${person}.`,
    composerToGroup: (group: string) => `Message ${group}`,
    groupStart: (people: string) => `This is the beginning of your group conversation with ${people}.`,
    replyingTo: "Replying to",
    replyHint: (person: string) => `Replying to ${person}. Escape cancels the reply.`,
    cancelReply: "Cancel reply",
    attachFiles: "Attach files",
    chooseEmoji: "Choose an emoji",
    /** Above the ":na" suggestions. */
    emojiSuggestionsTitle: (query: string) => `Emoji matching :${query}`,
    emojiSuggestionsCount: (suggestions: number) =>
      `${count(suggestions)} emoji. Up and Down to choose, Enter or Tab to insert.`,
    mentionSuggestionsTitle: (query: string) => `Mentions matching @${query}`,
    mentionSuggestionsCount: (suggestions: number) =>
      `${count(suggestions)} ${plural(suggestions, { one: "mention", other: "mentions" })}. Up and Down to choose, Enter or Tab to insert.`,
    /** Next to @everyone in the "@na" suggestions (ADR-0040). */
    everyoneMentionHint: "Notifies the whole channel",
    /** Next to a role in the "@na" suggestions, for screen readers and as a quiet label. */
    roleMentionHint: "Role",
    /** Above the "/" menu (docs/design/web-slash-menu.md). */
    slashCommandSuggestionsTitle: (query: string) => (query === "" ? "Formatting and commands" : `Commands matching /${query}`),
    slashCommandSuggestionsCount: (suggestions: number) =>
      `${count(suggestions)} ${plural(suggestions, { one: "command", other: "commands" })}. Up and Down to choose, Enter or Tab to apply.`,
    /** The selected word of a link written by "/link", typed over. */
    linkTextPlaceholder: "text",
    /** The "/" menu's commands; English names also find them in every language. */
    slashCommands: ENGLISH_SLASH_COMMANDS,
    sendMessage: "Send message",
    cannotSend: "You do not have permission to send messages in this channel.",
    /** The locked composer of a conversation with someone you blocked (ADR-0025). */
    youBlocked: (person: string) => `You blocked ${person}. Unblock them to send messages.`,
    dropToAttach: (target: string) => `Drop to attach to ${target}`,
    dropHint: "You can add a message before sending.",
    tooManyAttachments: (maximum: number) => `You can attach up to ${count(maximum)} files to one message.`,
    uploadsRunning: "Your files are still uploading. Send again once they're done.",
    messageCharactersLeft: (left: number) =>
      left >= 0
        ? `${count(left)} ${plural(left, { one: "character", other: "characters" })} left`
        : `${count(-left)} ${plural(-left, { one: "character", other: "characters" })} too many`,
    messageTooLong: (maximum: number) =>
      `Messages are at most ${count(maximum)} characters. Split this one into several messages.`,
    uploaded: (fileName: string) => `${fileName} uploaded.`,
    fileTooLarge: (fileName: string, size: string, instance: string) =>
      `${fileName} is ${size}, more than ${instance} accepts.`,
    uploadFailed: (fileName: string) => `Couldn't upload ${fileName}`,
    editFailed: "Couldn't edit the message",
    deleteFailed: "Couldn't delete the message",
    /** Why a message went back to the composer instead of being sent (the desktop client). */
    sendFailed: "Couldn't send the message",
    copyFailed: "Couldn't copy the text. Select it and copy it by hand.",
    loadingWorkspace: "Loading your servers and conversations…",
    noVisibleChannelsTitle: "No channels you can see",
    noVisibleChannelsBody: (server: string) => `Channels you can read in ${server} will show here.`,
  },

  messages: {
    loading: "Loading messages",
    startOf: (channel: string) => `Start of ${channel}`,
    loadFailed: (channel: string) => `Couldn't load messages in ${channel}.`,
    loadOlderFailed: "Couldn't load older messages.",
    messagesIn: (channel: string) => `Messages in ${channel}`,
    newSince: (time: string) => `New messages since ${time}`,
    newPill: "New",
    viewingOlder: "You're viewing older messages",
    jumpToPresent: "Jump to present",
    /** On the bottom jump bar when others wrote while the reader scrolled up (DESIGN.md §5.4). */
    jumpToPresentWithArrivals: (arrivals: number) => `Jump to present · ${count(arrivals)} new`,
    /** A day divider that is also the unread divider, read out as one separator. */
    dayAndNewSince: (day: string, time: string) => `${day}, new messages since ${time}`,
    originalUnavailable: "Original message was deleted or is not loaded",
    /** A role mention whose role this client does not know, shown after "@". */
    deletedRoleName: "deleted-role",
    /** `@everyone` in its chip, after the speaker disc (owner's validated mockup A, 2026-12-08). */
    everyoneMentionChip: "everyone",
    /** A mention chip read out: its words alone would sound like any other name. */
    mentionOf: (name: string) => `mention of ${name}`,
    /** A reply to someone you blocked: their words stay folded (ADR-0025). */
    blockedReply: "Blocked message",
    blockedRun: (messages: number) =>
      `${count(messages)} blocked ${plural(messages, { one: "message", other: "messages" })}`,
    showBlocked: "Show",
    hideBlocked: "Hide",
    /** A message read out, or its hidden author prefix: "Ana: hello". */
    authorSaid: (author: string, text: string) => `${author}: ${text}`,
    attachmentCount: (attachments: number) =>
      plural(attachments, { one: `${count(attachments)} attachment`, other: `${count(attachments)} attachments` }),
    edited: "(edited)",
    editedAt: (timestamp: string) => `Edited ${timestamp}`,
    mentionsYou: "Mentions you.",
    spoilerHidden: "Spoiler, select to reveal",
    /** Read out before a revealed spoiler's text. */
    spoilerRevealedPrefix: "Spoiler: ",
    copyCode: "Copy code",
    codeCopied: "Copied",
    codeCopiedAnnouncement: "Code copied",
    copyCodeFailedShort: "Couldn't copy",
    copyCodeFailed: "Couldn't copy the code. Select it and copy it by hand.",
    /** Under a folded code block. */
    showAllCode: (lines: number) => `Show all (${count(lines)} ${plural(lines, { one: "line", other: "lines" })})`,
    foldCode: "Collapse",
    editMessage: "Edit message",
    escTo: "Esc to",
    cancelLowercase: "cancel",
    enterTo: "· Enter to",
    saveLowercase: "save",
    cancelEditing: "Cancel editing",
    saveChanges: "Save changes",
    sending: "Sending…",
    notSent: "Not sent.",
    retry: "Retry",
    retryLabel: "Retry sending this message",
    deleteUnsentLabel: "Delete this unsent message",
    actions: "Message actions",
    reply: "Reply",
    copyText: "Copy text",
    more: "More",
    download: (fileName: string) => `Download ${fileName}`,
    /** The inline players' names (ADR-0038); the file name follows. */
    videoPlayer: (fileName: string) => `Video ${fileName}`,
    enlargeVideo: (fileName: string) => `Enlarge video ${fileName}`,
    enlargeVideoTooltip: "Enlarge",
    audioPlayer: (fileName: string) => `Audio ${fileName}`,
    /** The sound player's key (DESIGN.md 5.4, "Sound player"). */
    playSound: (fileName: string) => `Play ${fileName}`,
    pauseSound: (fileName: string) => `Pause ${fileName}`,
    /** The waveform, a slider: its name, then where the sound is ("42 seconds of 3 minutes 15 seconds"). */
    soundPosition: (fileName: string) => `Position in ${fileName}`,
    soundPositionValue: (elapsed: string, total: string) => `${elapsed} of ${total}`,
    zeroSeconds: "0 seconds",
    /** The speed key: "1.5×" on it, "Playback speed: 1.5 times" in its name. */
    playbackSpeed: (speed: string) => `Playback speed: ${speed} times`,
    muteSound: "Mute",
    unmuteSound: "Unmute",
    soundVolume: "Volume",
    soundLoading: "Loading…",
    soundOffline: "You're offline, so this sound can't load.",
    soundStopped: "The sound stopped loading. Press play to try again.",
    /** Under a video or sound this browser could not play: its codec, or the instance did not serve it. */
    cannotPlay: "Couldn't play this file here. Download it to open it in another app.",
    /** The desktop app's own sound player (the browser draws its own controls). */
    playAudio: (fileName: string) => `Play ${fileName}`,
    pauseAudio: (fileName: string) => `Pause ${fileName}`,
    loadingAudio: (fileName: string) => `Loading ${fileName}…`,
    audioPosition: (fileName: string) => `Position in ${fileName}`,
    audioPositionValue: (position: string, duration: string) => `${position} of ${duration}`,
    audioVolume: "Volume",
    muteAudio: "Mute",
    unmuteAudio: "Unmute",
    noAudioOutput: "No sound output is available. Plug in speakers or headphones, then press play again.",
  },

  pictureViewer: {
    previous: "Previous",
    next: "Next",
    position: (index: number, total: number) => `${count(index)} / ${count(total)}`,
    positionLabel: (index: number, total: number) => `${count(index)} of ${count(total)}`,
    pictureChanged: (index: number, total: number, fileName: string) =>
      `${count(index)} of ${count(total)}: ${fileName}`,
    caption: (author: string, timestamp: string, size: string) => `${author} · ${timestamp} · ${size}`,
    actualSize: "Actual size",
    downloadTooltip: "Download",
    copyLink: "Copy link",
    linkCopied: "Link copied",
    copyLinkFailed: "Couldn't copy the link. Allow clipboard access and try again.",
    openOriginal: "Open the original in a new tab",
    openOriginalTooltip: "Open the original",
    loading: "Loading the picture…",
    loadingVideo: "Loading the video…",
    fullSizeFailed: "The full-size picture didn't load. Check your connection, then try again.",
    pictureFailed: "Couldn't show this picture. Check your connection, then try again, or download it.",
    videoFailed: "Couldn't play this video here. Download it to open it in another app.",
  },

  reactions: {
    reactions: "Reactions",
    addReaction: "Add reaction",
    reactWith: (emoji: string) => `React with ${emoji}`,
    /** A chip's name; `aria-pressed` tells whether the user is among them. */
    chip: (emoji: string, reactions: number) =>
      `${emoji}, ${count(reactions)} ${plural(reactions, { one: "reaction", other: "reactions" })}`,
    /** "You, Ana and 3 others reacted with 👍": `names` are other people, up to three. */
    reactedWith: (includesYou: boolean, names: readonly string[], others: number, emoji: string) => {
      const people = [...(includesYou ? ["You"] : []), ...names];
      if (others > 0) {
        people.push(`${count(others)} ${plural(others, { one: "other", other: "others" })}`);
      }
      const list = people.length > 1 ? `${people.slice(0, -1).join(", ")} and ${people.at(-1)}` : (people[0] ?? "");
      // A no-break space keeps the emoji with its verb when the tooltip wraps.
      return `${list} reacted with\u00a0${emoji}`;
    },
    loadingWho: "Loading who reacted…",
    whoFailed: "Couldn't load who reacted.",
    failed: "Couldn't react",
    removeShort: "Remove",
    remove: (person: string) => `Remove ${person}'s reaction`,
    removeFailed: "Couldn't remove the reaction",
    removeAll: "Remove all reactions",
    removeAllTitle: "Remove all reactions?",
    removeAllSubtitle: "Every reaction on this message will be removed for everyone.",
    removeAllSubmit: "Remove all",
    removeAllFailed: "Couldn't remove the reactions",
    noReactions: "No reactions left.",
    /** A reaction whose server emoji was deleted: its chip and "reacted with …". */
    deletedEmoji: "a deleted emoji",
  },

  /** Polls in messages (ADR-0043, docs/design/web-polls.md). */
  polls: {
    /** A poll in one line of text: reply lines, pins, notifications, dialogs' previews. */
    summary: (question: string) => `Poll: ${question}`,
    chooseOne: "Choose one answer",
    chooseSeveral: "Choose one or more answers",
    votes: (votes: number) => `${count(votes)} ${plural(votes, { one: "vote", other: "votes" })}`,
    percent: (value: number) => `${count(value)}%`,
    /** What a screen reader hears after an answer once results show. */
    answerResults: (votes: number, percent: number) =>
      `${count(votes)} ${plural(votes, { one: "vote", other: "votes" })}, ${count(percent)}%`,
    /** Ends the count button's name, after its visible "3 votes 25%". */
    seeVoters: (answer: string) => `, see who voted for ${answer}`,
    winner: "Winning answer",
    endsIn: (unit: "minutes" | "hours" | "days", amount: number) =>
      `Ends in ${count(amount)} ${
        unit === "minutes"
          ? plural(amount, { one: "minute", other: "minutes" })
          : unit === "hours"
            ? plural(amount, { one: "hour", other: "hours" })
            : plural(amount, { one: "day", other: "days" })
      }`,
    endsInLessThanAMinute: "Ends in less than a minute",
    ended: "Ended",
    endsAt: (date: string) => `Ends ${date}`,
    endedAt: (date: string) => `Ended ${date}`,
    showResults: "Show results",
    hideResults: "Hide results",
    removeVote: "Remove my vote",
    voteFailed: "Couldn't vote",
    removeVoteFailed: "Couldn't remove your vote",
    hasEnded: "This poll has ended, so votes no longer count.",
    end: "End poll",
    endTitle: "End this poll?",
    endSubtitle: "Voting stops now, and everyone sees the final results.",
    endFailed: "Couldn't end the poll",
    votersTitle: (answer: string) => `Votes for “${answer}”`,
    loadingVoters: "Loading who voted…",
    votersFailed: "Couldn't load who voted.",
    noVoters: "Nobody voted for this answer yet.",
    moreVoters: "Show more",
    moreVotersFailed: "Couldn't load more voters.",
    create: "Create a poll",
    createSubtitle: "Everyone who can read this channel can vote until the poll ends.",
    createSubtitleConversation: "Everyone in this conversation can vote until the poll ends.",
    question: "Question",
    questionPlaceholder: "What do you want to ask?",
    answers: "Answers",
    answer: (position: number) => `Answer ${count(position)}`,
    addAnswer: "Add an answer",
    removeAnswer: (position: number) => `Remove answer ${count(position)}`,
    answersLeft: (left: number) =>
      left === 0 ? "That's the most answers a poll can have." : `You can add ${count(left)} more.`,
    charactersUsed: (used: number, maximum: number) => `${count(used)}/${count(maximum)}`,
    charactersUsedSpoken: (used: number, maximum: number) => `${count(used)} of ${count(maximum)} characters`,
    allowMultiple: "Allow several answers",
    allowMultipleHint: "People can tick more than one answer.",
    duration: "Duration",
    durationOption: (hours: number) =>
      hours % 168 === 0
        ? `${count(hours / 168)} ${plural(hours / 168, { one: "week", other: "weeks" })}`
        : hours % 24 === 0 && hours > 24
          ? `${count(hours / 24)} days`
          : `${count(hours)} ${plural(hours, { one: "hour", other: "hours" })}`,
    send: "Send poll",
    questionEmpty: "Write the question.",
    textTooLong: (maximum: number) => `Keep it to ${count(maximum)} characters.`,
    tooFewAnswers: (minimum: number) => `Write at least ${count(minimum)} answers.`,
    duplicateAnswer: (answer: string) => `“${answer}” is already an answer.`,
  },

  checklists: {
    /** A checklist in one line of text: reply lines, pins, notifications, search results. */
    summary: (title: string) => `Checklist: ${title}`,
    /** The bar's visible figure. */
    done: (done: number, total: number) => `${count(done)}/${count(total)}`,
    /** The bar's spoken value, also announced when it changes. */
    doneSpoken: (done: number, total: number) => `${count(done)} of ${count(total)} done`,
    tickedBy: (name: string, date: string) => `Ticked by ${name}, ${date}`,
    /** Beside the level once every item is ticked. */
    allDone: "All done",
    /** Under the items when the reader may not write here, so may not tick. */
    readOnly: "Read only: you can't write here.",
    /** Under the items when the reader may write here but still may not tick (no access to the history). */
    cannotTick: "You can't tick this list.",
    tickFailed: "Couldn't tick the item",
    edit: "Edit list",
    doneEditing: "Done",
    newItem: "New item",
    addItem: "Add",
    rename: (text: string) => `Rename “${text}”`,
    remove: (text: string) => `Remove “${text}”`,
    itemsLeft: (left: number) =>
      left === 0 ? "That's the most items a checklist can have." : `You can add ${count(left)} more.`,
    lastItemStays: "A checklist keeps at least one item.",
    changeFailed: "Couldn't change the checklist",
    create: "Create a checklist",
    createSubtitle: "Everyone who can write here can tick its items; you and moderators can change them.",
    title: "Title",
    titlePlaceholder: "What needs doing?",
    items: "Items",
    item: (position: number) => `Item ${count(position)}`,
    removeItem: (position: number) => `Remove item ${count(position)}`,
    send: "Send checklist",
    titleEmpty: "Write the title.",
    tooFewItems: "Write at least one item.",
  },

  progressBars: {
    /** A progress bar in one line of text. */
    summary: (label: string) => `Progress: ${label}`,
    /** The figure beside the bar: a percentage out of 100, else "3/5". */
    figure: (value: number, maximum: number, percent: number) =>
      maximum === 100 ? `${count(percent)}%` : `${count(value)}/${count(maximum)}`,
    spoken: (value: number, maximum: number, percent: number) =>
      maximum === 100 ? `${count(percent)}%` : `${count(value)} of ${count(maximum)}`,
    update: "Update",
    create: "Create a progress bar",
    edit: "Update the progress bar",
    createSubtitle: "You and moderators can move it along later.",
    label: "Label",
    labelPlaceholder: "What is progressing?",
    value: "Value",
    maximum: "Out of",
    maximumHint: "Out of 100, it shows as a percentage.",
    send: "Send progress bar",
    save: "Save",
    labelEmpty: "Write the label.",
    wholeNumberUpTo: (minimum: number, maximum: number) =>
      `Enter a whole number from ${count(minimum)} to ${count(maximum)}.`,
    updateFailed: "Couldn't update the progress bar",
  },

  roleMenus: {
    /** A role menu in one line of text. */
    summary: (title: string) => `Role menu: ${title}`,
    /** The chip in the card's heading, and the dialog's choice. */
    modes: {
      multiple: "Several roles",
      single: "One role",
      verification: "Verification",
      unknown: "New kind of menu",
    },
    modeDescriptions: {
      multiple: "Members take and give back as many roles as they like.",
      single: "Taking a role gives back the one they had.",
      verification: "A role taken stays: the menu never gives it back.",
      unknown: "A kind of menu this version of Mellow can't show yet.",
    },
    /** The card's footer, by mode. */
    hints: {
      multiple: "Click a role to take it, once more to give it back.",
      single: "One role at a time: taking one gives back the other.",
      verification: "Once taken, these roles stay.",
      unknown: "This menu needs a newer version of Mellow.",
    },
    closed: "Closed",
    closedHint: "This menu is closed.",
    takenForGood: "Taken for good",
    noRoleLeft: "No role left to take",
    edit: "Edit",
    close: "Close",
    reopen: "Reopen",
    takeFailed: "Couldn't change your role",
    /** The menu's granter may no longer hand the role out (ADR-0069). */
    cannotGrant: "This menu can no longer give this role.",
    changeFailed: "Couldn't change the role menu",
    create: "Create a role menu",
    editTitle: "Edit the role menu",
    createSubtitle:
      "Members click its buttons to take a role. Only roles without moderation powers, below every moderation role and your highest role.",
    title: "Title",
    titlePlaceholder: "Pick your roles",
    description: "Description",
    descriptionHint: "Optional.",
    mode: "How roles are taken",
    roles: "Roles",
    role: (position: number) => `Role ${count(position)}`,
    label: (position: number) => `Label of role ${count(position)}`,
    chooseEmoji: (position: number) => `Choose an emoji for role ${count(position)}`,
    changeEmoji: (position: number, emoji: string) => `Change the emoji of role ${count(position)}, ${emoji}`,
    /** Beside a chosen emoji: takes it off. */
    noEmoji: "No emoji",
    removeRole: (position: number) => `Remove role ${count(position)}`,
    addRole: "Add a role",
    rolesLeft: (left: number) =>
      left === 0 ? "A menu can't offer more roles." : `You can add ${count(left)} more.`,
    everyRoleChosen: "Every role you can hand out is already in the menu.",
    noGrantableRole: "You have no role to offer.",
    send: "Send role menu",
    save: "Save",
    titleEmpty: "Write the title.",
    labelEmpty: "Write the label.",
    tooFewRoles: "Add at least one role.",
    roleNotGrantable: "You can't offer this role in a menu.",
    roleRepeated: "This role is already in the menu.",
  },

  purge: {
    title: "Delete messages",
    subtitle: (channel: string) => `Deletes recent messages of #${channel} for everyone. This can't be undone.`,
    count: "How many",
    countHint: (maximum: number) => `Newest first, up to ${count(maximum)}.`,
    wholeNumberUpTo: (maximum: number) => `Enter a whole number from 1 to ${count(maximum)}.`,
    author: "From",
    authorPlaceholder: "Anyone",
    authorUnknown: (name: string) => `No one here is called ${name}.`,
    contains: "Containing",
    containsPlaceholder: "Any text",
    withLinks: "Only messages with a link",
    withFiles: "Only messages with a file",
    period: "Sent",
    periodOption: (hours: number) =>
      hours === 0
        ? "Any time"
        : hours === 1
          ? "In the last hour"
          : hours === 24
            ? "In the last 24 hours"
            : `In the last ${count(hours / 24)} days`,
    counting: "Counting…",
    preview: (messages: number) =>
      messages === 0
        ? "No recent message matches."
        : `${count(messages)} ${plural(messages, { one: "message", other: "messages" })} will be deleted.`,
    submit: "Delete",
    deleting: "Deleting…",
    failed: "Couldn't delete the messages",
    done: (messages: number) =>
      messages === 0
        ? "No message matched: nothing was deleted."
        : `${count(messages)} ${plural(messages, { one: "message", other: "messages" })} deleted.`,
  },

  emojiPicker: {
    label: "Emoji picker",
    search: "Search emoji",
    placeholder: "Find the perfect emoji",
    recent: "Recently used",
    results: "Search results",
    noResults: (query: string) => `No emoji for “${query}”.`,
    help: "Arrows to move, Page Up and Page Down to change category, Enter to choose, Esc to close.",
    categoryBar: "Categories",
    categories: {
      people: "People",
      nature: "Nature",
      food: "Food & drink",
      activities: "Activities",
      travel: "Travel & places",
      objects: "Objects",
      symbols: "Symbols",
      flags: "Flags",
    },
  },

  /** The GIF picker and GIFs in messages (ADR-0042, docs/design/web-gif-picker.md). "KLIPY" stays as Klipy writes it. */
  gifs: {
    chooseGif: "Choose a GIF",
    label: "GIF picker",
    search: "Search GIFs on KLIPY",
    /** Klipy requires exactly this placeholder, in every language. */
    placeholder: "Search KLIPY",
    /** Klipy's attribution, in every language. */
    poweredBy: "Powered by KLIPY",
    lists: "GIF lists",
    favourites: "Favourites",
    trending: "Trending",
    results: (query: string) => `GIFs for “${query}”`,
    help: "Arrows to move, Enter to send, Tab to reach the star, Esc to close.",
    loading: "Loading GIFs…",
    loadMore: "More GIFs",
    untitled: "Untitled GIF",
    count: (shown: number) => `${count(shown)} ${plural(shown, { one: "GIF", other: "GIFs" })} shown.`,
    noResults: (query: string) => `No GIF for “${query}”. Try another word.`,
    nothingTrending: "KLIPY has no trending GIFs right now. Search for one instead.",
    noFavourites: "No favourites yet. Star a GIF to find it here.",
    offline: "You’re offline. GIFs come back with the connection.",
    failed: "Couldn’t reach KLIPY. Check your connection, then try again.",
    rateLimited: "KLIPY is getting too many requests from this instance. Try again in a few minutes.",
    refused: "KLIPY refused this instance’s key. Tell the instance’s administrator.",
    favouritesFailed: "Couldn’t load your favourites.",
    retry: "Try again",
    addFavourite: (title: string) => `Add “${title}” to favourites`,
    removeFavourite: (title: string) => `Remove “${title}” from favourites`,
    favouriteAdded: "Added to favourites.",
    favouriteRemoved: "Removed from favourites.",
    tooManyFavourites: (maximum: number) => `${count(maximum)} favourites at most: remove a star to add this one.`,
    favouritesBusy: "Too many changes at once. Wait a moment, then try again.",
    favouriteFailed: "Couldn’t change your favourites",
    sponsored: "Sponsored",
    sponsoredLabel: "Sponsored content from KLIPY",
    /** A GIF in a message: its link names no title. */
    messageGif: "GIF from KLIPY",
    playGif: "Play the GIF",
  },
  /** Forwarding a message (DESIGN.md §5.4, ADR-0039). */
  forward: {
    forward: "Forward",
    /** The mark at the top of a forward, beside its arrow. */
    forwarded: "Forwarded",
    title: "Forward message",
    subtitle: (maximum: number) => `Pick up to ${count(maximum)} places to send it to.`,
    search: "Search channels and conversations",
    searchPlaceholder: "Channel, server or person",
    places: "Places",
    roomLeft: (room: number) =>
      room === 0
        ? "That's as many places as one forward can reach."
        : `You can pick ${count(room)} more ${plural(room, { one: "place", other: "places" })}.`,
    noPlaces:
      "There's nowhere you can send this message yet. Join a server or start a conversation, then forward it.",
    noMatch: (query: string) => `No channel or conversation matches “${query}”.`,
    preview: "Message to forward",
    note: "Add a message (optional)",
    noteHelper: "Sent in each place right after the forwarded message.",
    submit: "Forward",
    submitting: "Forwarding…",
    /** Said once every place got the forward, and before the failures when only some did. */
    sent: (places: readonly string[]) => `Forwarded to ${placesInEnglish(places)}.`,
    forwardFailed: (place: string) => `Couldn't forward to ${place}`,
    noteFailed: (place: string) => `The message was forwarded to ${place}, but your own message couldn't be sent`,
    originGone: "the original was deleted, or you can no longer read it.",
    cannotSendThere: "you can't send messages or files there anymore.",
    /** A forward's footer, as a link: the place and the original's date. */
    goToOriginal: (place: string, date: string) => `Go to the original message in ${place}, ${date}`,
    originalFrom: (date: string) => `Original message from ${date}`,
  },

  linkPreviews: {
    playYouTubeVideo: (title: string) => `Play YouTube video: ${title}`,
    playYouTubeShort: (title: string) => `Play YouTube Short: ${title}`,
    /** Added to the play key's name when the link starts the video later: ", starting at 1 minute 30 seconds". */
    startingAt: (spokenTime: string) => `, starting at ${spokenTime}`,
    spokenDuration: (hours: number, minutes: number, seconds: number) =>
      [
        hours > 0 && `${count(hours)} ${plural(hours, { one: "hour", other: "hours" })}`,
        minutes > 0 && `${count(minutes)} ${plural(minutes, { one: "minute", other: "minutes" })}`,
        seconds > 0 && `${count(seconds)} ${plural(seconds, { one: "second", other: "seconds" })}`,
      ]
        .filter(Boolean)
        .join(" "),
    startsAt: (time: string) => `Starts at ${time}`,
    /** Added to the play key's name: ", by Blender". */
    byChannel: (channel: string) => `, by ${channel}`,
    /** Added to the play key's name when the instance knows the length: ", 14 minutes 48 seconds long". */
    lasting: (spokenDuration: string) => `, ${spokenDuration} long`,
    /** Added to the play key's name when the link plays the video in a playlist. */
    inPlaylist: ", in a playlist",
    /** The chip on a poster whose link plays in a playlist. */
    playlist: "Playlist",
    /** The tooltip of YouTube's mark on a video card. */
    openOnYouTube: (title: string) => `Open on YouTube: ${title}`,
    youTubePlayer: (title: string) => `YouTube video: ${title}`,
    closePlayer: "Close player",
    offlinePlayer: "You're offline, so the player can't load.",
    listen: "Listen",
    hidePlayer: "Hide player",
    listenOn: (title: string, artist: string, service: string) => `Listen to ${title} by ${artist} on ${service}`,
    loadsPlayer: (service: string) => `Loads ${service}'s player`,
    playerTitle: (service: string, title: string) => `${service} player: ${title}`,
    pictureFrom: (hostName: string) => `Picture from ${hostName}`,
  },

  pins: {
    pinnedMessages: "Pinned messages",
    pin: "Pin message",
    unpin: "Unpin message",
    pinned: "Pinned",
    pinTitle: "Pin this message?",
    pinSubtitle: (channel: string) => `It will be listed in the pinned messages of ${channel}.`,
    pinSubmit: "Pin",
    unpinTitle: "Unpin this message?",
    unpinSubtitle: "It will no longer be listed in the pinned messages.",
    unpinSubmit: "Unpin",
    pinFailed: "Couldn't pin the message",
    unpinFailed: "Couldn't unpin the message",
    loading: "Loading pinned messages…",
    loadFailed: "Couldn't load the pinned messages.",
    emptyTitle: "No pinned messages yet",
    emptyBody: "Pin a message from its More menu to keep it here for everyone.",
    jump: "Jump",
    jumpTo: (author: string) => `Jump to ${author}'s message`,
  },

  providerCards: {
    wikipedia: "Wikipedia",
    /** `language` is the wiki's language as the interface names it ("French"). */
    wikipediaIn: (language: string) => `${language} Wikipedia`,
    disambiguation: "Disambiguation page",
    topics: "Topics",
    archived: "Archived",
    stars: (stars: number) => plural(stars, { one: `${count(stars)} star`, other: `${count(stars)} stars` }),
    forks: (forks: number) => plural(forks, { one: `${count(forks)} fork`, other: `${count(forks)} forks` }),
    language: (name: string) => `Language: ${name}`,
    licence: (id: string) => `Licence: ${id}`,
    issueStates: {
      open: "Open",
      draft: "Draft",
      merged: "Merged",
      completed: "Completed",
      not_planned: "Not planned",
      closed: "Closed",
    },
    openedBy: (author: string, date: string) => `${author} opened this on ${date}`,
    mergedOn: (date: string) => `merged on ${date}`,
    comments: (comments: number) =>
      plural(comments, { one: `${count(comments)} comment`, other: `${count(comments)} comments` }),
  },

  attachmentTray: {
    filesToSend: "Files to send",
    uploading: "Uploading…",
    compressing: (percent: number) => `Compressing… ${count(percent)}%`,
    sendOriginal: "Send the original",
    sendOriginalOf: (fileName: string) => `Send the original of ${fileName}`,
    remove: (fileName: string) => `Remove ${fileName}`,
    retry: (fileName: string) => `Retry uploading ${fileName}`,
  },

  deleteMessage: {
    title: "Delete this message?",
    subtitle: "It will be removed for everyone.",
    submit: "Delete message",
    tip: "Tip: hold Shift while deleting to skip this next time.",
  },

  addServer: {
    joinTitle: "Join a server",
    createTitle: "Create a server",
    joinHeading: "Join a server",
    createHeading: "Create your server",
    joinSubtitle: "Paste the code or the link you were sent. Capitals and dashes are optional.",
    createSubtitle: "A picture, a name and a place to start. You can change all of it later.",
    join: "Join",
    joining: "Joining…",
    create: "Create",
    createServer: "Create server",
    creating: "Creating…",
    ownerNote: "You'll be its owner.",
    nameLength: (length: number, maximum: number) => `${count(length)} / ${count(maximum)}`,
    codePart: (part: number, parts: number) => `Invite code, part ${part} of ${parts}`,
    onlineCount: (members: number) => `${count(members)} online`,
    memberCount: (members: number) => memberCountInEnglish(members),
    alreadyMember: "You're already in this server.",
    ticketKicker: "Invitation",
    ticketNumber: (code: string) => `No. ${code}`,
    ticketNumberSpoken: (spoken: string) => `Ticket number ${spoken}`,
    openServer: "Open server",
    previewFailed: "Couldn't find this server",
    inviteCode: "Invite code",
    inviteCodePlaceholder: "AE8C-78A9-K2QF",
    serverName: "Server name",
    creationReservedToAdministrators: "On this instance, only its administrators create servers.",
    joinFailed: "Couldn't join the server",
    createFailed: "Couldn't create the server",
    iconFailed: (server: string) => `${server} was created, but its icon couldn't be saved`,
    iconLater: "Add it from Server settings.",
    startWith: "Start with",
    preview: "Preview",
    previewPlaceholder: "Your server",
    /** Starter templates (DESIGN.md §5.2): names in the interface's language, kept as typed. */
    templates: {
      friends: {
        name: "Friends",
        categories: [{ name: "Text channels", channels: [{ name: "general" }, { name: "photos" }, { name: "plans" }] }],
      },
      community: {
        name: "Community",
        categories: [
          {
            name: "Information",
            channels: [
              { name: "welcome", topic: "Start here: who we are and how things work." },
              { name: "announcements", topic: "News from the people who run the server." },
            ],
          },
          { name: "Community", channels: [{ name: "general" }, { name: "introductions" }, { name: "help" }] },
        ],
      },
      studyGroup: {
        name: "Study group",
        categories: [
          { name: "Information", channels: [{ name: "announcements" }] },
          { name: "Study", channels: [{ name: "general" }, { name: "questions" }, { name: "resources" }, { name: "schedule" }] },
        ],
      },
      gaming: {
        name: "Gaming",
        categories: [{ name: "Text channels", channels: [{ name: "general" }, { name: "clips" }, { name: "looking for group" }] }],
      },
      blank: {
        name: "Blank",
        categories: [{ name: "Text channels", channels: [{ name: "general" }] }],
      },
    },
  },

  createChannel: {
    title: "Create channel",
    titleCategory: "Create category",
    inCategory: (category: string) => `in ${category}`,
    channelType: "Channel type",
    textChannel: "Text channel",
    textChannelDescription: "Messages, pictures and links.",
    category: "Category",
    categoryDescription: "A heading that groups channels in the list.",
    submit: "Create channel",
    submitCategory: "Create category",
    creating: "Creating…",
    channelName: "Channel name",
    categoryName: "Category name",
    topic: "Topic (optional)",
    topicHelper: "Shown at the top of the channel.",
    failed: "Couldn't create the channel",
    failedCategory: "Couldn't create the category",
  },

  invitePeople: {
    title: (server: string) => `Invite friends to ${server}`,
    subtitle: "Send this code to a friend. They enter it under Add a server, then Join a server.",
    failed: "Couldn't create an invite",
    copyFailed: "Couldn't copy the code. Select it and copy it by hand.",
    creating: "Creating an invite…",
    /** The code for screen readers, spelled out group by group. */
    codeLabel: (spokenCode: string) => `Invite code: ${spokenCode}`,
    copy: "Copy code",
    copied: "Copied",
    codeCopied: "Invite code copied",
    limits: (lifetime: string | null, maximumUses: number | null) =>
      `This invite ${lifetime === null ? "never expires" : `expires in ${lifetime}`} and ${
        maximumUses === null
          ? "has no use limit"
          : plural(maximumUses, { one: "can be used once", other: `can be used ${count(maximumUses)} times` })
      }.`,
    changeLimits: "Change expiry and uses",
    createNewCode: "Create a new code",
    creatingNewCode: "Creating…",
    previousCodeStays: "The current code keeps working until it expires.",
    newCodeCreated: (spokenCode: string) => `New invite code: ${spokenCode}`,
  },

  inviteLimits: {
    expireAfter: "Expire after",
    maximumUses: "Maximum uses",
    never: "Never",
    noLimit: "No limit",
    uses: (uses: number) => plural(uses, { one: `${count(uses)} use`, other: `${count(uses)} uses` }),
  },

  leaveServer: {
    title: (server: string) => `Leave '${server}'`,
    subtitle: (server: string) =>
      `Are you sure you want to leave ${server}? You won't be able to rejoin unless you are re-invited.`,
    submit: "Leave server",
    leaving: "Leaving…",
    failed: "Couldn't leave the server",
  },

  members: {
    members: "Members",
    profile: "Profile",
    sendMessage: "Send message",
    opening: "Opening…",
    openConversationFailed: "Couldn't open the conversation",
    addFriend: "Add friend",
    acceptRequest: "Accept friend request",
    requestSent: "Friend request sent",
    friendRequestFailed: "Couldn't send the friend request",
    acceptFailed: "Couldn't accept the friend request",
    loadFailed: "Couldn't load the members.",
    loading: "Loading members…",
    groupLabel: (group: string, members: number) =>
      `${group}, ${count(members)} ${plural(members, { one: "member", other: "members" })}`,
    /** "Ana, idle, owner, custom status: Reviewing PRs" (DESIGN.md §5.7). */
    memberLabel: (person: string, status: string, isOwner: boolean, customStatus: string | null) =>
      `${person}, ${status}${isOwner ? ", owner" : ""}${customStatus ? `, custom status: ${customStatus}` : ""}`,
  },

  /** Right-click, long press and Shift+F10 menus (DESIGN.md §6.33, docs/design/web-context-menus.md). */
  contextMenu: {
    /** A menu's name: "Actions for Ana", "Actions for #general", "Actions for Rust Lyon". */
    actionsFor: (name: string) => `Actions for ${name}`,
    message: "Message",
    ignoreRequest: "Ignore request",
    cancelRequest: "Cancel request",
    deleteMessage: "Delete message",
    editChannel: "Edit channel",
    moveUp: "Move up",
    moveDown: "Move down",
    moveToCategory: "Move to a category",
    copyChannelId: "Copy channel ID",
    copyCategoryId: "Copy category ID",
    copyServerId: "Copy server ID",
    userIdCopied: "User ID copied.",
    channelIdCopied: "Channel ID copied.",
    categoryIdCopied: "Category ID copied.",
    serverIdCopied: "Server ID copied.",
    copyIdFailed: "Couldn't copy the ID. Allow clipboard access and try again.",
    joinVoice: "Join",
    leaveVoice: "Leave",
  },

  /** The Friends space at Home (DESIGN.md §5.6.1, ADR-0025). */
  friends: {
    title: "Friends",
    tabs: {
      online: "Online",
      all: "All",
      pending: "Pending",
      blocked: "Blocked",
      add: "Add friend",
    },
    /** The Pending tab's name, with the count its red badge shows. */
    pendingWithCount: (incoming: number) =>
      `Pending, ${count(incoming)} ${plural(incoming, { one: "request", other: "requests" })} received`,
    groups: {
      online: "Online",
      all: "All friends",
      incoming: "Received",
      outgoing: "Sent",
      blocked: "Blocked",
    },
    groupLabel: (group: string, people: number) =>
      `${group}, ${count(people)} ${plural(people, { one: "person", other: "people" })}`,
    incomingRequest: "Incoming friend request",
    outgoingRequest: "Outgoing friend request",
    blockedDetail: "Blocked",
    message: (person: string) => `Message ${person}`,
    more: (person: string) => `More actions for ${person}`,
    menu: (person: string) => `Actions for ${person}`,
    accept: (person: string) => `Accept ${person}'s request`,
    ignore: (person: string) => `Ignore ${person}'s request`,
    cancel: (person: string) => `Cancel the request to ${person}`,
    unblock: "Unblock",
    unblockLabel: (person: string) => `Unblock ${person}`,
    removeFriend: "Remove friend",
    block: "Block",
    accepted: (person: string) => `You're now friends with ${person}.`,
    ignored: (person: string) => `Request from ${person} ignored.`,
    cancelled: (person: string) => `Request to ${person} cancelled.`,
    removed: (person: string) => `${person} was removed from your friends.`,
    blocked: (person: string) => `${person} was blocked.`,
    unblocked: (person: string) => `${person} was unblocked.`,
    acceptFailed: (person: string) => `Couldn't accept ${person}'s request`,
    ignoreFailed: (person: string) => `Couldn't ignore ${person}'s request`,
    cancelFailed: (person: string) => `Couldn't cancel the request to ${person}`,
    removeFailed: (person: string) => `Couldn't remove ${person} from your friends`,
    blockFailed: (person: string) => `Couldn't block ${person}`,
    unblockFailed: (person: string) => `Couldn't unblock ${person}`,
    emptyOnline: "None of your friends are around right now.",
    noFriendsYet: "No friends yet. Add someone by their name or friend code and they'll show up here.",
    emptyPending: "No pending requests. Requests you send or receive wait here.",
    emptyBlocked: "You haven't blocked anyone.",
    addFriend: "Add friend",
    addServer: "Add a server",
    addTitle: "Add friend",
    addSubtitle: (instance: string) => `You can add friends with their name on ${instance}, or with their friend code.`,
    username: "Name",
    usernamePlaceholder: "Their name",
    addByCodeTitle: "Add by friend code",
    addByCodeSubtitle: "Their code finds them whatever their name, even after they change it.",
    friendCode: "Friend code",
    friendCodePlaceholder: "XXXX-XXXX",
    send: "Send friend request",
    sending: "Sending…",
    sent: (person: string) => `Friend request sent to ${person}.`,
    alreadySent: (person: string) => `You already asked ${person}. The request is waiting for their answer.`,
    alreadyFriends: (person: string) => `You're already friends with ${person}.`,
    acceptedTheirs: (person: string) => `${person} had asked you too: you're now friends.`,
    /** The same words for a missing account, yourself and a block (ADR-0025). */
    notFound: "Hm, that didn't work. Check the name or friend code and try again.",
    rateLimited: "You've sent a lot of requests. Wait a moment, then try again.",
    /** The sender's own cap on friends and requests sent (ADR-0025). */
    limitReached:
      "You have as many friends and sent requests as an account can. Cancel a request or remove a friend to add someone new.",
    sendFailed: "Couldn't send the friend request",
    removeTitle: (person: string) => `Remove ${person} from your friends?`,
    removeBody: (person: string) =>
      `${person} won't be in your friends anymore. To be friends again, one of you sends a new request.`,
    removing: "Removing…",
    blockTitle: (person: string) => `Block ${person}?`,
    blockBody: (person: string) =>
      `${person} won't be told. You won't be able to message each other or send friend requests, their messages in servers will be hidden, and they'll leave your friends.`,
    blockSubmit: (person: string) => `Block ${person}`,
    blocking: "Blocking…",
  },

  /** Group conversations and the "New message" picker (DESIGN.md §5.6, ADR-0026). */
  groups: {
    /** Everyone in a conversation but you, as its name reads when it has none of its own. */
    participantNames: (names: readonly string[]) => participantNamesInEnglish(names),
    memberCount: (members: number) => memberCountInEnglish(members),
    /** A group row's accessible name: "Trip to Lyon, group, 4 members". */
    rowLabel: (group: string, members: number) => `${group}, group, ${memberCountInEnglish(members)}`,
    group: "Group",
    newMessage: "New message",
    pickerSubtitle: "Pick one friend to message them, or several to start a group.",
    addTitle: (group: string) => `Add friends to ${group}`,
    addSubtitle: "They'll see the whole conversation, older messages included.",
    search: "Search your friends",
    searchPlaceholder: "Search for a friend",
    /** After the number of friends picked, shown in bold: "2 of 9 people at most in a group". */
    pickedOutOf: (maximum: number) => `of ${count(maximum)} people at most in a group`,
    /** After the number of friends picked, when adding to a group: "2 of 6 free places in the group". */
    pickedOutOfRoom: (maximum: number) => `of ${count(maximum)} free places in the group`,
    picked: "Friends you picked",
    unpick: (person: string) => `Remove ${person}`,
    groupName: "Group name (optional)",
    groupNameHelper: "Leave it empty to show everyone's names.",
    /** The action before anyone is picked. */
    message: "Message",
    messageTo: (person: string) => `Message ${person}`,
    createGroup: "Create group",
    creating: "Creating…",
    addToGroup: "Add to group",
    adding: "Adding…",
    noFriendsTitle: "No friends to message yet",
    noFriends: "Add a friend by their name or friend code, then come back here to message them or start a group.",
    addFriend: "Add friend",
    everyoneIsIn: "All your friends are already in this group.",
    noMatch: (query: string) => `No friends match “${query}”.`,
    createFailed: "Couldn't create the group",
    /** NOT_FOUND when creating: not a friend any more, or a block either way, never told apart (ADR-0026). */
    cannotJoin: "one of these people can't join it. Check your friends list and try again.",
    addFailed: (person: string) => `Couldn't add ${person} to the group`,
    addNotFound: "they can't join this group. Check your friends list and try again.",
    addFull: "the group is full.",
    added: (names: readonly string[]) => `${participantNamesInEnglish(names)} joined the group.`,
    members: "Members",
    owner: "Owner",
    /** "Ana, online, owner, custom status: Reviewing PRs". */
    memberLabel: (person: string, status: string, isOwner: boolean, customStatus: string | null) =>
      `${person}, ${status}${isOwner ? ", owner" : ""}${customStatus ? `, custom status: ${customStatus}` : ""}`,
    addFriends: "Add friends",
    addFriendsToGroup: "Add friends to the group",
    rename: "Rename group",
    leave: "Leave group",
    remove: (person: string) => `Remove ${person} from the group`,
    nameLabel: "Group name",
    saveName: "Save name",
    renamed: (group: string) => `Group renamed to ${group}.`,
    nameCleared: "The group shows everyone's names again.",
    renameFailed: "Couldn't rename the group",
    leaveTitle: (group: string) => `Leave ${group}?`,
    leaveBody: "You won't see this group or its messages anymore. Someone in it can add you back later.",
    leaveBodyAsOwner: (nextOwner: string) =>
      `You won't see this group or its messages anymore, and ${nextOwner} will own it. Someone in it can add you back later.`,
    leaveBodyAsLast: "You're the last one here: the group and its messages will be deleted for good.",
    leaving: "Leaving…",
    leaveFailed: "Couldn't leave the group",
    removeTitle: (person: string) => `Remove ${person} from the group?`,
    removeBody: (person: string) =>
      `${person} won't see this group or its messages anymore. Someone in it can add them back later.`,
    removeSubmit: (person: string) => `Remove ${person}`,
    removing: "Removing…",
    removed: (person: string) => `${person} was removed from the group.`,
    removeFailed: (person: string) => `Couldn't remove ${person} from the group`,
    /** Back on Friends after the open group closed (DESIGN.md §5.6). */
    left: (group: string) => `You left the group “${group}”.`,
    removedYou: (group: string) => `You're no longer in the group “${group}”.`,
  },

  /** Archiving and deleting conversations (ADR-0070). */
  conversations: {
    /** The round pebble at a row's end: its accessible name, then its tooltip. */
    archive: (conversation: string) => `Archive ${conversation}`,
    unarchive: (conversation: string) => `Unarchive ${conversation}`,
    archiveHint: "Archive (Shift+click: delete)",
    unarchiveHint: "Unarchive (Shift+click: delete)",
    /** In a group someone else owns, Shift+click leaves it. */
    archiveHintInGroup: "Archive (Shift+click: leave)",
    unarchiveHintInGroup: "Unarchive (Shift+click: leave)",
    archiveMenu: "Archive",
    unarchiveMenu: "Unarchive",
    deleteMenu: "Delete conversation",
    /** The collapsible list under the recent conversations. */
    archived: "Archived",
    archivedCount: (conversations: number) =>
      `Archived, ${count(conversations)} ${plural(conversations, { one: "conversation", other: "conversations" })}`,
    archivedDone: (conversation: string) => `${conversation} is archived.`,
    unarchivedDone: (conversation: string) => `${conversation} is back with your conversations.`,
    archiveFailed: "Couldn't archive the conversation",
    unarchiveFailed: "Couldn't unarchive the conversation",
    deleteTitle: (conversation: string) => `Delete ${conversation}?`,
    deleteBody:
      "Its messages, files, reactions and pins will be deleted for everyone in it, for good. This can't be undone.",
    deleteSubmit: "Delete for everyone",
    deleting: "Deleting…",
    deleteFailed: "Couldn't delete the conversation",
    /** After it went, by the user or by someone else in it. */
    deleted: (conversation: string) => `The conversation “${conversation}” was deleted.`,
  },

  quickSwitcher: {
    label: "Go to",
    placeholder: "Where would you like to go?",
    results: "Results",
    channels: "Channels",
    people: "People",
    servers: "Servers",
    directMessage: "Direct message",
    server: "Server",
    noResults: (query: string) => `No results for “${query}”. Check the spelling or search another server.`,
    resultCount: (results: number) =>
      `${count(results)} ${plural(results, { one: "result", other: "results" })}`,
    help: "Arrows to choose, Enter to open, Esc to close. Prefixes: @ people, # channels, * servers.",
    openConversationFailed: (person: string) => `Couldn't open the conversation with ${person}`,
  },

  /** Message search (DESIGN.md 5.12): the header's field, its suggestions and the results sheet. */
  search: {
    /** The header's field at rest: its scope, cut mid-word there, shows once the field widens on focus. */
    placeholder: "Search",
    placeholderInServer: (server: string) => `Search ${server}`,
    placeholderInConversations: "Search conversations",
    fieldLabelInServer: (server: string) => `Search messages in ${server}`,
    fieldLabelInConversations: "Search messages in your conversations",
    openSearch: "Search messages",
    clear: "Clear search",
    suggestionsCount: (suggestions: number) =>
      `${count(suggestions)} ${plural(suggestions, { one: "suggestion", other: "suggestions" })}. Up and Down to choose, Enter to add.`,
    groups: {
      filters: "Filters",
      people: "People",
      channels: "Channels",
      conversations: "Conversations",
      contents: "Contains",
      days: "Days",
    },
    filterDescriptions: {
      from: "Messages a person wrote",
      mentions: "Messages that mention a person",
      in: "Messages in a channel",
      has: "Messages with a link, file, picture or pin",
      before: "Messages before a day",
      after: "Messages after a day",
      during: "Messages on a day",
    },
    inConversationDescription: "Messages in a conversation",
    hasValues: { link: "A link", file: "A file", image: "A picture", pinned: "Pinned" },
    relativeDays: {
      today: "Today",
      yesterday: "Yesterday",
      "a-week-ago": "A week ago",
      "a-month-ago": "A month ago",
      typed: "This day",
    },
    goTo: "Go to a channel, server or person",
    results: "Search results",
    title: "Search",
    resultCount: (results: number, isLowerBound: boolean) =>
      `${count(results)}${isLowerBound ? "+" : ""} ${plural(isLowerBound ? 2 : results, { one: "result", other: "results" })}`,
    resultsAnnouncement: (results: number, isLowerBound: boolean, words: string) =>
      `${count(results)}${isLowerBound ? "+" : ""} ${plural(isLowerBound ? 2 : results, { one: "result", other: "results" })}${words ? ` for ${words}` : ""}.`,
    sortLabel: "Sort results",
    relevance: "Relevance",
    newest: "Newest",
    appliedFilters: "Filters",
    filterChip: {
      from: (person: string) => `From ${person}`,
      mentions: (person: string) => `Mentions ${person}`,
      in: (place: string) => `In ${place}`,
      before: (day: string) => `Before ${day}`,
      after: (day: string) => `After ${day}`,
      during: (day: string) => `On ${day}`,
    },
    hasChip: { link: "Has a link", file: "Has a file", image: "Has a picture", pinned: "Pinned" },
    removeFilter: (filter: string) => `Remove filter: ${filter}`,
    narrowByChannel: "Narrow to a channel",
    narrowByConversation: "Narrow to a conversation",
    narrowByPerson: "Narrow to a person",
    narrowTo: (name: string, results: number, isLowerBound: boolean) =>
      `${name}, ${count(results)}${isLowerBound ? "+" : ""} ${plural(isLowerBound ? 2 : results, { one: "result", other: "results" })}`,
    idleTitleInServer: (server: string) => `Search messages in ${server}`,
    idleTitleInConversations: "Search your conversations",
    idleBody: "Messages must hold every word you type, in any order. Accents and capitals don't matter.",
    tips: [
      { example: '"see you soon"', meaning: "These words together, in this order" },
      { example: "-spoiler", meaning: "Leaves out messages with this word" },
      { example: "from:", meaning: "Type it to choose a person; in:, has: and before: work the same way" },
    ],
    searching: "Searching…",
    noResultsTitle: "No messages match",
    noResultsBody: "Check the spelling, use fewer words or remove a filter.",
    failed: "Couldn't search messages",
    rateLimitedTitle: "Searching too often",
    rateLimitedBody: "You searched many times in a row. Wait a few seconds, then try again.",
    tooLong: (characters: number) => `Searches are at most ${count(characters)} characters. Shorten this one.`,
    tooManyParts: (parts: number) => `Searches hold at most ${count(parts)} words and filters. Remove a few.`,
    limitReached: (reachable: number) =>
      `These are the first ${count(reachable)} results. Add words or filters to reach the others.`,
    loadMoreFailed: "Couldn't load more results",
    loadingMore: "Loading more results",
    jump: "Jump",
    jumpTo: (author: string) => `Jump to ${author}'s message`,
    opening: "Opening…",
    unknownChannel: "A channel you can't see",
    jumpTooFar: (place: string, messages: number) =>
      `This message is more than ${count(messages)} messages back in ${place}. Scroll up to reach it.`,
    jumpMissing: "This message was deleted, or you can no longer read it.",
    jumpFailed: "Couldn't open the message",
    conversationGone: "This conversation is no longer in your list.",
  },

  serverSettings: {
    serverSettings: "Server settings",
    moderation: "Moderation",
    sections: {
      overview: "Overview",
      roles: "Roles",
      emoji: "Emoji",
      soundboard: "Soundboard",
      invites: "Invites",
      members: "Members",
      bans: "Bans",
      "moderation-log": "Moderation log",
    },
    descriptions: {
      overview: "The name and picture everyone sees.",
      roles: "Group people and give them permissions.",
      emoji: "Emoji everyone in the server can use.",
      soundboard: "Short sounds to play in voice channels.",
      invites: "The links people can use to join right now.",
      members: "Everyone in the server, and their roles.",
      bans: "People banned from the server, and why.",
      "moderation-log": "Who did what in the server, newest first.",
    },
    deleteServer: "Delete server",
    backToServerSettings: "Back to server settings",
    loading: "Loading…",

    unsaved: {
      careful: "Unsaved changes",
      saveOrReset: "Save or reset your changes before leaving.",
      reset: "Reset",
      saveChanges: "Save",
      saving: "Saving…",
      saved: "Changes saved",
    },

    overview: {
      serverName: "Server name",
      serverNameHelper: "Up to 100 characters. Everyone in the server sees it.",
      nameRequired: "Give the server a name.",
      saveFailed: "Couldn't save the server name",
    },

    deleteServerDialog: {
      title: (server: string) => `Delete '${server}'`,
      body: (server: string) =>
        `This deletes ${server} for everyone, with its channels, messages, roles and invites. It can't be undone.`,
      confirmLabel: "Enter the server name to confirm",
      submit: "Delete server",
      deleting: "Deleting…",
      failed: "Couldn't delete the server",
    },

    roles: {
      createRole: "Create role",
      creating: "Creating…",
      newRoleName: "new role",
      empty: "Roles let you group people and give them permissions.",
      roleList: "Roles, highest first",
      memberCount: (members: number) =>
        plural(members, { one: `${count(members)} member`, other: `${count(members)} members` }),
      locked: "You can only edit roles below your highest role.",
      lockedRole: (role: string) => `${role}, locked`,
      display: "Display",
      permissions: "Permissions",
      members: "Members",
      grantedPermissions: (granted: number) => `Permissions, ${count(granted)} granted`,
      shownSeparately: "shown separately",
      roleMembersEmpty: "No one has this role yet.",
      roleMembersNote: "Give or take this role from a member's page in Members.",
      roleName: "Role name",
      everyoneNote: "Everyone in the server has @everyone. Its permissions apply to all members.",
      color: "Role colour",
      noColor: "No colour",
      colorOption: (hex: string) => `Colour ${hex}`,
      displayedSeparately: "Display members separately",
      displayedSeparatelyDescription: "Online members with this role are listed under its name, above everyone else.",
      mentionable: "Allow anyone to @mention this role",
      mentionableDescription: "Members with “Mention @everyone and all roles” can mention it anyway.",
      moveUp: "Move up",
      moveDown: "Move down",
      moveHint: "Ctrl+Shift+Up and Ctrl+Shift+Down move the selected role too.",
      deleteRole: "Delete role",
      deleteTitle: (role: string) => `Delete the role '${role}'?`,
      deleteBody: (role: string) => `Members with ${role} lose it, with the permissions it gives. This can't be undone.`,
      deleting: "Deleting…",
      nameRequired: "Give the role a name.",
      sensitive: "Sensitive",
      permissionLocked: "You can only grant or remove permissions you have.",
      /** The roles every newcomer gets (ADR-0069). */
      joinRoles: {
        title: "Roles on join",
        description:
          "Every member who joins through an invite gets these roles. Only roles without moderation powers, below every moderation role and your highest role.",
        chosen: "Roles given on joining",
        empty: "No role yet",
        add: "Add a role",
        remove: (role: string) => `Remove ${role}`,
        limitReached: (maximum: number) => `At most ${count(maximum)} roles.`,
        count: (chosen: number, maximum: number) => `${count(chosen)} of ${count(maximum)} roles`,
        save: "Save",
        saving: "Saving…",
        noRoleToAdd: "No other role you can hand out.",
        loadFailed: "Couldn't load the roles on join",
        saveFailed: "Couldn't save the roles on join",
        saved: "Roles on join saved",
      },
      createFailed: "Couldn't create the role",
      saveFailed: "Couldn't save the role",
      deleteFailed: "Couldn't delete the role",
      moveFailed: "Couldn't move the role",
      groups: {
        general: "General",
        membership: "Membership",
        textChannels: "Text channels",
        voiceChannels: "Voice channels",
        moderation: "Moderation",
        advanced: "Advanced",
      },
    },

    permissions: {
      viewChannels: { label: "View channels", description: "See text channels and read what is posted there." },
      manageChannels: { label: "Manage channels", description: "Create, edit and delete channels." },
      manageRoles: {
        label: "Manage roles",
        description: "Create roles, and edit or delete the roles below their highest role.",
      },
      manageServer: {
        label: "Manage server",
        description: "Rename the server and manage its invites.",
      },
      manageExpressions: {
        label: "Manage expressions",
        description: "Add, edit and delete this server's custom emoji and soundboard sounds.",
      },
      viewModerationLog: { label: "View moderation log", description: "See who changed what on this server." },
      createInvite: { label: "Create invite", description: "Invite new people to this server." },
      sendMessages: { label: "Send messages", description: "Write in text channels." },
      readMessageHistory: {
        label: "Read message history",
        description: "Read messages sent before they opened the channel.",
      },
      attachFiles: { label: "Attach files", description: "Add files and pictures to their messages." },
      addReactions: { label: "Add reactions", description: "React to messages with a new emoji." },
      sendPolls: { label: "Create polls", description: "Ask a question with answers others vote on." },
      sendChecklists: {
        label: "Create checklists and progress bars",
        description: "Share a list others tick, or a bar that shows how far something is.",
      },
      mentionEveryone: {
        label: "Mention @everyone and all roles",
        description: "Notify everyone in a channel at once, and mention any role, even one nobody else may mention.",
      },
      manageMessages: { label: "Manage messages", description: "Delete messages sent by other members." },
      connect: { label: "Connect", description: "Join voice channels." },
      speak: { label: "Speak", description: "Be heard in voice channels. Without it, they join muted." },
      useSoundboard: {
        label: "Use soundboard",
        description: "Play the server's sounds in voice channels, and choose a join sound.",
      },
      stream: { label: "Video", description: "Turn their camera on or share their screen in voice channels." },
      kickMembers: { label: "Kick members", description: "Remove people; they can come back with a new invite." },
      banMembers: { label: "Ban members", description: "Remove people and stop them from rejoining." },
      administrator: {
        label: "Administrator",
        description: "Every permission in every channel, whatever the channel settings. Grant it with care.",
      },
    },

    members: {
      search: "Search members",
      searchHelper: "By name.",
      noMatch: (query: string) => `No members match “${query}”. Check the spelling.`,
      loadFailed: "Couldn't load the members.",
      owner: "Owner",
      memberRoles: (person: string) => `Roles of ${person}`,
      manage: "Manage",
      manageLabel: (person: string) => `Manage ${person}`,
      kick: "Kick",
      ban: "Ban",
      kickLabel: (person: string) => `Kick ${person}`,
      banLabel: (person: string) => `Ban ${person}`,
      kickTitle: (person: string, server: string) => `Kick ${person} from ${server}?`,
      kickBody: (person: string) => `${person} will be removed from the server. They can rejoin with a new invite.`,
      kicking: "Kicking…",
      banTitle: (person: string, server: string) => `Ban ${person} from ${server}?`,
      banBody: (person: string) => `${person} will be removed and won't be able to rejoin, even with an invite.`,
      banReason: "Reason (optional, visible to moderators)",
      banning: "Banning…",
      kickFailed: (person: string) => `Couldn't kick ${person}`,
      banFailed: (person: string) => `Couldn't ban ${person}`,
      roleFailed: "Couldn't change the roles",
      kicked: (person: string) => `${person} was kicked`,
      banned: (person: string) => `${person} was banned`,
    },

    bans: {
      empty: (server: string) => `No one is banned from ${server}.`,
      loadFailed: "Couldn't load the bans.",
      noReason: "No reason given.",
      bannedOn: (date: string) => `Banned ${date}`,
      revoke: "Revoke ban",
      revokeLabel: (person: string) => `Revoke ban for ${person}`,
      revoking: "Revoking…",
      revokeFailed: (person: string) => `Couldn't revoke the ban of ${person}`,
      revoked: (person: string) => `${person} can join again`,
    },

    emoji: {
      intro: "Pictures everyone here can put in messages and reactions by typing :name:.",
      rules: `PNG, JPEG, GIF or WebP, up to ${EMOJI_UPLOAD_KILOBYTES} KB; a GIF or WebP that moves becomes an animated emoji. Names use ${EMOJI_NAME_LENGTHS} letters, digits and _.`,
      upload: "Upload emoji",
      still: "Still emoji",
      animated: "Animated emoji",
      /** "12 / 50" beside a kind's heading. */
      count: (used: number, maximum: number) => `${count(used)} / ${count(maximum)}`,
      countLabel: (used: number, maximum: number) => `${count(used)} of ${count(maximum)} used`,
      full: "Full",
      bothFull: `This server holds ${MAXIMUM_EMOJIS_PER_GUILD_AND_KIND} still and ${MAXIMUM_EMOJIS_PER_GUILD_AND_KIND} animated emoji, the most it can. Delete some to add others.`,
      empty: "No emoji yet. Upload a picture and everyone here can use it as :name:.",
      noStill: "No still emoji yet.",
      noAnimated: "No animated emoji yet. A GIF or WebP that moves becomes one.",
      adding: "Adding…",
      added: (name: string) => `:${name}: added`,
      nameLabel: (name: string) => `Name of :${name}:`,
      nameInvalid: `Use ${EMOJI_NAME_LENGTHS} letters, digits or _.`,
      nameTaken: "Another emoji here already has this name.",
      renameFailed: "Couldn't rename the emoji",
      deleteLabel: (name: string) => `Delete :${name}:`,
      deleteTitle: (name: string) => `Delete :${name}:?`,
      deleteBody:
        "Messages that use it will show its name instead. Its reactions stay, and people can still take theirs back.",
      deleteSubmit: "Delete emoji",
      deleting: "Deleting…",
      deleteFailed: "Couldn't delete the emoji",
      deleted: (name: string) => `:${name}: deleted`,
      addFailed: (fileName: string) => `Couldn't add ${fileName}`,
      notAPicture: "it isn't a PNG, JPEG, GIF or WebP picture.",
      tooLarge: (size: string) => `it weighs ${size}, and emoji are at most ${EMOJI_UPLOAD_KILOBYTES} KB.`,
      noRoom: "this server has no room left for this kind of emoji. Delete one first.",
      unusable: "the instance couldn't use this picture. Try another file, or a shorter animation.",
      tooMany: "you added many pictures in a short time. Wait a few minutes, then try again.",
      waiting: "Waiting for the others…",
      dismiss: (fileName: string) => `Dismiss ${fileName}`,
      retry: (fileName: string) => `Try ${fileName} again`,
    },

    sounds: {
      intro: "Short sounds anyone here can play in a voice channel, for everyone connected to hear.",
      rules: `Any audio file your browser can play (MP3, WAV, Ogg, M4A…): you keep up to 5.2 seconds of it. Names are ${SOUND_NAME_LENGTHS} characters.`,
      upload: "Upload a sound",
      listLabel: "Sounds",
      count: (used: number, maximum: number) => `${count(used)} / ${count(maximum)}`,
      countLabel: (used: number, maximum: number) => `${count(used)} of ${count(maximum)} used`,
      full: "Full",
      fullSentence: `This server has ${MAXIMUM_SOUNDS_PER_GUILD} sounds, the most it can hold. Delete one to add another.`,
      empty: "No sounds yet. Upload one and everyone in voice can play it.",
      editLabel: (name: string) => `Edit ${name}`,
      deleteLabel: (name: string) => `Delete ${name}`,
      deleteTitle: (name: string) => `Delete ${name}?`,
      deleteBody: "It leaves everyone's soundboard, and stops being the join sound of whoever chose it.",
      deleteSubmit: "Delete sound",
      deleting: "Deleting…",
      deleteFailed: "Couldn't delete the sound",
      deleted: (name: string) => `${name} deleted`,
      addTitle: "Add a sound",
      reading: (fileName: string) => `Reading ${fileName}…`,
      unreadable: (fileName: string) => `Your browser can't read ${fileName} as audio. Try an MP3, WAV, Ogg or M4A file.`,
      tooLargeFile: (size: string) => `This file weighs ${size}. Choose one under ${SOUND_SOURCE_MEGABYTES} MB: only 5.2 seconds are kept anyway.`,
      /** The desktop app decodes the whole file itself, so it refuses very long ones. */
      tooLongFile: "This sound is too long to trim here. Choose a file under 10 minutes: only 5.2 seconds are kept anyway.",
      trim: "Part to keep",
      waveform: (fileName: string) => `Waveform of ${fileName}`,
      trimHelp: "Up to 5.2 seconds. Click or drag on the waveform to move the selection; the sliders set its start and end.",
      start: "Start",
      end: "End",
      kept: (seconds: string) => `${seconds} kept`,
      volume: "Volume",
      previewSelection: "Preview",
      stopPreview: "Stop",
      name: "Sound name",
      nameHelper: `${SOUND_NAME_LENGTHS} characters. Everyone sees it on the soundboard.`,
      nameLength: `Use ${SOUND_NAME_LENGTHS} characters.`,
      nameControl: "Remove the invisible characters from the name.",
      emoji: "Emoji",
      emojiHelper: "Optional. It shows on the soundboard and by whoever plays the sound.",
      chooseEmoji: "Choose an emoji",
      changeEmoji: (emoji: string) => `Emoji: ${emoji}. Change it`,
      change: "Change",
      removeEmoji: "Remove the emoji",
      submit: "Add sound",
      adding: "Adding…",
      added: (name: string) => `${name} added`,
      addFailed: "Couldn't add the sound",
      limitReached: `This server already has ${MAXIMUM_SOUNDS_PER_GUILD} sounds. Delete one first.`,
      tooMany: "You added many sounds in a short time. Wait a few minutes, then try again.",
      refused: "The instance refused this sound. Check its name and emoji (a server emoji may have been deleted), then try again.",
      editTitle: (name: string) => `Edit ${name}`,
      save: "Save changes",
      saveFailed: "Couldn't save the sound",
      saved: (name: string) => `${name} saved`,
    },

    invites: {
      empty: "No active invites.",
      loadFailed: "Couldn't load the invites.",
      createInvite: "Create invite",
      creating: "Creating…",
      createFailed: "Couldn't create an invite",
      created: (code: string) => `Invite ${code} created`,
      createdBy: (person: string) => `Created by ${person}`,
      uses: (uses: number, maximum: number | null) =>
        maximum === null
          ? plural(uses, { one: `${count(uses)} use`, other: `${count(uses)} uses` })
          : `${count(uses)} / ${count(maximum)} uses`,
      /** `relativeTime` is "in 3 days", from `Intl.RelativeTimeFormat`. */
      expiresIn: (relativeTime: string) => `Expires ${relativeTime}`,
      expired: "Expired",
      neverExpires: "Never expires",
      createTitle: "Create an invite",
      createSubmit: "Create invite",
      revoke: "Revoke",
      revokeLabel: (code: string) => `Revoke invite ${code}`,
      revokeTitle: "Revoke this invite?",
      revokeBody: "The link will stop working. People who already joined stay in the server.",
      revokeSubmit: "Revoke invite",
      revoking: "Revoking…",
      revokeFailed: "Couldn't revoke the invite",
    },

    moderationLog: {
      empty: "Nothing recorded yet. Changes to roles, channels, invites and members will show here.",
      loadFailed: "Couldn't load the moderation log.",
      loadOlder: "Load older entries",
      loadingOlder: "Loading older entries…",
      loadOlderFailed: "Couldn't load older entries.",
      reason: (reason: string) => `Reason: ${reason}`,
      deletedAccount: "A deleted account",
      formerMember: "a former member",
      deletedRole: "a deleted role",
      deletedChannel: "a deleted channel",
      channelCreate: (actor: string, channel: string) => `${actor} created #${channel}`,
      channelUpdate: (actor: string, channel: string) => `${actor} edited #${channel}`,
      channelDelete: (actor: string) => `${actor} deleted a channel`,
      overwriteSet: (actor: string, target: string, channel: string) =>
        `${actor} changed what ${target} can do in #${channel}`,
      overwriteDelete: (actor: string, target: string, channel: string) =>
        `${actor} removed the permissions of ${target} in #${channel}`,
      roleCreate: (actor: string, role: string) => `${actor} created the role ${role}`,
      roleUpdate: (actor: string, role: string) => `${actor} edited the role ${role}`,
      roleDelete: (actor: string) => `${actor} deleted a role`,
      rolesReorder: (actor: string) => `${actor} reordered the roles`,
      channelsReorder: (actor: string) => `${actor} reordered the channels`,
      memberRoleAdd: (actor: string, role: string, member: string) => `${actor} gave ${role} to ${member}`,
      memberRoleRemove: (actor: string, role: string, member: string) => `${actor} took ${role} from ${member}`,
      memberKick: (actor: string, member: string) => `${actor} kicked ${member}`,
      memberBanAdd: (actor: string, member: string) => `${actor} banned ${member}`,
      memberBanRemove: (actor: string, member: string) => `${actor} revoked the ban of ${member}`,
      messageDelete: (actor: string, author: string, channel: string) =>
        `${actor} deleted a message by ${author} in #${channel}`,
      messageBulkDelete: (actor: string, messages: number, channel: string) =>
        `${actor} deleted ${count(messages)} ${plural(messages, { one: "message", other: "messages" })} in #${channel}`,
      messageBulkDeleteBy: (actor: string, messages: number, author: string, channel: string) =>
        `${actor} deleted ${count(messages)} ${plural(messages, { one: "message", other: "messages" })} by ${author} in #${channel}`,
      messagePin: (actor: string, channel: string) => `${actor} pinned a message in #${channel}`,
      messageUnpin: (actor: string, channel: string) => `${actor} unpinned a message in #${channel}`,
      messageReactionRemove: (actor: string, channel: string) =>
        `${actor} removed reactions from a message in #${channel}`,
      guildRename: (actor: string, before: string, after: string) =>
        `${actor} renamed the server from ${before} to ${after}`,
      guildUpdate: (actor: string) => `${actor} edited the server`,
      inviteCreate: (actor: string, code: string) => `${actor} created the invite ${code}`,
      inviteDelete: (actor: string, code: string) => `${actor} revoked the invite ${code}`,
      emojiCreate: (actor: string, name: string) => `${actor} added the emoji :${name}:`,
      emojiRename: (actor: string, before: string, after: string) =>
        `${actor} renamed the emoji :${before}: to :${after}:`,
      emojiDelete: (actor: string, name: string) => `${actor} deleted the emoji :${name}:`,
      soundCreate: (actor: string, name: string) => `${actor} added the sound ${name}`,
      soundUpdate: (actor: string, name: string) => `${actor} edited the sound ${name}`,
      soundDelete: (actor: string, name: string) => `${actor} deleted the sound ${name}`,
      roleMenuCreate: (actor: string, channel: string) => `${actor} sent a role menu in #${channel}`,
      roleMenuUpdate: (actor: string, channel: string) => `${actor} edited a role menu in #${channel}`,
      joinRolesUpdate: (actor: string) => `${actor} changed the roles given to new members`,
      emojiChange: (before: string, after: string) => `Emoji: ${before || "none"} to ${after || "none"}`,
      unknown: (actor: string) => `${actor} made a change this version of Mellow can't show yet`,
      nameChange: (before: string, after: string) => `Name: ${before} to ${after}`,
      topicChange: (topic: string) => `New topic: ${topic}`,
      topicCleared: "Topic removed",
      bitrateChange: (kilobits: number) => `Bitrate: ${count(kilobits)} kbit/s`,
      colorChange: "Colour changed",
      displayedSeparatelyChange: (isOn: boolean): string => (isOn ? "Members now displayed separately" : "Members no longer displayed separately"),
      mentionableChange: (isOn: boolean): string => (isOn ? "Anyone can now mention this role" : "Only members allowed to mention all roles can now mention it"),
      permissionsAdded: (key: "permissions" | "allow" | "deny", names: string) =>
        key === "deny" ? `Now denied: ${names}` : key === "allow" ? `Now allowed: ${names}` : `Granted: ${names}`,
      permissionsRemoved: (key: "permissions" | "allow" | "deny", names: string) =>
        key === "deny" ? `No longer denied: ${names}` : key === "allow" ? `No longer allowed: ${names}` : `Removed: ${names}`,
      rolesAdded: (names: string) => `Roles added: ${names}`,
      rolesRemoved: (names: string) => `Roles removed: ${names}`,
    },
  },

  channelSettings: {
    channelSettings: "Channel settings",
    /** The settings dialog's name for screen readers: "Channel settings, general". */
    channelSettingsOf: (channel: string) => `Channel settings, ${channel}`,
    sections: {
      overview: "Overview",
      permissions: "Permissions",
    },
    backToChannelSettings: "Back to channel settings",

    overview: {
      channelName: "Channel name",
      channelNameHelper: "Up to 100 characters.",
      topic: "Topic",
      topicHelper: "Shown at the top of the channel. Up to 1,024 characters.",
      nameRequired: "Give the channel a name.",
      saveFailed: "Couldn't save the channel",
      bitrate: "Bitrate",
      bitrateHelper: "Higher is clearer, but uses more data for each listener. In a browser, the change applies once you join the channel again; the desktop app follows at once.",
      bitrateOption: (kilobits: number) => `${count(kilobits)} kbit/s`,
      bitrateRecommended: "Recommended",
    },

    permissions: {
      intro: (channel: string) =>
        `Choose who can see and use #${channel}. Inherit keeps what their roles and this channel's other settings allow.`,
      targets: "Roles and members",
      add: "Add a role or member",
      addTitle: (channel: string) => `Add to #${channel}`,
      addSubtitle: "Its permissions here start on Inherit; change them once it is in the list.",
      search: "Search roles and members",
      roles: "Roles",
      members: "Members",
      noMatch: (query: string) => `No roles or members match “${query}”. Check the spelling.`,
      nothingToAdd: "Every role and member you can manage is already in the list.",
      loadingMembers: "Loading members…",
      addFailed: "Couldn't add it to the channel",
      remove: "Remove",
      removeLabel: (name: string) => `Remove ${name} from this channel's permissions`,
      removing: "Removing…",
      removeFailed: "Couldn't remove it from the channel",
      saveFailed: "Couldn't save the permissions",
      lockedTarget: "You can only change roles below your highest role.",
      lockedTargetRow: (name: string) => `${name}, locked`,
      lockedPermissions: "You can only change permissions you have in this channel.",
      everyoneNote: "@everyone applies to everyone in the server. Roles and members in the list override it.",
      states: { deny: "Deny", inherit: "Inherit", allow: "Allow" },
      /** Under each name in the list. */
      targetKinds: { role: "Role", member: "Member", everyone: "Everyone on the server" },
      /** The permissions a role or member has set to Deny or Allow here. */
      setCount: (permissions: number) =>
        `${count(permissions)} ${plural(permissions, { one: "override", other: "overrides" })}`,
      /** "Inherited: allowed by the roles", the state word in its colour. */
      inherited: { before: "Inherited: ", allowed: "allowed", denied: "denied", after: " by the roles" },
      /** Channel words where the role editor's server-wide words would mislead. */
      channelWords: {
        viewChannels: { label: "View channel", description: "See this channel and read what is posted in it." },
        manageChannels: { label: "Manage channel", description: "Rename this channel and change its topic and icon." },
        manageRoles: { label: "Manage permissions", description: "Change who can do what in this channel." },
      },
    },
  },

  iconEditor: {
    formats: (maximumSize: string) =>
      `PNG, JPEG, GIF or WebP, up to ${maximumSize}. You choose the square once the picture is open.`,
    server: {
      title: "Server icon",
      emptyText: "The server's initials show until you add an icon.",
      note: "Shown in the server list. Animated GIFs play while the pointer is on them.",
    },
    channel: {
      title: "Channel icon",
      emptyText: "The # shows until you add an icon.",
      note: "Shown small and still, in place of the # beside the channel's name.",
    },
    upload: "Upload icon",
    uploading: "Uploading icon…",
    remove: "Remove icon",
    removing: "Removing icon…",
    saved: "Icon saved.",
    removed: "Icon removed.",
    changeFailed: "Couldn't change the icon",
    removeFailed: "Couldn't remove the icon",
    crop: {
      title: "Choose the square",
      subtitle: "Drag the picture and zoom until the square holds what you want to show. The rest is cut away.",
      stage: "Picture to crop",
      stageHint: "Arrow keys move the picture, Shift moves it further, + and − zoom, Enter saves.",
      zoom: "Zoom",
      centre: "Centre it",
      samples: "At its real size",
      sampleAtRest: "In the list",
      sampleSelected: "Selected",
      opening: "Opening the picture…",
      save: "Save icon",
      saving: "Uploading…",
    },
  },

  settings: {
    userSettings: "User settings",
    appSettings: "App settings",
    myAccount: "My account",
    profile: "Profile",
    about: "About",
    notifications: "Notifications",
    sounds: "Sounds",
    voice: "Voice",
    accessibility: "Accessibility",
    closeSettings: "Close settings",
    escapeKey: "Esc",
    signOut: "Sign out",
    signOutFailed: "Couldn't sign out",
    backToUserSettings: "Back to user settings",
    webClient: "Mellow web client",
    sourceCode: "Source code",
    licence: "Mellow is free software under the AGPL-3.0 licence. You can read, change and share its code.",
    sourceCodeOnGitHub: "Source code on GitHub",
    thirdPartyNotices: "Third-party licences",
  },

  /** Settings, Accessibility (docs/design/web-animation-setting.md). */
  accessibilitySettings: {
    intro: "This setting stays in this browser.",
    animatedPictures: "Animated pictures",
    animateOnHover: "Animate on hover",
    animateOnHoverDescription:
      "Avatars and server icons play while you point at them or focus them. Custom emoji, banners and Melli play all the time.",
    alwaysAnimate: "Always animate",
    alwaysAnimateDescription:
      "Avatars, server icons, custom emoji, banners and Melli play all the time, even when your device asks to reduce motion.",
    reducedMotionNote: "Your device asks to reduce motion: with “Animate on hover”, pictures and Melli stay still.",
  },

  /** Settings, Voice (docs/design/web-voice-comfort.md). */
  voiceSettings: {
    intro: "These settings stay in this browser.",
    inputDevice: "Microphone",
    outputDevice: "Output",
    defaultDevice: (name: string | null) => (name ? `Default (${name})` : "Default"),
    unnamedMicrophone: (position: number) => `Microphone ${count(position)}`,
    unnamedOutput: (position: number) => `Output ${count(position)}`,
    devicesHidden: "Your browser names your devices only once the microphone is allowed.",
    allowMicrophone: "Allow the microphone",
    unpluggedDevice: "Unplugged device",
    outputUnsupported: "Your browser doesn't let a page choose where sound plays: Mellow uses your system's output.",
    inputDeviceMissing: "This microphone is unplugged. Mellow uses the default one until it's back.",
    outputDeviceMissing: "This output is unplugged. Mellow uses the default one until it's back.",
    inputVolume: "Microphone volume",
    outputVolume: "Output volume",
    soundboardVolume: "Soundboard volume",
    soundboardVolumeDescription: "Sounds people play in voice, and join sounds.",
    percent: (value: number) => `${count(value)}%`,
    milliseconds: (value: number) => `${count(value)} ms`,
    decibels: (value: number) => `${value < 0 ? "\u2212" : ""}${count(Math.abs(value))} dB`,
    inputMode: "Input mode",
    voiceActivity: "Voice activity",
    voiceActivityDescription: "Your microphone opens when you speak.",
    pushToTalk: "Push to talk",
    pushToTalkDescription: "Your microphone opens while you hold a key.",
    shortcut: "Push-to-talk key",
    noKey: "No key",
    recordKey: "Choose a key",
    changeKey: "Change key",
    clearKey: "Clear key",
    recording: "Press a key… Esc cancels.",
    keyRecorded: (key: string) => `Push to talk: ${key}.`,
    keyCleared: "Push-to-talk key cleared.",
    noKeyWarning: "Choose a key: without one, nobody hears you.",
    focusNote: "Your browser only sees your keys while the Mellow tab is in front.",
    characterKeyNote: "While you're in voice, this key no longer types in text fields.",
    releaseDelay: "Release delay",
    releaseDelayDescription: "Your microphone stays open this long after you let go, so your last word isn't cut.",
    pushToTalkSounds: "Push-to-talk sounds",
    pushToTalkSoundsDescription: "A soft click when your microphone opens and closes.",
    sensitivity: "Input sensitivity",
    automaticSensitivity: "Adjust automatically",
    automaticSensitivityDescription: "Your browser and Mellow tell your voice from silence.",
    threshold: "Threshold",
    thresholdDescription: "Your voice goes through when the bar passes the mark.",
    microphoneTest: "Microphone test",
    testDescription: "Speak: the bar follows your voice.",
    liveDescription: "You're in voice: the bar follows your microphone.",
    startTest: "Test the microphone",
    stopTest: "Stop the test",
    level: "Microphone level",
    voiceProcessing: "Voice processing",
    noiseSuppression: "Noise suppression",
    noiseSuppressionModes: {
      advanced: {
        label: "Advanced",
        description: "A small neural network (RNNoise) removes fans, typing and room noise, on your device.",
      },
      browser: { label: "Browser", description: "Your browser's own filter: lighter, it lets more noise through." },
      off: { label: "Off", description: "Your voice goes out as your microphone hears it. For a good microphone in a quiet room." },
    },
    noiseSuppressorProblems: {
      unsupported: "Your browser can't run advanced suppression, so Mellow uses the browser's.",
      failed: "Advanced suppression couldn't start, so Mellow uses the browser's. Choose it again to retry.",
    },
    voiceEnhancement: "Enhanced voice",
    voiceEnhancementDescription:
      "Evens out your voice and gives it presence for a clean, steady sound, like on a stream. It replaces your browser's automatic gain.",
    voiceEnhancementStyle: "Style",
    voiceEnhancementPresets: {
      natural: { label: "Natural", description: "Your voice as it is, only steadier." },
      streamer: { label: "Streamer", description: "More presence, less room boom." },
      warm: { label: "Warm", description: "More body, softer highs." },
      clear: { label: "Clear", description: "Less low end, more clarity, for boomy microphones." },
      custom: { label: "Custom", description: "Your own curve. Pick a style to start again from it." },
    },
    equalizerBands: { bass: "Bass", mids: "Mids", treble: "Treble" },
    equalizerDecibels: (value: number) => `${value > 0 ? "+" : value < 0 ? "\u2212" : ""}${count(Math.abs(value))} dB`,
    hearYourself: "Hear yourself",
    hearYourselfDescription:
      "Hear your voice as others will. Wear headphones: on speakers the sound loops back into the microphone and howls.",
    /** Keys whose printed character says nothing; others show what they type. */
    namedKeys: {
      Space: "Space",
      ControlLeft: "Left Ctrl",
      ControlRight: "Right Ctrl",
      ShiftLeft: "Left Shift",
      ShiftRight: "Right Shift",
      AltLeft: "Left Alt",
      AltRight: "Right Alt",
      MetaLeft: "Left Meta",
      MetaRight: "Right Meta",
      CapsLock: "Caps Lock",
      Enter: "Enter",
      Backspace: "Backspace",
    } as Record<string, string>,
    video: "Video",
    camera: "Camera",
    cameraNamesHidden: "Camera names show after a first test.",
    testCamera: "Test the camera",
    stopCameraTest: "Stop the test",
    cameraPreview: "Camera preview",
    cameraPreviewDescription: "Only you see this preview, mirrored as in a mirror; the others see you the right way round. It stops when you leave this page.",
    cameraLiveDescription: "Your camera is on in the call: this is it, mirrored as in a mirror; the others see you the right way round.",
    cameraPreviewIdle: "Test the camera to see yourself here.",
    cameraDeviceMissing: "Your chosen camera is unplugged: Mellow uses the default one until it's back.",
  },

  /** Notifications, mutes and the permission bar (docs/design/web-notifications.md). */
  notifications: {
    // In a browser notification.
    spoiler: "spoiler",
    sentFiles: (files: number) => (files === 1 ? "Sent a file" : `Sent ${count(files)} files`),
    titleWithCount: (place: string, messages: number) => `${place}, ${count(messages)} new messages`,
    newMessageFrom: (author: string) => `New message from ${author}`,
    channelInServer: (channel: string, server: string) => `#${channel} · ${server}`,
    // The one-time permission bar.
    barText: "Get a notification when someone mentions you or writes to you.",
    turnOn: "Turn on notifications",
    /** The phone bar's one row; the full sentence stays its accessible name. */
    barTextShort: "Notifications are off",
    turnOnShort: "Turn on",
    notNow: "Not now",
    turnedOn: "Notifications turned on.",
    refused: "Your browser blocked notifications. You can allow them later in the site settings.",
    askLater: "Notifications stay off. You can turn them on in User settings, Notifications.",
    // User settings → Notifications.
    title: "Notifications",
    intro: "While your status is Do not disturb, nothing notifies you. These settings stay in this browser.",
    desktop: "Desktop notifications",
    desktopAsk: "Your browser will ask you once.",
    desktopAllowed: "Mentions and direct messages show on your desktop while Mellow is in the background.",
    desktopBlocked:
      "Your browser blocks notifications from this site. Allow them in the site settings next to the address, then come back.",
    desktopUnsupported: "This browser can't show notifications from Mellow.",
    previews: "Show message previews",
    previewsDescription: "Show the start of the message. When off, a notification only says who wrote.",
    sound: "Sound",
    soundDescription: "Play a soft chime when a mention or a direct message arrives.",
    // Menus and the per-place dialog.
    muteMenu: "Mute",
    unmute: "Unmute",
    settingsMenu: "Notification settings",
    unmuted: (place: string) => `${place} unmuted.`,
    dialogTitle: (place: string) => `Notifications for ${place}`,
    muteLegend: "Mute",
    muteDescription:
      "A muted place stays quiet: no unread marks and no notifications, except when someone mentions you.",
    dontMute: "Don't mute",
    muteFor: {
      "15-minutes": "For 15 minutes",
      "1-hour": "For 1 hour",
      "8-hours": "For 8 hours",
      "24-hours": "For 24 hours",
      "until-turned-back-on": "Until I turn it back on",
    },
    mutedUntilTime: (time: string) => `Until ${time}`,
    mutedNow: "Now",
    levelLegend: "Notify me about",
    levels: {
      all: { label: "All messages", description: "A notification for every message." },
      mentions: { label: "Only mentions", description: "When someone writes @ and your name." },
      nothing: { label: "Nothing", description: "No notifications. Mentions still show their red badge." },
    },
    sameAsServer: "Same as the server",
    sameAsServerNow: (level: string) => `Now: ${level}.`,
    saved: (place: string) => `Notification settings saved for ${place}.`,
    /** A row's accessible name when muted: "memes, muted". */
    withMuted: (name: string) => `${name}, muted`,
  },

  // User settings → Sounds (DESIGN.md 2.11).
  sounds: {
    intro: "Mellow answers what you do with soft, short sounds. Keep only the ones you like. These settings stay on this device.",
    all: "Interface sounds",
    allDescription: "Turn every sound below on or off at once.",
    volume: "Volume",
    volumeDescription: "How loud every interface sound plays, from a whisper to as recorded.",
    listen: (name: string) => `Listen: ${name}`,
    clicks: "Clicks",
    clicksDescription: "Buttons and choices.",
    typing: "Typing",
    typingDescription: "A light tick for each key in the message field.",
    send: "Sending",
    sendDescription: "Your message leaves.",
    attach: "Files",
    attachDescription: "A file joins the message you are writing.",
    reactions: "Reactions",
    reactionsDescription: "You add or remove a reaction.",
    navigation: "Navigation",
    navigationDescription: "You open another channel, conversation, server or tab.",
    menus: "Menus and dialogs",
    menusDescription: "A menu or a dialog opens or closes.",
    switches: "Switches",
    switchesDescription: "A switch turns on or off.",
    errors: "Errors",
    errorsDescription: "Something you asked for failed.",
    screenShare: "Screen share",
    screenShareDescription: "Your screen share starts or stops.",
  },
  account: {
    /** The account's one name (ADR-0048): also how people sign in and add each other. */
    displayName: "Name",
    email: "Email",
    password: "Password",
    editDisplayName: "Edit name",
    changeDisplayName: "Change your name",
    changePassword: "Change password",
    changingPassword: "Changing password…",
    displayNameHelper:
      "2 to 32 characters: letters, digits, spaces, dots, dashes and underscores. You sign in with it, and your friend code keeps working.",
    nameChecking: "Checking…",
    nameAvailable: "This name is free.",
    nameTaken: "Someone already has this name, whatever the capitals or accents.",
    nameInvalid: "Use 2 to 32 letters, digits, spaces, dots, dashes or underscores.",
    currentPassword: "Current password",
    newPassword: "New password",
    confirmNewPassword: "Confirm new password",
    passwordsDiffer: "Doesn't match the new password.",
    wrongCurrentPassword: "the current password is wrong.",
    displayNameFailed: "Couldn't change your name",
    passwordFailed: "Couldn't change the password",
    displayNameSaved: "Name saved.",
    passwordChanged: "Password changed. Your other devices are signed out.",
  },

  /** The permanent code others add an account by (ADR-0048). */
  friendCode: {
    label: "Your friend code",
    hint: "Share it so people can add you. It never changes, even when you change your name.",
    copy: "Copy",
    copiedShort: "Copied",
    copied: "Friend code copied",
    copyFailed: "Couldn't copy your friend code. Select it and copy it by hand.",
  },

  profile: {
    formats: (maximumSize: string) =>
      `Pictures can be PNG, JPEG, GIF or WebP, up to ${maximumSize}. You frame them once they're open, and animated GIFs stay animated.`,
    tooLarge: (maximumSize: string) => `the picture is larger than ${maximumSize}. Choose a smaller one.`,
    unreadable: "the picture couldn't be read, or it's over 8192 pixels a side or 600 frames. Choose another one.",
    notAPicture: "choose a PNG, JPEG, GIF or WebP picture.",
    preview: "Preview",
    avatar: {
      title: "Avatar",
      emptyText: "Your initial shows until you add a picture.",
      saved: "Avatar saved.",
      removed: "Avatar removed.",
      change: "Change avatar",
      uploading: "Uploading avatar…",
      remove: "Remove avatar",
      removing: "Removing avatar…",
      changeFailed: "Couldn't change the avatar",
      removeFailed: "Couldn't remove the avatar",
      crop: {
        title: "Frame your avatar",
        subtitle: "Drag the picture and zoom until the circle holds what you want to show. The rest is cut away.",
        save: "Save avatar",
        sampleProfile: "In your profile",
        sampleMessages: "Beside your messages",
      },
    },
    banner: {
      title: "Profile banner",
      emptyText: "A veil of your avatar’s colour shows until you add a picture.",
      saved: "Banner saved.",
      removed: "Banner removed.",
      change: "Change banner",
      uploading: "Uploading banner…",
      remove: "Remove banner",
      removing: "Removing banner…",
      changeFailed: "Couldn't change the banner",
      removeFailed: "Couldn't remove the banner",
      crop: {
        title: "Frame your banner",
        subtitle: "Drag the picture and zoom until the band holds what you want to show. The rest is cut away.",
        save: "Save banner",
      },
    },
  },
  /** Settings → Security and the sign-in card's second step (ADR-0049). */
  security: {
    title: "Security",
    twoFactorHeading: "Two-factor sign-in",
    offIntro:
      "After your password, Mellow also asks for a code from an authenticator app on your phone (Aegis, 2FAS, Google Authenticator…), so a stolen password alone can't open your account.",
    onStatus: "On. Signing in asks for a code from your authenticator app.",
    recoveryCodesLeft: (left: number) =>
      `${count(left)} ${plural(left, { one: "recovery code", other: "recovery codes" })} left.`,
    noRecoveryCodesLeft: "No recovery code left: get new ones before you lose your phone.",
    turnOn: "Turn on two-factor sign-in",
    turnOff: "Turn off",
    turnOffTitle: "Turn off two-factor sign-in",
    turningOff: "Turning off…",
    newRecoveryCodes: "Get new recovery codes",
    newRecoveryCodesHelper: "Your current recovery codes stop working.",
    gettingRecoveryCodes: "Getting codes…",
    passwordStepTitle: "Confirm it's you",
    passwordStepHelper: "Enter your password to set up two-factor sign-in.",
    continue: "Continue",
    continuing: "Checking…",
    scanTitle: "Add Mellow to your authenticator app",
    scanStep: "1. Scan this QR code with the app.",
    qrCodeLabel: "QR code that adds your Mellow account to an authenticator app",
    manualKeyLabel: "Can't scan it? Enter this key in the app",
    copyKey: "Copy key",
    copied: "Copied.",
    copyFailed: "Couldn't copy. Select the text instead.",
    confirmStep: "2. Enter the 6-digit code the app shows.",
    codeFromApp: "Code from the app",
    codeHelper: "6 digits, or one of your recovery codes.",
    turnOnButton: "Turn on",
    turningOn: "Turning on…",
    codesTitle: "Save your recovery codes",
    codesIntro:
      "If you lose your phone, each of these codes signs you in once. Keep them somewhere safe, like a password manager: Mellow shows them only now.",
    codesListLabel: "Recovery codes",
    download: "Download",
    copyAll: "Copy all",
    savedThem: "I've saved them",
    codesFileHeading: (username: string, instance: string) => `Mellow recovery codes for @${username} on ${instance}`,
    codesFileName: "mellow-recovery-codes.txt",
    turnedOn: "Two-factor sign-in is on.",
    turnedOff: "Two-factor sign-in is off.",
    newCodesReady: "New recovery codes are ready. The old ones no longer work.",
    loadFailed: "Couldn't load your security settings",
    tryAgain: "Try again",
    loading: "Loading…",
    startFailed: "Couldn't set up two-factor sign-in",
    enableFailed: "Couldn't turn on two-factor sign-in",
    disableFailed: "Couldn't turn off two-factor sign-in",
    regenerateFailed: "Couldn't get new recovery codes",
    wrongCodeTyped: (when: string) =>
      `Last wrong code typed for your account: ${when}. If it wasn't you, someone knows your password: change it.`,
    signIn: {
      subtitle: "Open your authenticator app and enter the code it shows for this account.",
      recoverySubtitle: "Enter one of the recovery codes you saved. Each works once.",
      code: "Code",
      recoveryCode: "Recovery code",
      codeMissing: "Enter the 6-digit code.",
      recoveryCodeMissing: "Enter a recovery code, like abcd-efgh-ijkl-mnop.",
      verify: "Verify",
      verifying: "Verifying…",
      useRecoveryCode: "Use a recovery code",
      useAuthenticator: "Use the authenticator app",
      backToSignIn: "Back to sign in",
      verifyFailed: "Couldn't sign in",
      expired: "This sign-in took too long. Enter your password again.",
      codesLocked: "Too many wrong codes: app codes are refused for a while. Try again later or use a recovery code.",
    },
  },
  /** The profile modal and hover card (DESIGN.md §5.7.1, §5.7.2). */
  profileCard: {
    moreActionsFor: (person: string) => `More actions for ${person}`,
    editProfile: "Edit profile",
    noDetailsYet: "You have no About me or links yet.",
    roles: "Roles",
    rolesOf: (person: string) => `Roles of ${person}`,
    memberSince: "Member since",
    mellow: "Mellow",
    memberSinceOn: (place: string) => `On ${place} since`,
    viewProfile: "View profile",
    /** In a message's menu: the keyboard's way to its author's profile. */
    viewProfileOf: (person: string) => `View ${person}'s profile`,
    moreRoles: (roles: number) => `${count(roles)} more ${plural(roles, { one: "role", other: "roles" })}`,
  },

  /** "About me" and links (ADR-0050): in a profile, and their editor in settings, Profile. */
  profileDetails: {
    aboutMe: "About me",
    links: "Links",
    linkLabel: (label: string, host: string) => `${label} (${host})`,
    opensInNewTab: "opens in a new tab",
    loading: "Loading the profile…",
    loadFailed: "Couldn't load the About me and links.",
    editorTitle: "About me and links",
    editorIntro: "Shown in your profile to the people you share a server or a conversation with.",
    aboutMeHelper: (maximum: number) => `Up to ${maximum} characters. **Bold**, *italics* and links work; lists and headings don't.`,
    remaining: (characters: number) =>
      plural(characters, { one: `${count(characters)} character left`, other: `${count(characters)} characters left` }),
    linksHelper: (maximum: number) =>
      `Up to ${maximum} links starting with https://. Their site icons are fetched by this server, never by people's browsers.`,
    linkAddress: (position: number) => `Address of link ${position}`,
    linkName: (position: number) => `Name of link ${position}`,
    linkNamePlaceholder: "Name (optional)",
    addLink: "Add a link",
    removeLink: (position: number) => `Remove link ${position}`,
    notHttps: "Use a full address starting with https://.",
    tooLong: "Keep the address under 300 characters and the name under 40.",
    save: "Save About me and links",
    saving: "Saving…",
    saved: "About me and links saved.",
    saveFailed: "Couldn't save the About me and links",
    loadEditorFailed: "Couldn't load your About me and links.",
  },
  /** Role icons (ADR-0050), in server settings, Roles, and next to names. */
  roleIcons: {
    title: "Role icon",
    intro: "Shown next to the names of this role's members, when it is their highest role with an icon.",
    none: "No icon",
    formats: (kilobytes: number) => `A PNG, JPEG, GIF or WebP up to ${kilobytes} KB, its centred square kept; GIFs stay animated.`,
    uploadPicture: "Upload a picture",
    uploading: "Uploading…",
    chooseEmoji: "Choose an emoji",
    remove: "Remove icon",
    removing: "Removing…",
    saved: "Role icon saved.",
    removed: "Role icon removed.",
    changeFailed: "Couldn't change the role icon",
    removeFailed: "Couldn't remove the role icon",
    tooLarge: (kilobytes: number) => `the picture is larger than ${kilobytes} KB. Choose a smaller one.`,
    unreadable: "the picture couldn't be read. Choose another one.",
    currentIcon: (role: string) => `Icon of ${role}`,
  },

  /** The desktop client's own words (ADR-0051), generated into its catalogue from this file. */
  desktop: {
    /** The application menu's item that ends the app. */
    quitMellow: "Quit Mellow",
    /** The menu bar item's entry that brings the window to the front. */
    openMellow: "Open Mellow",
    /** The desktop window's own title band buttons (Linux, Windows; DESIGN.md §4.2, Window chrome). */
    minimiseWindow: "Minimise",
    maximiseWindow: "Maximise",
    /** The maximise button while the window is maximised. */
    restoreWindow: "Restore",
    closeWindow: "Close",
    /** User settings, Appearance: what the window's close button does (Discord's "Minimise to tray"). */
    keepRunningInBackground: "Keep running in the background",
    keepRunningInBackgroundMenuBar: "Closing the window keeps Mellow in the menu bar and the Dock, with your call and notifications. Quit with Cmd+Q.",
    keepRunningInBackgroundTray: "Closing the window keeps Mellow in the system tray, with your call and notifications. Quit from its menu or with Ctrl+Q.",
    /** Linux without a StatusNotifierItem host (GNOME without the AppIndicator extension). */
    keepRunningInBackgroundNoTray: "Your desktop shows no system tray, so closing the window quits Mellow.",
    /** The notification settings dialog's sentence: the choices stay in the app on this computer. */
    notificationsIntro: "While your status is Do not disturb, nothing notifies you. These settings stay on this computer.",
    /** User settings, Appearance: the theme and the language, kept in the app on this computer. */
    appearance: "Appearance",
    appearanceIntro: "These settings stay on this computer.",
    /** User settings, Accessibility: the animated pictures choice, kept in the app on this computer. */
    accessibilityIntro: "This setting stays on this computer.",
    theme: "Theme",
    themeSystem: "Same as this computer",
    themeLight: "Light",
    themeDark: "Dark",
    language: "Language",
    languageSystem: "Same as this computer",
    /** Language names, each in its own language. */
    languageEnglish: "English",
    languageFrench: "Français",
    /** User settings, About: the app's name. */
    desktopApp: "Mellow for desktop",
    /** User settings, About: the app's version and its self-update (ADR-0057). */
    appVersion: (version: string) => `Version ${version}`,
    updates: "Updates",
    automaticUpdates: "Automatic updates",
    automaticUpdatesDescription:
      "Mellow looks for a new version about once a day, downloads it and checks its signature. It installs when you restart or quit Mellow, never during a call.",
    checkForUpdates: "Check for updates",
    updateChecking: "Looking for a new version…",
    updateUpToDate: "Mellow is up to date.",
    updateDownloading: (version: string) => `Downloading Mellow ${version}…`,
    updateReady: (version: string) => `Mellow ${version} is ready. It installs when you restart or quit Mellow.`,
    restartToUpdate: "Restart to update",
    /** The user card's button when an update is ready. */
    restartToUpdateTo: (version: string) => `Restart to update to Mellow ${version}`,
    updateAfterCall: "Leave the call to restart and update.",
    updateInstalling: (version: string) => `Installing Mellow ${version}…`,
    updateNotPackaged: "This copy of Mellow wasn't installed from a release package, so it can't update itself.",
    updatePackageManager: "Mellow was installed by your package manager: update it there.",
    updateInstalledElsewhere:
      "This copy of Mellow isn't where its install script puts it (~/.local/bin), so it can't update itself. Install the latest package with its install.sh.",
    updateNotWritable: "Mellow can't write to the folder it's installed in, so it can't update itself.",
    updateTranslocated: "macOS opened Mellow from a temporary read-only copy. Move Mellow to your Applications folder, open it from there, then check again.",
    updateUnsupportedSystem: "Mellow can't update itself on this system yet. Download new versions from its releases on GitHub.",
    updateElevated: "Mellow is running as administrator, so it won't update itself. Open it normally, then check again.",
    updateNoFfmpeg: "Mellow found none of the FFmpeg versions its packages are built for (6 to 9). Install your distribution's FFmpeg libraries, then check again.",
    updateNetwork: "Couldn't download the update. Check your connection and try again.",
    updateNoPackage: "The new version has no package for this system yet.",
    updateBadSignature: "The downloaded update isn't signed by Mellow, so it was thrown away.",
    updateBadPackage: "The downloaded update isn't laid out as expected, so it was thrown away.",
    updateWrongCertificate: "The downloaded app isn't signed with the same certificate as this one, so it was thrown away.",
    updateInstallFailed: "The update couldn't be installed. This version stays in place.",
    /** Security: the recovery codes file was saved where the person chose. */
    codesSaved: "Recovery codes saved.",
    codesSaveFailed: "Couldn't save the file. Copy the codes instead.",
    /** The call view, where the web's sentences name the browser (ADR-0052): this app does not decode the sender's codec. */
    callUndecodable: "Picture not supported by this app",
    screenUndecodable: "This app can't play this screen's picture on this computer. Watch it from a browser.",
    /** The voice panel, when the app's voice engine could not start (no sound device thread, no address for the instance). */
    voiceCouldNotStartTitle: "Voice couldn't start",
    voiceCouldNotStart: "Mellow couldn't start its sound or find the instance's address. Check your connection, then try again.",
    /** The voice panel, when no sound output could be opened at all. */
    voiceOutputUnavailable: "No sound output found: you can't hear the others until one is plugged in.",
    /** The voice panel, under the push-to-talk hint: whether the key also works while another app is focused (ADR-0053). */
    globalPushToTalkListening: "Works in other apps too.",
    globalPushToTalkListeningKeyTaken: "Works in other apps too, where this key does nothing else during the call.",
    /** The shortcut the system chose, as it describes it ("Ctrl+V"). */
    globalPushToTalkListeningAs: (trigger: string) => `Works in other apps too, with ${trigger}.`,
    globalPushToTalkX11Only: "In other apps, works only while an X11 window is focused: your desktop has no global shortcuts portal.",
    globalPushToTalkModifierWindowOnly: "A modifier key alone works only while Mellow is focused.",
    globalPushToTalkKeyUnavailable: "Works only while Mellow is focused: another app may already use this key.",
    globalPushToTalkRefused: "Works only while Mellow is focused: the system shortcut wasn't allowed.",
    globalPushToTalkNoPortal: "Works only while Mellow is focused: your desktop has no global shortcuts portal.",
    globalPushToTalkPortalFailed: "Works only while Mellow is focused: your desktop's global shortcuts portal ran into an error.",
    /** The portal took the shortcut without a key (Hyprland, or the key removed in the system's settings). */
    globalPushToTalkBoundWithoutKey: "To use it in other apps, choose a key for “Push to talk in Mellow” in your desktop's shortcut settings.",
    /** macOS: the recorded key's character is on no key of the keyboard layout now in use. */
    globalPushToTalkKeyNotOnLayout: "Works only while Mellow is focused: this key isn't on your current keyboard layout.",
    /** The shortcut's name in the system's shortcut settings and its confirmation dialog. */
    globalPushToTalkShortcutName: "Push to talk in Mellow",
    /** User settings, Voice: where the web's sentences name the browser. */
    voiceStandardNoiseSuppression: "Standard",
    voiceStandardNoiseSuppressionDescription: "WebRTC's filter, built into Mellow: lighter, it lets more noise through.",
    voiceAutomaticSensitivityDescription: "Mellow tells your voice from silence.",
    voiceEnhancementDescription:
      "Evens out your voice and gives it presence for a clean, steady sound, like on a stream. It replaces the automatic gain.",
    voicePushToTalkOtherAppsNote: "During a call, it also works in other apps when your system allows it; the voice panel tells you.",
    /** The microphone test found no microphone to open. */
    voiceTestNoMicrophone: "No microphone found. Plug one in, then test again.",
    /** Screen sharing on the desktop (ADR-0054): the app captures itself, so the web's sentences about the browser's picker do not apply. */
    screenPickerLoading: "Looking for your screens and windows…",
    screenPickerEmpty: "No screen or window to share was found.",
    screenPickerScreens: "Screens",
    screenPickerWindows: "Windows",
    /** A display, which macOS does not name, by its place in the list. */
    screenPickerScreenName: (number: number) => `Screen ${number}`,
    /** The picker's card: what pressing it does. */
    screenPickerShareSource: (source: string) => `Share ${source}`,
    /** The picker's foot: chips opening the share's sound choice (owner's mockup, 2026-12-08). */
    screenPickerWithSoundChip: "With sound",
    screenPickerWithoutSoundChip: "Without sound",
    /** Wayland: the desktop's own dialog asks what to share. */
    screenShareWaitingForSystem: "Choose what to share in your desktop's dialog…",
    screenShareStarting: "Starting your screen share…",
    /** The share menu's item that replaces what a running share sends. */
    screenShareSwitchSource: "Share something else",
    screenSharePermissionDenied:
      "Mellow isn't allowed to record your screen. Allow it in System Settings, Privacy & Security, Screen & System Audio Recording, then share again.",
    openSystemSettings: "Open System Settings",
    screenShareUnavailable: "Your system doesn't let Mellow share the screen. On Linux, install your desktop's xdg-desktop-portal, then share again.",
    screenShareSourceGone: "That screen or window is gone. Choose another one.",
    screenShareFailed: "Your screen share couldn't start. Share again, or choose another screen or window.",
    screenShareCaptureFailed: "Your screen share stopped: capturing the screen failed.",
    /** Read out: the shared window closed, or the desktop stopped the capture. */
    screenShareSourceClosed: "Your screen share ended.",
    /** Linux without a VA-API H.264 encoder: the share is sent, only heavier on the processor. */
    screenShareSoftwareEncoding: "Encoded by your processor: no hardware H.264 encoder (VA-API) was found.",
    /** The share options' sound items. */
    screenShareSound: "Share its sound",
    screenShareSoundNextShare: "From your next share",
    screenShareSoundOf: (application: string) => `Sound of ${application}`,
    screenShareSoundOfHint: "Instead of the window's own sound",
    /** Under the live line: what the share sends as sound. */
    screenShareNoSoundOnWayland: "No sound: your desktop doesn't say which app a window belongs to. Choose an app in the share options.",
    screenShareNoSoundOnThisSystem: "No sound: this system can't capture a share's sound.",
    /** The help about the share's sound, from the share options. */
    screenSoundHelpOpen: "About the share's sound",
    screenSoundHelpTitle: "Your share's sound",
    screenSoundHelpScreen:
      "A whole screen sends everything your computer plays, except Mellow's own sounds: the call's voices never come back to the others.",
    screenSoundHelpWindow: "A window sends the sound of its app only.",
    screenSoundHelpWayland:
      "On Wayland, your desktop doesn't say which app a shared window belongs to: choose the app to send in the share options, under Sound.",
    screenSoundHelpMacos: "Sharing sound needs macOS 13 or later.",
    screenSoundHelpOff: "Untick “Share its sound” in the share options to send the picture alone.",
    /** The camera could not start for a reason the system did not name. */
    cameraFailed: "Mellow couldn't start your camera. Turn it on again, or choose another camera in the Voice settings.",
    /** macOS refused the camera to Mellow (Privacy & Security). */
    cameraDeniedMacos: "macOS blocks the camera for Mellow. Allow it in System Settings, under Privacy & Security, then Camera, then turn it on again.",
    /** The Camera portal (Linux) refused the camera. */
    cameraDeniedLinux: "Your system refused the camera to Mellow. Allow it in your privacy settings, then turn it on again.",
    /** Windows' camera privacy setting refused the camera to desktop apps or to Mellow. */
    cameraDeniedWindows: "Windows blocks the camera for Mellow. In Settings, under Privacy & security, then Camera, allow desktop apps to use it, then turn it on again.",
    /** Opens macOS's camera privacy settings. */
    openCameraSettings: "Open System Settings",
    /** Opens Windows' camera privacy settings. */
    openCameraSettingsWindows: "Open Settings",
    /** A file card's download: the app asks where to save the file, then writes it there. */
    attachmentSaving: (fileName: string) => `Saving ${fileName}…`,
    attachmentSaved: (fileName: string) => `${fileName} saved.`,
    attachmentSaveFailed: (fileName: string) => `Couldn't save ${fileName}. Try again, or choose another folder.`,
    /** The media viewer's way to the file outside Mellow: fetched with the session, then handed to the system. */
    openWithDefaultApp: "Open with the default app",
    attachmentOpening: (fileName: string) => `Opening ${fileName}…`,
    attachmentOpenFailed: (fileName: string) => `Couldn't open ${fileName}. Try again, or download it.`,
    /** A YouTube video played in its card (ADR-0063), when it cannot play: why, then a way to YouTube. */
    youTubeRobotCheck: "YouTube wants to check that you're not a robot, so this video can't play here.",
    youTubePrivate: "This video is private.",
    youTubeAgeRestricted: "This video is age-restricted, so it can't play here.",
    youTubeLive: "Live streams can't play here yet.",
    youTubeUnavailable: "This video isn't available here.",
    youTubeCannotPlay: "Couldn't play this video here.",
    youTubeOpenOnYouTube: "Open on YouTube",
    updateWindowTitle: "A new version of Mellow is ready",
    updateWindowNamedTitle: (name: string) => `Mellow ${name} is ready`,
    updateWindowSentence: "Already downloaded and checked. Mellow restarts in a few seconds and reopens where you were.",
    updateWindowSentenceInCall: "It waits for your call to end: a conversation is never cut.",
    updateWindowVersions: (current: string, next: string) => `From Mellow ${current} to ${next}`,
    updateWindowWhatsNew: "What's new",
    updateWindowRestart: "Update and restart",
    updateWindowAfterCall: "After your call",
    updateWindowLater: "Later",
    updateWindowQuitHint: "Otherwise, it installs when you quit Mellow.",
    updateWindowClose: "Close",
    updateWindowInstallingTitle: "Installing…",
    updateWindowInstallingSentence: "Mellow closes and reopens by itself.",
  },
};

export type Catalogue = typeof en;
