# Mellow design document

Status: draft v0.55 (2026-11-05), visual direction proposed in ADR-0022. Owner: design. Applies to the web client and the admin web UI embedded in the server. The notes on the Slint desktop client and the Android client (Jetpack Compose, Material 3 Expressive) describe design intent for the native clients to come: the Slint app was removed (ADR-0036), and the native clients' ADR revises those notes for its toolkit (GPUI is the candidate).

This document is the reference for every visual and interaction decision in Mellow. Developers should be able to build any MVP screen from it without inventing a colour, a size or a sentence. When something is missing, add it here first, then implement it. Every value named here exists in `design/tokens.json`.

## Changelog

- **2026-12-07 — Joined settings tab and pill choice cards, web and desktop (owner's Soft Anime references, variant « Onglet relié »):** wide settings show the open section as a tab joined to the page, with hollowed corners, the accent strip of the channel rows and a label springing aside (6.43). Choice rows become pill cards on a well with a round knob at their end that fills apricot as its dark dot springs in (6.55); the border tokens go, replaced by `choice.background` and `choice.knob-*`. Tab changes (friends, GIF categories, reactions, roles, settings sections) play the navigate sound.
- **2026-12-07 — Interface sounds, web and desktop (owner: « rendre l'application juicy… avec des sound effects », on by default with a switch):** a soft sound answers a press, a switch, a menu or dialog opening and closing, a message sent, a file attached, a key typed, a reaction, a move to another place, an error and a screen share starting or stopping (2.11); a new **Sounds** page turns them off one group at a time, with a key to hear each. The message chime and the caller's waiting tone become melodies from the same pack, clearly louder, and the ringtone plays louder. Files from the "Cute & Cozy UI SFX Pack" (Case Portman Audio), trimmed and levelled. Controls show the press: the web shrinks to `motion.press.scale`, the desktop sinks by `motion.press.offset`. New switch "Sons de l’interface" in User settings, Notifications.
- **2026-11-15 — Checklists redesigned, web and desktop (owner: « je déteste le style, pas bien adaptés, trop petits en colonnes »):** a checklist no longer stacks bordered boxes in a 432 px column. Its card is the poll's well, **600 px at most** (`component.checklist.*`), with the list glyph over a **column of 22 px boxes**; the level under the title is **segmented, one segment per item**, in the lamp (`accent.indicator`, the ticked boxes' colour) with the figure at body size, and "Tout est coché" with a check in `text.positive` once every item is. Rows lose their borders: 44 px at least, a 16 px item that wraps (never truncated), lit with `state.hover` under the pointer (the empty box's edge brightens), an inset focus ring; a ticked item fills its box, dims to `text.muted` and is struck through, with "Chloé · Aujourd'hui à 14:32" under it (the full sentence stays for screen readers, outside the checkbox's name). The check grows into its box with the settle curve. Readers who may not tick see dimmer boxes and "Lecture seule : tu ne peux pas écrire ici." (or "Tu ne peux pas cocher cette liste." when they may write but not read the history) "Modifier la liste" and "Mettre à jour" become quiet buttons (glyph, body text, row hover). On phones (card below 360 px) the card and its rows give their insets back to the text. The progress bar card takes the same frame, level and button (5.4, Checklists and progress bars).
- **2026-11-14 — The media viewer and the video player on the desktop (6.76, 6.77):** a plain click, Enter or Space on a picture of a message (list or search results) opens the **media viewer**, at parity with the web's picture viewer: the opaque room (`color.media.stage`) under the title band (`client_content_bounds`), the picture fitted and never grown past its pixels, the list's preview at once while the full file loads, "Chargement de l’image…" after 340 ms, failures in the opaque notice with "Réessayer"; the band with the file name (middle-truncated), "Ana · Aujourd’hui à 14:32 · 3,4 Mo", "2 / 4" centred between "Image précédente" and "Image suivante" (Left and Right, wrapping), "Télécharger" (the save dialog), "Copier le lien" ("Lien copié" with a check for 2 s), "Ouvrir avec l’application par défaut" and "Fermer", 44 px each, in the dark theme's colours whatever the theme. The desktop departs from the web's "Ouvrir l’original dans un nouvel onglet": the instance's link needs the session, which the system browser does not have (401), so the file is fetched with the session into a folder of Mellow's cache (per profile, emptied after a day and at sign-out, marked as downloaded on macOS and Windows), under its sent name made safe and stripped of every extension, then the extension of its type (PNG, JPEG, GIF, WebP, AVIF, MP4, MOV, WebM only, its first bytes checked again), so a `photo.exe.png` opens as `photo.png` in a viewer; any other type offers only "Télécharger" and handed to the system's default app. Under the caption, "Ouverture de soirée.jpg…" or "Impossible d’ouvrir soirée.jpg. Réessaie, ou télécharge-le." and the save's "Enregistrement de…", "… est enregistré." or its failure, read out politely; "Télécharger" waits while it saves. While the viewer is open the shell's shortcuts (channels, servers, Ctrl+K, Ctrl+F, Ctrl+U, Ctrl+,) wait. A picture larger than the room toggles to its actual size (the clicked point stays under the pointer; from the keyboard its centre is centred); there the wheel, a drag (open and closed hand) and the arrows pan it, Ctrl+wheel down returns to fit and the wheel up at fit zooms in where it points. GPUI draws no scrollbars here. Esc, "Fermer" or a click on the room close it, focus going back to the picture; Tab stays inside. The room fades in and the picture grows from 96 % (`motion.duration.base`, enter curve), at once under reduced motion. The pinned messages panel shows summaries only, as on the web, so nothing opens there. **Videos** (6.77, `messages/video_player.rs`): the controls now lie over the picture's bottom edge on a scrim fading upwards (`component.video-player.controls-scrim-*`, the stage's dusk from 72 % to 0 %), as the web's browser controls: play or pause, the time, the seek bar, mute and volume, and in the viewer "Plein écran"; they show while the video does not play, while the pointer moves over it and while the screen or a control holds keyboard focus, and go 2.5 s after the pointer rests (`motion.delay.player-controls`). Keys as video sites: Space or K, J and L (10 s), Left and Right (5 s) and Up and Down (volume) on the focused screen, M, F. "Agrandir" opens the media viewer on the video, which goes on playing and follows the same previous and next as the pictures (the web's set); F opens it with the window in the system's full screen (`window.toggle_fullscreen()`), Esc leaving full screen first. Full screen is the viewer in a full-screen window rather than a second player, so there is one video surface, one set of controls and one way back. No playback speed (the clip player has no rate control). New tokens `ref.alpha.media-clear`, `motion.delay.player-controls`, `component.video-player.*`; the desktop's own `IconButton` and `RangeField` gain an "on the media stage" form.
- **2026-11-15 — Private calls on the web (ADR-0062, owner's brief: custom ringtones, above all for an incoming call):** a phone in a conversation's header and in the profile modal calls the person or the group (5.6.3). The callee gets the **incoming call card** wherever they are: floating at the top, the caller's face, "t'appelle", Melli rocking in its `incoming-call` state, then **Refuser** (quiet dusk, warming to red under the pointer: declining ends nothing) and **Décrocher** (the apricot primary: the one thing for you, now). The owner's ringtone loops (the Christmas one in December), a soft two-note cue replaces it for someone already in a call, Do not disturb keeps it silent and still. The caller sees the call view with the callee's face and "Ça sonne chez Bruno…" over the generated waiting tone (425 Hz, 1 s on, 4 s off). Answered, it is the voice channels' call view and voice panel, named for the conversation. "Appel en cours · Rejoindre" floats under the header while a call goes on without you; the call's message reads "Appel manqué", "Appel · 12 min" or "Appel en cours". Tokens `component.incoming-call.*`, `component.call-banner.*`, `component.call-message.*`; icons `phone`, `phone-call`, `phone-x`.
- **2026-11-14 — Link cards and the sound player (owner's brief: "a real custom thing for links, above all YouTube", "a nicer audio player"):** previews split into two families (5.4, Link cards). **Pages** keep the ground card but lose the 4 px pill: a 20 px **seal** (the site's initial on the page's `theme-color`, ink chosen for 4.5:1, dusk otherwise) and the site's name head the card, a wide picture becomes a full-bleed hero across its top, the title is `text.heading`, and the whole card is one link that lights like a row under the pointer. **Videos** become **screens**: a `media.stage` card in both themes, the poster full-bleed and fading into a band with the title, the channel and YouTube's own white mark (a link to the video, per YouTube's branding rules, `design/brands/`); the 56 px play key settles from a circle into an apricot squircle under the pointer or the focus; chips say playlist, start and (once the instance sends it) length; Shorts stay 270 × 480. The desktop's coming Mellow player window gets its state on the card: the poster dimmed under an apricot "En lecture dans le lecteur" key. A **sound attachment** is now Mellow's own player in the file card (5.4, Sound player): a 44 px play key (apricot while it plays), the sound's **waveform as the seek bar** (48 bars, flat until the sound first plays, then its real shape, read once and kept in memory), time and size, speed (1×, 1,5×, 2×), mute and volume; Space, arrows, Page keys, Home and End on the waveform. New tokens `component.link-preview.seal-*`, `screen-*`, `play-button-*-lit`, `now-playing-*`, `brand-mark-*` and the `component.audio-player.*` group, 30 contrast pairs; the brand mark `design/brands/youtube-icon.svg`. Open questions 42 list what the instance would need to send (length, channel avatar, favicon, kinds, waveforms).
- **2026-11-14 — Profiles as a modal and a hover card (owner, « plus comme Discord »):** choosing a person no longer turns the side sheet into their profile. A click opens the **profile modal** (5.7.1) over a dimmed, lightly blurred window: a 720 px card whose identity column is the person's profile card (banner, avatar with presence, name and role icon, presence, custom status, actions) beside a details column (About me, links, roles with their icons and colours, "Membre depuis" on Mellow and on the server); phones get it as a bottom sheet. Resting the pointer on a name, or keyboard focus, shows the **hover card** (5.7.2) after 450 ms: avatar, name, status, the first lines of About me, the top three roles, the server join date and "Voir le profil". 5.7.3 says what opens what wherever a name appears. The side sheet's back button, its profile view and its stacked friend and block buttons are gone; Block moves into the modal's More menu; message authors and mention chips open profiles; "Profil" is in the person menu everywhere. New tokens `component.profile-modal.*`, `component.profile-hover-card.*`, `motion.delay.hover-card` and `hover-card-close`; the cost rules (2.8) allow one static backdrop blur, behind this modal.
- **2026-11-14 — Role colours and icons in the member list, web and desktop (5.7):** a member's name takes the colour of their highest coloured role, adjusted with §2.3's rule to 4.5:1 on a hovered row, the least contrasting background, in each theme (the web already coloured them, on the plain sheet, which fell to 3.7:1 on hover; message authors now take the same rule on a hovered message), offline names included; a role group's heading starts with the role's icon, picture or emoji, at the heading's text size ("[icon] Administrateur"), and the desktop shows the role icon after member names and message authors as the web does. New token `component.role-icon.group-size`.
- **2026-11-14 — Desktop window chrome on Linux and Windows:** the system's grey title bar gives way to Mellow's own (4.2, Window chrome): the ground runs to the top edge, a 32 px title band moves the window and holds Minimise, Maximise or Restore and Close (red under the pointer), and a floating Linux window gets `radius.lg` corners, a 1 px outline, a small shadow and resize grips, all dropped on tiled edges and when the system draws its own frame. New tokens `component.window-chrome.*` and `elevation.window`; new icons `square` and `copy-outline` (Bold).
- **2026-11-05, v0.56 — YouTube's volume slider and a remembered volume on the web ([docs/design/web-media-volume.md](docs/design/web-media-volume.md)):** YouTube closes its own volume slider when the pointer moves down to it in a player under 480 × 270, which our 394 × 222 player was; a card holding a 16:9 YouTube or YouTube Music player now widens to `component.link-preview.video-player-width` (480 px) plus the card's own padding, border, pill and gap (518 px), Shorts keep their 270 × 480 frame and nothing is laid over YouTube's controls. The volume and muted state the reader sets are remembered per browser and applied to every new player: attachments' `<video>` and `<audio>`, the picture viewer's video and YouTube's players (spoken to with `postMessage` only, messages taken from `https://www.youtube-nocookie.com` and that player's window; the CSP is unchanged). No new copy or component.
- **2026-11-05 — Unique names and friend codes on the web (ROADMAP item 19, ADR-0048):** an account has one name, so the "@name" line under names is gone everywhere (profile card, user panel, which now shows only a custom status, member and ban lists, composer and people suggestions). Sign-up asks for "Nom" / "Name", sign-in for "Nom ou e-mail" / "Name or email". My account (5.9) drops the Username form; the Name form checks availability as you type and shows the permanent friend code with a Copy button. Friends → Add friend (5.6.1) gains a second form, "Ajouter par code ami" / "Add by friend code", and your own code under it. Search writes a name holding spaces quoted (`from:"Paul Carouge"`). No new token.
- **2026-11-05, v0.55 — Checklists and progress bars on the web (ROADMAP item 18, ADR-0047, [docs/design/web-checklists-and-progress.md](docs/design/web-checklists-and-progress.md)):** "Checklist" and "Progression" / "Progress bar" join the "/" menu after "Sondage" (Phosphor `list-checks` and `gauge`, Fill, no Markdown chip), only where you hold **Créer des checklists et des barres de progression** / **Create checklists and progress bars** (in conversations, whenever you may write). Both cards are the poll card's siblings on `component.poll.*`, no new token: a checklist is its title, a "3/5" level and one 44 px checkbox row per item with "Cochée par Ada, {date}" under ticked ones; a progress bar is its label and a level read as "40 %" out of 100, else "3/5". Writers tick at once (undone only on a refusal nothing newer overtook); the author or a moderator edits items in place ("Modifier la liste") or updates the bar from the card. Levels are `progressbar`s with `aria-valuetext`, their changes said in a polite live region; the fill eases over `motion.duration.slow` (0 under reduced motion).
- **2026-11-05, v0.54 — YouTube and YouTube Music embeds on the web (ADR-0044, slices E1 and E2 of [docs/design/web-provider-embeds.md](docs/design/web-provider-embeds.md)):** link previews split into one frame (`EmbedCard`) and a layout per kind. A YouTube video's poster shows where the link starts ("Commence à 1:30"), a Short's card shrinks to its 9:16 player, a playing video gets "Fermer le lecteur" on the card's first line, and one player plays at a time in the list. A YouTube Music track is a row of its 96 px cover, title and artist with **Écouter**, which opens the visible YouTube player under the row ("Masquer le lecteur" removes it). Offline presses explain why nothing loads; a white `theme-color` gives the dusk pill. New tokens `component.link-preview.start-chip-*`, `cover-*`, `text-min-width`, `action-icon-size`, `close-player-icon`, `player-error-text`, four contrast pairs, and the Phosphor `music-notes` icon.
- **2026-11-05, v0.53 — Web design pass, tokens and spec ([docs/design/web-design-pass-2026-11.md](docs/design/web-design-pass-2026-11.md)):** a full audit of the web client against Dusk found the token discipline sound and the hierarchy, phone fit, a few states and the last Discord tells wanting; this version sets the tokens and the rules the pass's later packages build on. **Code is Source Code Pro**, bundled (variable, upright, OFL 1.1, `design/fonts/SourceCodePro[wght].ttf` with `SourceCodePro-OFL.txt`) and never preloaded, so it downloads only when code shows; Chrome on macOS fell back to Courier. In light, a code block's edge is `border.divider` (`component.message.code-border`): the rail tone it used is the well's own colour there. **Owner decisions, 2026-11-05** (taken by the design pass on the owner's behalf, under ADR-0022's rule against Discord look-alikes): the add-server `+` is neutral, `text.secondary` on the initials circle and `state.selected` with `text.heading` on hover and focus, like a server without artwork (N1); a chosen choice row (6.55) is washed and edged in `border.strong`, its dot alone apricot (S2); switches are **ink switches** (6.5): on, an ink track (`text.heading`) with a sheet-coloured knob holding a check; off, the dusk track (in light the lighter field-outline tone, `border.strong`, so the two states are at least 3:1 apart) with a white knob holding a cross (S3). Green stays for success, presence and the update dot. Disabled and busy filled buttons are to get `button.disabled-background` (`state.selected`) and `disabled-text` (`text.muted`) instead of their fill at half opacity, which made a disabled apricot button a muddy brown that still looked pressable (6.1). New layout tokens for the packages to come: `attachment.video-band-compact-width` (280 px: the video band hides the size below it), `poll.compact-width` (360 px: the results column keeps only the percentage below it), `link-preview.description-lines` (3) and `wikipedia-extract-lines` (6). The composer's focus ring is to follow the input modality (7.2). Rules marked "design pass target" in 5.4, 6.1 and 7.2 describe what a later package of the note ships, not today's client. Eleven contrast pairs join the generator's check. Components follow in their own packages (WP1 to WP8 of the note); only `Switch.svelte` changed here, for the knob's two tokens.
- **2026-11-05, v0.52 — Polls on the web (ROADMAP item 18, ADR-0043):** "Sondage" / "Poll" joins the composer's "/" menu (Phosphor `chart-bar-horizontal`, Fill, no Markdown chip: it is the one command that opens a dialog), only where you hold **Créer des sondages** / **Create polls** (in conversations, whenever you may write). It opens **Créer un sondage** (6.82): the question with a live "28/300" counter, two to ten answers (55 characters, counter from 45; Enter goes to the next answer and adds one after the last; "Ajouter une réponse" and a cross per row past two; "Tu peux encore en ajouter 7."), **Autoriser plusieurs réponses**, and **Durée** (1, 4, 8, 24 heures, 3 jours, 1 or 2 semaines; 24 h by default). A repeated answer (case ignored) or a text too long is said as it is typed; a missing question or answer only on "Envoyer le sondage", with focus on the first field to fix. The poll goes through the outbox with a nonce, so the dialog closes at once and a failure shows on the pending poll with Retry. In the list a poll is a **card of the ground** (6.83, file card's well, 432 px at most): the question in `type.heading-md`, "Choisis une réponse" or "Choisis une ou plusieurs réponses", one 40 px row per answer (44 px under a coarse pointer) on the sheet's tone with a radio circle or checkbox square, and a footer "12 votes · Se termine dans 3 heures" (minutes, hours, then days from 48 h, rounded down; "Terminé"; the date as tooltip) with "Voir les résultats" or "Retirer mon vote". Results stay hidden until you vote, ask, or the poll ends, as on Discord; then each row **fills like a level** from its leading side, dusk for others, apricot for yours (edged in the lamp, as your reactions are), the share growing from nothing in 280 ms (instant under reduced motion), with "2 votes" and "67 %" in a column; a count opens **Votes pour « Pizza »** (6.84), a page of 100 with "Afficher plus". Voting is optimistic: a single choice moves its mark, a multiple one toggles; a refusal puts it back and says why above the composer ("Ce sondage est terminé, les votes ne comptent plus." when it ended meanwhile). Arrows move between a single-choice poll's answers without voting; Space or Enter votes. Once ended, the leading answers are semibold with a crown (`text.heading`, never apricot) and "Réponse gagnante" for screen readers. The author's message menu gains **Terminer le sondage**, confirmed. A poll has no Edit, Forward or Copy text; reply lines, pins, notifications, search slips and dialog previews read "Sondage : {question}". One shared clock ticks once a minute while an open poll is on screen. Role and channel permissions gain "Créer des sondages", described "Poser une question avec des réponses que les autres votent.". New tokens `component.poll.*`, `ref.apricot.bar-light` and seventeen contrast pairs; icon `chart-bar-horizontal` ([docs/design/web-polls.md](docs/design/web-polls.md)).
- **2026-11-05, v0.51 — GIFs from Klipy on the web (ROADMAP item 18, ADR-0042):** when the owner set a Klipy key, the composer gains a **GIF** button (Phosphor `gif`, Fill) before the emoji one, opening the **GIF picker** (6.80) in the emoji picker's shell, 432 × 480 at most (a sheet on phones): "Search KLIPY" in the field (Klipy's required text, in every language), the tabs Favoris (with a star) and Tendances (Favoris first when you have some), then a **contact sheet**: justified rows 96 px high, each tile as wide as its shape makes it, in Klipy's order, Klipy's blurred preview until the small WebP shows, "Powered by KLIPY" at the foot. Search waits 300 ms after typing, drops late answers, and replaces the tabs; the next page loads on scroll ("Plus de GIF" for keyboards). A tile's star (a `media.stage` chip, hollow `media.text`, filled **apricot** once starred) stars optimistically, 200 at most. Picking sends the GIF's medium WebP address as its own message through the outbox and calls Klipy's share trigger. Loading, empty, offline, rate-limited, refused-key and failure states are sentences in the list's place. Ads, if any, keep their place as a neutral "Sponsorisé" tile. A message that is only a Klipy media address shows the **GIF itself** (6.81), always 224 px high (letterboxed when wider than the column), playing as custom emoji do; kept still, its first frame and a "GIF ▶" key. Stars from messages wait: Klipy's addresses hold no slug. New tokens `component.gif.*` and six contrast pairs; icons `gif`, `star`, `star-outline` ([docs/design/web-gif-picker.md](docs/design/web-gif-picker.md)).
- **2026-11-04, v0.50 — The "/" menu and formatting shortcuts on the web (ROADMAP item 18):** `/` at the start of the message or of a line (only spaces before it) opens "Mise en forme et commandes" / "Formatting and commands" above the field, in the `@` and `:` list (6.58's rows, same keys, a click keeps focus in the field), 416 px at most (`component.composer-suggestions.command-list-width`). Sixteen commands, each a glyph, a name, a one-line description in `text.secondary` and, at the row's end, the Markdown it writes in an inline-code chip (`component.message.code-background`, `text.normal`, `type-code`), so the menu teaches Markdown instead of hiding it: Titre 1/2/3, Gras, Italique, Souligné, Barré, Spoiler, Code, Bloc de code, Citation, Liste à puces, Liste numérotée, Lien, `shrug`, `tableflip`. Typing narrows live ("/co" → Code, Bloc de code), case and accents ignored, the reader's names first, then English names and Markdown's words ("/bold" in French, `h1`, `ul`). Choosing removes the "/query": line commands start the line, marks write an empty pair around the caret, the code block opens on an empty line, the link selects "texte"; written through `execCommand("insertText")` so `Ctrl+Z` gives the "/query" back. A `/` after text, inside a word or in an address opens nothing. `Ctrl+B`, `Ctrl+I`, `Ctrl+U` (only on a selection: without one it stays the member list's), `Ctrl+Shift+X` wrap or unwrap the selection. Fifteen Phosphor icons added (formatting glyphs in Bold, see `design/icons/README.md`). Live formatting inside the field comes later ([docs/design/web-slash-menu.md](docs/design/web-slash-menu.md)).
- **2026-11-04, v0.49 — Link previews on the web (ROADMAP item 18, ADR-0041):** under a message's text and files, each link the instance previewed is a **card** of the ground (the file card's `surface.sidebar`, 1 px `border.divider`, `radius.md`, 432 px at most): a 4 px pill on its leading side in the page's own `theme-color` (decoration only, never checked for contrast; without one, `border.quote`'s dusk, never apricot), the site name in `type.body-sm` `text.muted`, the title as the link (`type.body-lg` semibold, `text.link`, a new tab with `rel="noopener noreferrer"`; the host name when the page has no title), the description in `text.normal` cut after three lines. A landscape picture at least 1.6 times as wide as high and 300 px wide shows large under the text; any other is an 80 px thumbnail at the card's trailing top. A link that is itself a picture shows as the picture alone, like an attached one, named "Image de example.org" / "Picture from example.org", and opens the link. A **YouTube** video (watch, `youtu.be`, Shorts, YouTube Music) holds a 16:9 box from the start: its picture with a 56 px play key of the media stage, "Lire la vidéo YouTube : {titre}" / "Play YouTube video: {title}"; a click puts `youtube-nocookie.com`'s player in the same box, playing, and gives it the focus. Nothing comes from YouTube before that click; the server's policy gains `frame-src https://www.youtube-nocookie.com`. Previews appear when the instance sends them, with no skeleton, and hold their size before their pictures load, so a list at the latest message stays there. The text of a message is never hidden, and `<https://…>` links get no card. New tokens `component.link-preview.*`, five contrast pairs and the Phosphor `play` icon ([docs/design/web-link-previews.md](docs/design/web-link-previews.md)).
- **2026-11-04, v0.48 — Long code blocks fold, and "Copier le code" on the web (ROADMAP item 18):** a fenced code block of more than 20 lines shows its first 12, the last two fading into the well (a mask, so it reads the same on both themes and on a highlighted row), above a strip across the block's foot: "Afficher tout (42 lignes)" / "Show all (42 lines)" with a caret, `aria-expanded`; open, it reads "Réduire" / "Collapse". Opening keeps the block's first line where it is (a list that was at the latest message stops following it, and "Tu consultes des messages plus anciens" shows); folding keeps the strip under the pointer. The open state belongs to the block and survives gateway updates; a reload folds it again. Every code block has "Copier le code" / "Copy code" at its trailing top, a 24 px key of the sheet (the action bar's look) shown on hover and focus, always under a coarse pointer at 44 px: it copies the raw text, reads "Copié" with a check for 2 s and announces "Code copié"; a refused clipboard reads "Copie impossible" and announces how to copy by hand. Long lines still scroll inside the block. Only where message bodies render in full (the list and search results); previews never show code. New tokens `component.message.code-copy-*`, `code-control-*`, `code-fold-height`, `code-fade-height`, `code-copied-label-duration` and three contrast pairs ([docs/design/web-long-code-blocks.md](docs/design/web-long-code-blocks.md)).
- **2026-11-04, v0.47 — Role mentions and `@everyone` on the web (ROADMAP item 18, ADR-0040):** `<@&id>` in a message is a **role chip**, `@Modérateurs`: the sheet washed with the role's colour (20 %, flattened, so the chip is opaque and reads the same on a highlighted row), the role's name in that colour moved in OKLCH lightness until it reaches 4.5:1 on the wash, in each theme; hovered, the two swap. A role without colour, and `@everyone` when the instance kept it as a mention, take the amber mention chip of people; an unknown role reads as plain `@rôle-supprimé` / `@deleted-role`; code and a backslash keep the markup literal, and an `@everyone` the author could not use stays plain text. Previews (reply lines, pins, notifications, the delete, pin and forward dialogs) read `@Name`, never the markup. A message **mentions you** when it names you, a role you hold, or `@everyone` in your server, never when you wrote it: one rule (`doesMessageMentionReader`) for the tint and bar, browser notifications and the live red badges. The composer's `@` list, now "Mentions correspondant à @mo", follows the people with `@everyone` (a `users` glyph, "Notifie tout le salon") when you hold "Mentionner @everyone et tous les rôles" in the channel, then the roles you may mention (mentionable ones, or all of them with that permission), each with its colour dot and "Rôle"; not in conversations. Choosing a role writes `@Name`, which becomes `<@&id>` on send and when an edit is saved, like `:name:`. The role editor's Display tab gains "Autoriser tout le monde à @mentionner ce rôle", explained by "Les membres qui ont « Mentionner @everyone et tous les rôles » peuvent le mentionner quand même."; the permission is renamed to say it covers every role, and the moderation log reads the change. No new token ([docs/design/web-role-mentions.md](docs/design/web-role-mentions.md)).
- **2026-11-03, v0.46 — Forwarding messages on the web (ROADMAP item 18, ADR-0039):** "Transférer" in the message menu after "Répondre" and in the hover bar after Reply (Phosphor `arrow-bend-up-right`, Fill), on every sent message, read-only channels included. It opens **Transférer le message**: a search over the places you may post in (conversations first, then each server's text channels with their server as second line; case, accents and a leading `#` or `@` ignored), up to 5 checked ("Tu peux encore en choisir 3."), rows that keep their order while the dialog is open, a preview of the forward as it will arrive, "Ajouter un message (facultatif)" sent after it in each place, and "Transférer". Each place is sent on its own with nonces kept for retries; success closes the dialog and the chat's status line says "Message transféré dans #annonces et Bob."; refusals keep their places picked with the reason on the row and in the alert. In the list a forward is the copied words and files held by the quote bar, "Transféré" with the arrow above, and "#général · Hier à 14:32" under them, a button that opens the original as a search result does (the date alone when the channel is unknown). A forward never takes the mention tint and has no Edit. No new token. Details: [docs/design/web-forward-messages.md](docs/design/web-forward-messages.md).
- **2026-11-03, v0.45 — Videos in the picture viewer (ROADMAP item 18):** a video's band in the list gains "Agrandir" (`corners-out`), which pauses the list's player and opens the picture viewer (6.76) on that video, going on from the same second and playing (videos reached with the arrows wait for play, nothing else autoplays); the viewer's set is the message's pictures and playable videos, in message order. A video fills the room (grown past its pixels, unlike pictures), with native controls and no actual-size toggle; Left and Right seek when the video has the focus. "Chargement de la vidéo…" and "Impossible de lire cette vidéo ici…" (no "Réessayer") are its states. The arrows' names became "Précédent" and "Suivant" and the position "2 sur 4". No new token. Details: [docs/design/web-inline-media.md](docs/design/web-inline-media.md).
- **2026-11-03, v0.44 — Videos and sounds played inline on the web (ROADMAP item 18, ADR-0038):** a video attachment (MP4, MOV, WebM, as the instance sniffs them) is a **small screen of the media stage** in the list: the picture letterboxed on `color.media.stage` in a box of the image previews' size (16:9 within 400 × 300, or the stored size when the instance sends one), the browser's own controls, and a band under it, never over it: the name as the download link, the size and a download icon. A sound (MP3, AAC, M4A, Ogg, WAV, FLAC) keeps its **file card**, now with Phosphor's `file-audio` glyph, and the browser's audio player under the name row. Nothing loads until someone presses play (`preload="none"`: each range request decrypts the whole file on the instance), nothing autoplays, and starting one pauses the one playing before. A file this browser cannot play becomes its download card with "Impossible de lire ce fichier ici. Télécharge-le pour l’ouvrir dans une autre application.", the focus moving to its name link; no automatic retry. Pending uploads and files sent before ADR-0038 stay download cards. New tokens `component.attachment.video-*` and `playback-note-text`; icon `file-audio`. Details: [docs/design/web-inline-media.md](docs/design/web-inline-media.md).
- **2026-11-03, v0.43 — Picture viewer on the web (ROADMAP item 18):** a plain click or Enter on a picture in a message, in the list or in the search results, opens the **picture viewer** (6.76) instead of a new tab (modified clicks keep the link's own behaviour). A native modal `<dialog>` over the whole app: an opaque dark room (`color.media.stage`, the same in both themes, so the picture keeps its colours and every caption has a checked background), the picture fitted inside and never upscaled past its own pixels, and a band under it in the call view's grammar: the file name and "Ana · Aujourd’hui à 14:32 · 3,4 Mo", then "2 / 4" between "Image précédente" and "Image suivante" (Left and Right, wrapping), then "Télécharger", "Copier le lien" ("Lien copié" with a check for 2 s), "Ouvrir l’original dans un nouvel onglet" and "Fermer", 44 px whatever the pointer; on phones the caption wraps above the controls. The list's preview shows at once while the full file loads; "Chargement de l’image…" only after 340 ms, failures in an opaque notice with "Réessayer". A picture larger than the room is a "Taille réelle" toggle: actual size with native scrolling, the clicked point kept under the pointer. Esc, "Fermer" or a click on the room close it and focus returns to the picture. Opens with the plain enter curve, no overshoot; instant under reduced motion. No swipe. New `color.media.text-secondary`, `control-hover` and `focus` (the dark theme's sky in both themes), `component.picture-viewer.*`, icons `caret-left` and `arrow-square-out`. Design: [docs/design/web-picture-viewer.md](docs/design/web-picture-viewer.md).
- **2026-11-03, v0.42 — `@` suggestions in the composer (ROADMAP item 18):** `@` at the start or after a space opens "Personnes correspondant à @pa" above the field, in the `:na` suggestions' list (6.58's rows): an avatar (`component.composer-suggestions.avatar-size`, 24 px), the shown name, then `@username` in `text.secondary`. A lone `@` lists everyone; typing narrows live among the open server's members, or the conversation's people, without the writer: a name starting with the query first, then a word of the display name, then a name holding it, ties by shown name, ten at most; case and accents ignored, as in message search. Same keys as emoji (Up, Down, Enter or Tab, Esc); choosing writes `@username` and a space, since a username always mentions. Web: the list became `ComposerSuggestions.svelte`, rules in `mentions.ts`.
- **2026-11-03, v0.41 — Cameras on the web (ROADMAP stage 16.5, ADR-0035):** the voice panel's video row starts with a camera split button: an icon half (`video-camera`, "Allumer la caméra" / "Éteindre la caméra", on the apricot chip wash while on, `aria-busy` while the browser asks) and a caret, **Options de la caméra** ("Caméra par défaut" and each camera, remembered and switched live). Turning the camera on opens the **call view** (6.74) in the conversation sheet's place, the chat kept underneath: the chat header's grammar (the channel, "Grille" and "Intervenant" toggles, "Revenir à la discussion", Esc), the stream view's dark stage, and a band of call controls as tall as the header (microphone, camera, share, disconnect, 44 px). One 16:9 tile per person (6.75), pictures first then the others in join order, nine at most and the rest as avatars under them; the **grid** (default) picks the column count that makes the largest tiles, the **speaker view** puts the picked person or the last speaker large over a strip of up to eight; tile sizes ask the instance for ADR-0035's layers. A tile shows the picture (a camera cropped, a screen letterboxed with its "EN DIRECT" chip, your own camera mirrored) or the avatar, a name chip with a crossed microphone, and Dusk's lamp as a 2 px apricot ring inside its edge; it is a toggle "Mettre Ana en avant" (a screen's opens the stream view). A paused picture shows the avatar and "Connexion trop lente"; your camera starting says "Allumage de ta caméra…". Every camera problem is one dismissible panel line. Under a voice channel, a `video-camera` mark for people with a camera, a button "Voir la caméra de Ana" in your call; your connected channel's row opens the call view. Settings, Voix gains **Vidéo**: the camera select and a mirrored preview on the stage, started by "Tester la caméra". New tokens `color.media.tile`, `label-background`, `speaking`, `ref.alpha.media-label`, `component.call-view.*`, contrast pairs on the stage; Phosphor `video-camera`, `video-camera-slash`, `squares-four`, `user-focus` (Fill). Details: [docs/design/web-cameras.md](docs/design/web-cameras.md).
- **2026-11-03, v0.40 — Watching a stream, and its sound (ADR-0037):** the owner could not get any sound into a share on Linux: browsers' pickers only offer a tab's sound (Chromium on Linux and macOS), a tab's or the entire screen's (Chromium on Windows and ChromeOS), or none (Firefox, Safari). The share's quality menu becomes **Options du partage**, two radio groups: Qualité, then Son ("Écran partagé", the picker's own sound, by default; then the audio inputs, monitors and stereo mixes first with "Tout ce que joue l'ordinateur", the others with "Reste audible même micro coupé", never the voice's own microphone), remembered on the device and switched live. Under "EN DIRECT Tu partages ton écran", a line says what the share sends: "Son : écran partagé", "Son : Monitor of …" or "Sans son"; a share that starts without sound gets one quiet notice with the advice for this browser and "Choisir une source sonore", and on Linux "Partager le son d'une application", a dialog with the two `pactl` commands (copyable) for one app's sound. The stream view gains a band under the stage, as tall as the header: the stream's own mute and volume (0 to 200 %, per sharer, apart from their voice, as on Discord), and "Avec son" or "Sans son": none without a sound slot for the sharer after 5 s of shown picture, "Avec son" once the received level (one look every 500 ms) confirms it. The stage also says when the instance pauses the picture for a slow connection ("Ta connexion est trop lente pour cette image.") and, after 10 s without a picture, that it is not coming and what to do. New tokens `component.stream-view.sound-bar-*`, `control-size`, `volume-width`, `sound-status-text`, `slow-connect-delay`, `component.screen-sound-help.*`, `motion.delay.stream-slow`; no new icon. Details: [docs/design/web-stream-watching.md](docs/design/web-stream-watching.md).
- **2026-11-02, v0.39 — Screen sharing on the web (ADR-0037):** the voice panel (5.3) gains a second row, a split button: "Partager l'écran" (opens the browser's picker) and its quality ("1080p" and a caret, a radio menu of 720p, 1080p and 1440p at 30 images per second, applied live). While you share, the share half reads "Arrêter le partage" on the apricot chip wash and a line says "EN DIRECT Tu partages ton écran"; why a share failed or stopped is one dismissible line in the panel (a cancelled picker without a warning sign). Under a voice channel, people sharing get an "EN DIRECT" chip (the mention chip's apricot wash, never Discord's red): in your call it is a button, "Regarder l'écran de Ana"; your own and other channels' are shown only. The watched screen takes the conversation sheet's place, the chat kept underneath: the chat header's grammar (avatar, "Écran de Ana", the chip, Plein écran, Arrêter de regarder) over a dark stage (`color.media.*`, dark in both themes) where the picture is letterboxed; "Connexion à l'écran…" with the streamer's avatar until the first frame, and "Ana a arrêté de partager son écran." for 3 s before it closes by itself. Esc closes it, focus goes back to the chip. New tokens `color.media.*`, `component.live-badge.*`, `component.stream-view.*`, `component.voice-panel.share-*`, `motion.delay.stream-ended`; Phosphor `monitor-arrow-up`, `corners-out`, `corners-in` (Fill). Details: [docs/design/web-screen-sharing.md](docs/design/web-screen-sharing.md).
- **2026-11-02, v0.38 — Web only for now (ADR-0036):** the Slint desktop app is removed and native clients come back after the web client. Its Slint-specific notes stay as intent for the next native client. Icons now live in `design/icons` and fonts in `design/fonts`; `cargo xtask tokens` writes the web stylesheet, the favicon and the web app icons only.
- **2026-11-02, v0.37 — Resizable columns on the web (ROADMAP item 17):** in the wide layout the reader drags the gap after the navigator to widen the channel list (240 to 360 px), and the gap before a docked side sheet to widen the members (240 to 320 px) or the search results (400 to 560 px, each remembered apart), as on Discord (4.5). Each gap holds a handle, a focusable window splitter: nothing shows at rest but the resize cursor; a 2 px line along the cards' straight edges shows on hover (`border.strong`), in apricot while dragged ("you, now", as the channel drag line) and in the focus colour on keyboard focus. Arrows move the edge 16 px, Home and End go to the narrowest and widest, a double-click puts the default back, Esc cancels a drag. Widths are remembered on this device and fitted to the window: the conversation keeps its 480 px, the side sheet gives way first, then the channel list, and the breakpoints (816, 1064, 1224 px) stay where even the narrowest columns stop fitting, so the drawers take over exactly as before. New tokens `component.column-resize.*` and `component.search.panel-width-max`, contrast pair `border.strong` on `surface.rail`.
- **2026-11-02, v0.36 — Framing the avatar and the banner on the web (ROADMAP item 17):** "Change avatar" and "Change banner" open the crop dialog of 6.54 once a picture is chosen, instead of sending it as is. The dialog keeps each one's shape: "Cadre ton avatar" frames a **circle** (avatars only ever show round; the instance keeps the square around it, 256 px), "Cadre ta bannière" the profile card's **5:2 band** (stored at 960 × 384). Same stage, drag, wheel, pinch, arrow keys, + / −, zoom slider and "Recentrer" as icons; it opens on the largest centred part, which is what the instance keeps without a crop. Under the stage, the avatar at 80 px (profile) and 40 px (beside messages), or the banner in the profile card itself, the avatar ring covering its lower left. The file is sent untouched with `crop_x`, `crop_y` and `crop_size` (avatar) or `crop_width` (banner), so animated GIFs stay animated and photos are compressed once, by the instance. The dialog becomes `PictureCropDialog` and its maths `picture-crop.ts`, working on any aspect ratio. See [docs/design/web-crop-avatar-and-banner.md](docs/design/web-crop-avatar-and-banner.md).
- **2026-11-02, v0.35 — Roles displayed separately on the web (ROADMAP item 17):** the role editor's Display tab gains the switch "Afficher les membres à part" under the colour, and the members side sheet lists online members under the highest role displayed separately that they hold, highest role first, before "En ligne" and "Hors ligne" (5.7). The moderation log reads the change. No new token.
- **2026-11-02, v0.34 — Animated pictures setting on the web (ROADMAP item 17):** User settings gain "Accessibilité" (App settings, first, before Voix) with one choice, "Images animées", as two 6.55 choice rows: **Animer au survol** (the default and the old behaviour: avatars and server icons play while pointed at or focused; custom emoji, banners, profile cards and Melli play all the time) and **Toujours animer** (all of them play all the time). The in-app choice wins over the system's reduced motion for pictures and Melli only: with "Toujours animer" they play even when the system asks to reduce motion, which is what fixes pictures that never moved on Windows with "Animation effects" off or on desktops with animations reduced; with "Animer au survol", reduced motion keeps every picture and Melli still, hovered or not, as before. UI motion (sheets, menus, scrolling, transitions) keeps following the system alone. While the system asks to reduce motion the page says so in one line under the choice. Kept per browser (`mellow.picture-animation`). See [docs/design/web-animation-setting.md](docs/design/web-animation-setting.md).
- **2026-11-01, v0.33 — Soundboard and join sounds on the web (ROADMAP stage 16.4, ADR-0032):** the voice panel gains a soundboard button (`speaker-high`) beside Disconnect, opening a popover above it (a bottom sheet on narrow windows): the connected server's sounds as a three-column grid of tiles (emoji or speaker glyph and name, on `surface.field`), a click plays one for the whole channel, arrows move, and each tile's menu offers "Écouter pour moi" and "Définir comme son d'arrivée" / "Retirer le son d'arrivée". Without `USE_SOUNDBOARD` or `SPEAK` in the channel, deafened, or not connected yet, every tile dims and one sentence says why; after a sound, an apricot bar drains through the 2 s cooldown (still under reduced motion). Sounds and join sounds play on each client at output volume × the new "Volume du soundboard" (Voix settings, 0 to 100 %, default 70 %), never deafened or from someone muted for you; the player's row shows the sound's emoji for its length. A join sound replaces the arrival chime, which comes back whenever the sound cannot play. Server settings gain Soundboard after Emoji (`MANAGE_EXPRESSIONS`, bit 17 renamed "Gérer les expressions"): rows with preview, edit, delete and an "n / 48" count; "Ajouter un son" decodes any audio file in the browser, trims it on a waveform (kept part lit apricot, Start and End sliders as the keyboard path, at most 5.2 s), sets its volume, name and emoji, and uploads the instance's mono 48 kHz WAV. Roles and channel overwrites gain "Utiliser le soundboard"; the moderation log reads sound changes. No new token: existing `emoji-picker`, `voice-meter` and `custom-emoji` tokens are reused. Details: [docs/design/web-soundboard.md](docs/design/web-soundboard.md).
- **2026-11-01, v0.32 — Voice processing on the web (ADR-0031):** Settings, Voix gains "Traitement de la voix" just above the microphone test. "Suppression du bruit" becomes three 6.55 choice rows: Avancée (RNNoise in the page, the default; the browser's own suppression is then off), Navigateur, Désactivée; where RNNoise cannot run or fails to start, the browser's filter takes over and one `warning-circle` line says why. "Voix améliorée" (off by default) runs a high-pass, a three-band equaliser, a compressor and a limiter on the microphone before it is sent, turning the browser's automatic gain off: a segmented "Style" choice (Naturel, Streamer, Chaleureux, Clair) fills three sliders, Graves, Médiums and Aigus from −12 to +12 dB with a tick at 0 dB; moving one shows "Personnalisé". "S'écouter" under the meter plays what others would hear, warned to use headphones, off when the page closes. Everything applies live during a call (no renegotiation) and stays in this browser. New tokens: `component.voice-enhancement.*`. Details: [docs/design/web-voice-enhancement.md](docs/design/web-voice-enhancement.md).
- **2026-11-01, v0.31 — Voice comfort on the web (ROADMAP stage 16.3):** User settings gain "Voix" (App settings, before Notifications), Discord's Voice settings in Mellow's order and words: microphone and output devices (named only once the microphone is allowed, with "Autoriser le micro"; where the browser cannot choose an output, Safari, a sentence says so; a remembered device that is unplugged shows as "Appareil débranché" with the default used meanwhile), microphone and output volume 0 to 200 %, input mode (Activité vocale or Appuyer pour parler, 6.55 choice rows), the push-to-talk key as a key cap with "Choisir une touche" / "Effacer la touche" and no default, release delay 0 to 2000 ms (200 by default), optional press sounds, automatic or manual sensitivity, a microphone test and noise suppression. The level meter is the page's one signature (6.67): with a manual threshold, the level past the mark lights apricot like the speaking ring, because that part is what others hear. Voice participants become buttons that open the person menu with "Volume de l'utilisateur" (0 to 200 %) and "Rendre muet pour moi"; someone muted for you shows `speaker-x` in `text.danger`. The voice panel says the push-to-talk key, that none is set, or that a remembered device is unplugged. New tokens: `component.voice-meter.*`, `component.slider.*`, `component.key-chip.*`, `component.settings.voice-column-min-width`, `voice-participant.local-mute-icon` / `background-hover`, `voice-panel.hint-text`. Details: [docs/design/web-voice-comfort.md](docs/design/web-voice-comfort.md).
- **2026-10-31, v0.30 — Voice channels on the web (ROADMAP stage 16.2, ADR-0030):** voice channels sit among the text channels with a speaker (Phosphor `speaker-high`, Fill; a lock without `CONNECT`); a click joins, never opens a chat, and asks for the microphone only then. The people connected are listed under their channel in join order (20 px avatar, name, `microphone-slash` or `speaker-slash` after it), and whoever speaks gets an apricot ring cut from the navigator with a brightened name: Dusk's lamp on "happening now", never Discord's green (`component.voice-participant.*`). A channel with a user limit shows "2/5". While connected, a voice panel takes the connection dock's slot above the user card (4.2; `component.voice-panel.*`): signal bars by round trip (good up to 100 ms, fair up to 250 ms, poor above, never colour alone; the milliseconds as tooltip and read out), "Voix connectée", "Connexion…" or "Reconnexion…", the channel and server as a link to the server, and Disconnect (`phone-disconnect`, warming to danger). Joined without a microphone, it says why and how to fix it, and the microphone shows muted. Problems (refused, no answer, sound unable to reach the instance, connection lost, voice moved to another tab, unsupported browser) replace it with a title, a sentence and Try again when waiting may help. The microphone and headset toggles ship (5.3): they work before joining, are stored in the browser, and `Ctrl+Shift+M` / `Ctrl+Shift+D` toggle them anywhere. Soft Web Audio cues for joining, leaving, others coming and going, and the toggles. Create channel gains Voice channel with a user limit ("Illimitée", 1 to 25, native select); channel settings show Name and User limit for a voice channel; the channel menu starts with Join or Leave; channel and role permissions gain "Voice channels": Connect and Speak (text channels no longer list them, nor voice channels the message permissions). Details: [docs/design/web-voice-channels.md](docs/design/web-voice-channels.md).
- **2026-10-31, v0.29 — Message search on the web (ROADMAP item 15, ADR-0029):** the chat header gains a message search field, where Discord has it (5.12), beside "Go to… Ctrl K", which the owner chose to keep (5.10): the open server's channels, or your conversations at Home (the Friends space has it too). `Ctrl+K` stays the quick switcher, also offered as "Go to a channel, server or person · Ctrl K" at the end of the empty field's suggestions; `Ctrl+F` (`Cmd+F`) focuses search. Where the header lacks room, "Go to…" becomes a compass button (Phosphor `compass`, Fill) and search a magnifier, so two magnifiers never sit side by side. The field (6.61, 208 px at rest, 288 px focused or filled) suggests the filters in an empty field, a filter from its first letters, then its values: people for `from:` and `mentions:`, channels or conversations for `in:`, link, file, image or pinned for `has:`, today, yesterday, a week or a month ago for `before:`, `after:` and `during:`. Typing searches after a short pause (never mid filter value), one request at a time. Results (6.62) dock as a 400 px side sheet from 1 224 px, open over the chat below with their own field, full window on phones: the count as title ("1,000+ results"), Relevance or Newest (only when words are searched), removable filter chips, "Narrow to a channel" and "Narrow to a person" facets, then the results as slips of the conversation sheet on the side sheet's ground, labelled by channel where it changes, rendered like messages (formatting, custom emoji, pictures and files) with the **matched words in an amber wash** and semibold (6.63, new `color.match.background`: amber, because apricot means "you" and "now"); blocked authors fold as in the channel; the next 25 load as the end comes into view, up to 1 000. Opening a result opens its channel, loads older pages until the message is there (1 000 messages back at most, else it says how to reach it), and lights the message with the match wash (`component.message.highlight-background` now uses it; `motion.delay.jump-highlight` holds it still under reduced motion). Calm states for loading, nothing found, too long, searching too often and failures. On phones the header shows the compass (switcher) and the magnifier (search). New tokens `ref.amber.match-*`, `color.match.background`, `component.search.*`, `component.quick-switcher.trigger-collapse-width`, `motion.delay.jump-highlight`, contrast pairs for the match wash and the result slips. Details in [docs/design/web-message-search.md](docs/design/web-message-search.md). (Desktop since 2026-11-15: "Go to…" left the chat header; `Ctrl+K` and "More options" keep the switcher, the web keeps its trigger for now.)
- **2026-10-30, v0.28 — Notifications on the web (ROADMAP item 14):** browser notifications for mentions and conversations while Mellow is in the background, one per channel (replaced and counted, silent: the chime is Mellow's own), with the author and a plain-text preview (spoilers hidden) or only "New message from Ana" when previews are off; nothing for your own messages, blocked authors or in Do not disturb. Permission is asked only from a gesture: a one-time bar at the top of the window (`component.notice-bar.invite-*`: the mention wash with its leading bar, bell icon, "Turn on notifications", close "Not now") and the switch in User settings → Notifications (5.9), which also holds previews and the sound, a soft two-note chime made with Web Audio. Servers, channels and conversations gain "Mute…" / "Unmute" and "Notification settings…" in their menus, opening one dialog (6.60): mute for 15 minutes, 1, 8 or 24 hours or until turned back on, and "Notify me about" all messages, only mentions or nothing (a server defaults to only mentions, a conversation to all, a channel to its server). Muted rows take `text.channel-muted` and a 16 px bell-slash (`component.channel-row.muted-*`), lose their unread pill, and keep mention badges in channels (5.3). The tab reads "(3) Mellow" and the favicon gets a red dot while mentions or conversations wait. Melli (2.10) gains the one-shot **chime** on each alert (`component.melli.chime-duration`) and a **do-not-disturb** state; `notification` no longer hops in a loop and now also shows for unread mentions. Choices are kept per user in the browser for now. Design note: [docs/design/web-notifications.md](docs/design/web-notifications.md).
- **2026-10-30, v0.27 — Custom emoji on the web (ROADMAP item 13, ADR-0028):** server settings gain Emoji (5.8, `MANAGE_EMOJIS`): "Upload emoji" takes several pictures at once and adds them one after another, named after their files; still and animated emoji are listed apart, each kind with its count ("12 / 50", "· Full" in `text.danger` once full), each row a picture on a `surface.field` tile, its name as an in-place field (Enter or leaving saves, Esc puts it back) and Delete behind a confirmation. Messages show `<:name:id>` as a 22 px picture with `:name:` as its text alternative, or the text `:name:` when the reader is not in its server; a message of 1 to 30 emoji shows them at 48 px (jumbo), Unicode emoji included; animated ones hold their still frame under reduced motion. The composer gets an emoji button and `Ctrl+E`, and `:` plus two characters opens suggestions above it (the open server's emoji, then built-in ones; arrows, Enter or Tab, Esc); choosing writes `:name:`, which becomes the markup on send. The picker (6.52) gains the open server's section after Recently used. Reaction chips and the Reactions dialog show the picture; a deleted emoji's reaction keeps a dashed outline, "a deleted emoji". Other servers' emoji are not offered anywhere, nor custom emoji in conversations. New tokens `component.custom-emoji.*`. Details in [docs/design/web-custom-emoji.md](docs/design/web-custom-emoji.md).
- **2026-10-30, v0.26 — Interface polish on the web (ROADMAP item 12):** the chat header's "Go to… Ctrl K" becomes a search field in today's style and colours (5.10): a leading magnifier, the words in the placeholder tone, the shortcut at its end, a resting width of `component.quick-switcher.trigger-width` (208 px) that gives way to the topic; the switcher's own field gets the same magnifier at its type size, and phones get a magnifier button in the header (its buttons lose their gaps under a coarse pointer so the channel name keeps room). Search uses Phosphor's Bold magnifier, an open lens (2.9). The switcher ignores accents. Permission badges (6.42, 6.6): "Sensitive" becomes a tag (a shield on `color.danger.wash`, `component.permission-badge.*`); role chips take an 18 % wash of their own role colour and the Owner chip a crown (5.8); a chosen Deny or Allow takes the danger or positive wash. The emoji picker (6.52) gets a bar of category icons that follows the list, keyboard moves that keep the column across categories with Page Up and Page Down between them, and 28 px emoji in 44 px cells under a coarse pointer. New tokens `color.danger.wash`, `color.positive.wash` and their flattened `ref` tints, `component.permission-badge.*`, `component.quick-switcher.trigger-*` and `input-*`, `component.emoji-picker.category-*` and `emoji-size-coarse`, the server settings' `chip-role-tint`, `chip-owner-icon` and `chip-icon-size`, the channel override's selected Deny and Allow colours (the unused override icon colours are gone); contrast pairs for `text.danger` and `text.heading` on `danger.wash` and `text.positive` on `positive.wash`. Phosphor `crown`, `shield-warning`, `paw-print`, `bowl-food`, `soccer-ball`, `airplane-tilt`, `lightbulb`, `heart` and `flag` (Fill). Details in [docs/design/web-interface-polish.md](docs/design/web-interface-polish.md).
- **2026-10-30, v0.25 — Better invites on the web (ROADMAP item 11):** invite codes read like `AE8C-78A9-K2QF` (three groups of four symbols of Crockford's base 32; joining ignores case, spaces and dashes, and reads O as 0, I and L as 1). "Invite people" (5.3) shows the code as the dialog's one strong moment: Figtree extrabold at `type.invite-code` (28/36 px, tracked out) in a sunken well (`surface.field`), the dashes stepped back to `text.muted` so the groups read as three words, on one line even at 320 px (the size shrinks to the well, never breaks), spelled out for screen readers ("A E 8 C, 7 8 A 9, K 2 Q F"); a full-width "Copy code" under it, then one sentence saying what the invite allows ("This invite expires in 7 days and has no use limit."). A new invite starts with Discord's default: 7 days, no use limit. "Change expiry and uses" (a disclosure) opens Discord's presets in two native selects (6.57), applied only by "Create a new code", so browsing them creates nothing; the previous code keeps working until it expires, and the dialog says so. Server settings → Invites (5.8) asks for the same limits in a "Create an invite" dialog and reads each row as "23 / 100 uses · Expires in 3 days" ("Never expires"), the exact date in the tooltip. "Join a server" shows `AE8C-78A9-K2QF` as the field's example, in monospace, and says capitals and dashes are optional. New tokens `type.invite-code`, `component.invite.*`, and the contrast pair `text.heading` on `surface.field`. Details in [docs/design/web-better-invites.md](docs/design/web-better-invites.md).
- **2026-10-28, v0.24 — Channels, categories and server creation on the web (ROADMAP item 10):** channel and category names are kept as typed (capitals and spaces, 1–100 characters), with no naming hint or `new-channel` placeholder anywhere. "Create channel" chooses Text channel or Category as radio rows (6.55), with an optional topic for a text channel; the server menu gains "Create category" (5.3). Managers (`MANAGE_CHANNELS`) reorder channels and categories by dragging a row or a category header (a mouse after `component.channel-drag.start-distance`, a finger after the long-press hold): the row lifts into the floating layer, a 2 px apricot line with a ring at its leading end says where it lands ("you, now"), a header washed in `state.selected` takes it into that category; Esc cancels, the list scrolls near its edges. The keyboard and single-pointer path (WCAG 2.2 2.5.7) is in the menus: Move up, Move down and "Move to category…" on a channel, Move up and Move down on a category, which now has its own menu (Rename category, the moves, Copy category ID, Delete category). The new order shows at once and gives way to the instance's when its echo arrives, or comes back with a one-line alert above the list. "Delete channel" (menu and the end of channel settings) asks for the name typed; "Delete category" only confirms, since its channels stay. "Create a server" (5.2) picks and crops an icon, offers starter templates in the interface's language (Friends, Community, Study group, Gaming, Blank, each a list of categories and channels) and shows a live preview, the navigator card in miniature (6.56). A channel in a category hidden from the reader is listed with the uncategorised ones. New tokens `component.choice.*`, `component.channel-drag.*`, `component.server-preview.*`, `component.dialog.width-wide` and `size.dialog.medium-width` (680 px), contrast pairs for `accent.indicator` on `state.selected` and `state.hover` and `text.secondary` on `surface.popover`. Details in [docs/design/web-channels-and-server-creation.md](docs/design/web-channels-and-server-creation.md).
- **2026-10-28, v0.23 — Context menus on the web (ROADMAP item 9):** a right-click, a long press (touch) or Shift+F10 and the Menu key on the focused item open Mellow's own menu instead of the browser's, on a message, a message's author, a member row, a friend row, a channel row, a conversation or group row and a server icon in the strip (6.33). Each menu holds only actions the web client already has, each only when the reader may use it: a message's menu is the same from More (Add reaction; Reply, Edit message, Copy text, Pin or Unpin, Reactions; Remove all reactions, Delete message), a person's is Profile (member list), Message, the friend request of the moment or Unblock, Copy user ID, then Remove friend and Block; a channel's is Edit channel and Copy channel ID; a group's Rename group, Copy channel ID and Leave group; a server icon's Invite people, Server settings, Copy server ID and Leave server, for that server without opening it. The browser's menu stays inside text fields, on links (file cards too), on selected text and with Shift held. Opened at the pointer the menu turns back towards the window and lifts in when it opens above; opened by a pointer it focuses itself rather than its first item; a long press opens it when the finger lifts after `motion.delay.long-press` (500 ms) within `component.context-menu.long-press-move-tolerance` (10 px), so scrolling and selecting win. Actions that wait (requests, Unblock, Copy ID) keep the menu open, dimmed, until they end: the result is read out, a refusal stays at the menu's foot. Type-ahead on the first letter in every menu. The server header, status, friend and message menus now share one component, `ContextMenu`. New tokens `motion.delay.long-press`, `component.context-menu.long-press-move-tolerance` and `component.context-menu.viewport-margin`. Details in [docs/design/web-context-menus.md](docs/design/web-context-menus.md).
- **2026-10-27, v0.22 — The web client on every screen size, and installable as an app:** every web screen was checked from 320 to 1920 px wide, in phone landscape and with text at 200 %; the breakpoints of 4.2 stay as they are. The page now runs under notches, the installed app's status bar and the home indicator (`viewport-fit=cover`), and whatever fills the window keeps its content clear of them with the safe-area insets: the shell, the navigator drawer, the full-window members sheets (server and group), the settings (user, server, channel; their wide sheets in landscape too) and the bottom sheets (emoji picker, pins). The soft keyboard shrinks the layout (`interactive-widget=resizes-content`), so the composer stays above it. In the drawer the channel list gives up width on the narrowest phones instead of being cut (4.5). Menus opened from a message or a friend open above their button when the window has no room below (6.33). Every Friends tab, the Friends row, conversation rows, the Add reaction chip and the people picker's chips reach 44 px under a coarse pointer (7.4). The chat header's title truncates further rather than pushing the last header button off a narrow sheet, and the Friends tabs wrap beside the title instead of scrolling sideways. File cards cut long names in the middle at any width, keeping the extension; the unread and jump bars wrap their sentence on the narrowest phones instead of cutting it; the quick switcher keeps the channel name when the server's name is long. The web client is installable from Chrome, Edge and Android Chrome: a manifest and its icons (192 and 512 px, a full-bleed maskable icon, an Apple touch icon) and the `theme-color` of each scheme are generated from the tokens by `cargo xtask tokens` (2.10, 4.5); there is no service worker. Details in [docs/design/web-responsive-and-installable.md](docs/design/web-responsive-and-installable.md).
- **2026-10-27, v0.21 — Group conversations and "New message" on the web (ADR-0026):** a `+` beside "Direct messages" at Home opens the **people picker** (5.6.2): your friends with a search that ignores case and accents, the ones picked as chips inside the field (Backspace takes the last back, Enter picks the first match), "You can add 9 more friends.", and native checkboxes in `accent.indicator` (apricot is "you": your choice). One friend gives "Message" (opens or finds your conversation), several "Create group" with an optional "Group name" whose placeholder is the names it will otherwise show. A group's picture is two of its people leaning on each other, the front face cut out of the surface (`component.group-avatar.*`, 6.8); its row and chat header show its name, or "Ana, Bob and 2 others", and the member count instead of presence. The chat header adds "Add friends to the group" and the member toggle (`Ctrl+U`); the side sheet of a group lists its actions as the server menu words them (Add friends in apricot, Rename group, Leave group in red) above everyone in it, you included, the owner said in words ("Owner"), and for the owner a Remove button per person. Leave and Remove use the destructive dialog of 8; Leave says who owns the group next, or that it goes with its last person. Leaving or being removed returns to Friends and is read out. A group stays open with someone you blocked in it: their messages fold as in servers. Groups appear in the quick switcher; a person there leads to their own conversation, never a group. New tokens `component.group-avatar.*` and `component.people-picker.*`, contrast pairs for `accent.indicator` on `surface.popover`, `text.accent` on `surface.navigator`, `text.muted` and `text.heading` on `state.hover`, `text.on-neutral` on `neutral.fill`. Details in [docs/design/web-group-conversations.md](docs/design/web-group-conversations.md).
- **2026-10-26, v0.20 — Friends and blocking on the web (ADR-0025):** Home opens on the **Friends space** when no conversation is open, as Discord's Home does (5.6.1). A Friends row tops the conversations with a red badge counting the requests received. The space sits in the sheet: the title, then tabs Online, All, Pending (with the same red badge), Blocked and Add friend, the last being the screen's one apricot fill until it is open. Friend rows carry round actions (Message, More with Remove friend and Block); Pending rows Accept or Ignore, or Cancel for requests sent; Blocked rows Unblock. Remove friend and Block confirm in the destructive dialog of 8; Block says the other person is never told. Add friend is one username field with Send friend request inside it, answering under it in words; a missing account, yourself and a block read the same ("Hm, that didn't work. Check the username and try again."). Melli keeps the empty tabs company (sleeping when no friend is around). In chats, each run of messages by someone you blocked folds into one row "2 blocked messages · Show" (5.4); a reply to them reads "Blocked message" and they are never read out. The member profile gains Add friend, Accept friend request, Block and Unblock (5.7). New tokens `component.friends.*`, `component.message.blocked-*`, contrast pairs for the positive and danger icons on `surface.input`, `text.accent` on `surface.chat` and `text.secondary` and `text.heading` on `state.hover-message`; Phosphor `chat-circle`, `prohibit` and `user-minus` (Fill). Details in [docs/design/web-friends.md](docs/design/web-friends.md).
- **2026-10-26, v0.19 — Presence statuses and the user card's status menu on the web:** the four status shapes of 2.3 are drawn as true cut-outs on a 20-unit grid (6.9: a dot online, a crescent idle, a disc with a rounded bar for do not disturb, a ring offline and invisible), on every avatar that shows presence: member rows, conversation rows and the user card. Member rows show the custom status as their second line and say it in their accessible name (5.7). The user card's avatar and name become one button that opens the status menu above the card (5.3): the four statuses with their shape, a one-line hint for Do not disturb and Invisible and a check on yours; Set or Edit custom status, which opens a one-field dialog (a characters-left hint counted as the instance counts, Save status, Cancel, Clear status); and Copy user ID, confirmed on the card's own second line. New tokens `component.status.size-menu` (12 px), `component.user-panel.status-text-hover` and `component.context-menu.item-hint-text-focus` (`text.secondary`: muted text is 4.36:1 on the hover wash in light), and contrast pairs for the status colours on `surface.floating` and `surface.sidebar-footer`. Details in [docs/design/web-presence-and-status-menu.md](docs/design/web-presence-and-status-menu.md).
- **2026-10-22, v0.18 — Channel settings and icons on the web:** channel settings (5.8) open from a gear on the channel row (shown on hover, focus and on the selected row) and in the chat header, in the server settings' sheet: Overview (icon, name, topic) and Permissions (the overwrite list, `@everyone` always in it, and a Deny / Inherit / Allow control per channel permission, 6.6, `component.channel-settings.*`). The control follows Discord's order (Deny on the leading side, Allow on the trailing side) and marks Inherit with a dash (`minus`, Phosphor Bold) since Phosphor 2.1.1 has no plain slash. Server and channel icons (6.54, `component.icon-picker.*`): a square crop dialog opening on the centred square, with drag, wheel, pinch, arrow keys and a zoom slider, and the result at its real size in the strip or a channel row; the picture is sent as chosen, so animated GIFs stay animated. Server icons replace the initials in the strip (still, animated on hover and focus, never under reduced motion, 5.2); channel icons are rounded squares (`component.channel-row.image-radius`: circles are people) in place of `#` in the row and the chat header, the lock of a read-only channel moving after its name (5.3).
- **2026-10-22, v0.17 — Reactions and pins on the web:** reaction chips under messages (`component.reaction.*`: yours take the apricot wash and edge, since apricot is "you"), three quick reactions and Add reaction in the hover bar, an emoji picker (6.52, `component.emoji-picker.*`), a More menu with Pin/Unpin, Reactions and Remove all reactions (5.4), a pin beside pinned messages, and the pinned messages panel under the chat header's pin button (6.53, `component.pins.*`). Section 9's question 9 is settled for reactions, the picker and pins.
- **2026-10-22, v0.16 — Dusk after the owner's first review (ADR-0022, proposed):** the layout no longer copies Discord's: a **navigator** card holds the server strip, the channel list and the user card; the member list becomes a **side sheet** opened on demand (`Ctrl+U`), docked when the window is wide; the chat header gets an "Aller à… Ctrl K" button (4.2, 5.3, 5.7, 5.10). The user card and the composer's base row share `size.dock.height` (56 px) and `size.dock.margin`, so their edges line up; the typing indicator moves above the composer (4.2, 5.5). The user card gets microphone and headset toggles, hidden until voice ships (5.3). The app icon and favicon put Melli on a dusk gradient tile with an apricot glow (`color.mascot.tile-*`, 2.10). French becomes a first-class language: tutoiement, French typography, French counterparts for the copy of sections 7 and 8, and a localisation plan in ADR-0022. The dark ground deepens (`ref.dusk.160`) and `color.surface.navigator` is added.
- **2026-10-22, v0.15 — Dusk, Mellow's own visual language (proposed, [ADR-0022](docs/adr/0022-give-mellow-its-own-visual-language-on-a-familiar-layout.md)):** the layout, behaviour and shortcuts stay Discord's; the look becomes Mellow's own. Principles rewritten (1): familiar where it matters; one ground, one sheet, one lamp; motion answers. Plum-tinted dusk neutrals (`ref.dusk`, named by OKLCH lightness) replace Discord's greys (`ref.grey` removed): rail, sidebar and member list share one ground, the conversation is a lit sheet inset from the window edges (2.2, 2.3, 4.2). Apricot means "you" or "now" only: the selected-server pill (`component.rail.pill-color-selected`, `color.accent.indicator`), the unread divider and an apricot "New" pill; hovered servers and focused menu items use the neutral selected tone. Sentence-case labels at 13 px instead of uppercase, tighter display type, 24 px message lines (2.4). Concentric radius scale 4/8/12/16/24 with `radius.xl` (2.6). Motion rewritten as state transitions with a key transitions table, `motion.duration.settle`, `motion.easing.settle` and Android springs (2.8). Member groups show their count as a separate number instead of "Moderators — 2" (5.7). The user panel becomes a card floating on the ground (5.3); the sign-in card gives Melli room (5.1). Token values change in place, so both clients compile and show the new colours, radii and type at once; the structural changes are phase 2 (ADR-0022).
- **2026-10-21, v0.14 — Melli without its tile, and on the desktop:** the owner wants the character alone, with no cream tile behind it (2.10). The cloud gets an ink outline (`color.mascot.outline`) so it stays whole on light surfaces and docks; marks drawn around it use `color.mascot.mark` (peach on dark, ink on light, at least 3:1 on the rail) and switch to ink on apricot; the ground shadow is themed. Home has no fill at rest and turns apricot on hover, focus and selection (5.2). The favicon and the app icons are the character alone on a transparent background. `color.mascot.tile` and `component.rail.home-background-rest` are gone. The desktop client shows Melli, animated, in its Home button with the same states, and gets a window icon and app icons for macOS and Linux generated from the tokens (2.10).
- **2026-10-21, v0.13 — Melli, the Mellow logo and mascot:** the owner's round cloud becomes the logo and the mascot "Melli" (2.10): named SVG parts, eight states (idle, connecting, connection lost, notification, incoming call, in call, update available, sleeping), each with a still pose for reduced motion. The web Home button shows Melli on its peach tile (apricot on hover, focus and selection) and maps connection and unread direct messages to states (5.2); the favicon is the still idle Melli, generated from the tokens by `cargo xtask tokens`. `ref.melli.*`, `color.mascot.*`, `component.melli.*` and `component.rail.home-background-rest` tokens; contrast pairs for `color.mascot.ink`. A development-only gallery shows every state (`npm run dev`, then `/dev/melli.html`).
- **2026-10-21, v0.12 — avatars and banners on the web (ADR-0021):** avatars show the user's picture wherever they appear, with the initial on the accent fill while it loads, when there is none or when it fails (6.8); animated pictures show their still first frame and play while the row holding them is hovered or focused, always in the profile card, never under reduced motion. The profile popout shows the banner picture in a 120 px strip (5.7). User settings gain "Profile" (5.9): avatar and banner editors beside a live preview of the profile card. `component.profile-popover.banner-image-height` token.
- **2026-10-21, v0.11 — file attachments (ADR-0020):** the web client attaches files (5.5): attach button, drag and drop with an apricot "Drop to attach to #general" overlay, paste; each file uploads at once into a tray inside the composer box (thumbnail or file icon, middle-truncated name, "Uploading…" then the size, or the error in `text.danger` with a red outline), up to 10 per message, Send waits for running uploads. Messages show images inline and other files as download cards (5.4); the desktop client lists "name · size" rows until it handles files. `component.attachment.*`, `component.drop-overlay.*` and `component.composer.attach-button-size` / `tray-*` tokens; `text.link` and `text.accent` on `surface.sidebar` contrast pairs; Phosphor `file`, `file-arrow-up` and `download-simple` (Fill).
- **2026-10-21, v0.10 — My account on desktop and web:** user settings open on "My account" (5.9): Discord's account card with display name, username and email, Edit buttons opening forms in place (one at a time), and a password section with "Change password"; Esc closes the open form before the screen; the web client gets the full-screen user settings (gear in the user panel, "Sign out" moved into the settings navigation, a list page then a section page on phones) and an About page with the source code link; `component.settings.account-*`, `error-text` and `notice-text` tokens, a `text.normal` on `surface.sidebar` contrast pair; Phosphor `check` and `gear-six` on the web.
- **2026-10-21, v0.9 — web client (ADR-0019):** the browser client is a port of the desktop shell (4.5): the same panes, tokens, copy and dialogs, laid out by the 4.2 breakpoints, with the rail and sidebar in a drawer and the member list as an overlay in narrow windows; 44 px targets under a coarse pointer and a send button on phones; native `<dialog>` for dialogs and drawers, the popover API for the server menu and the profile popover; `component.profile-popover.*`, `component.user-panel.button-icon-size` and `component.composer.reply-bar-icon-size` tokens; Phosphor `list`, `at` (Bold) and `paper-plane-right` (Fill) icons.
- **2026-10-21, v0.8 — one-to-one direct messages on desktop:** Home lists conversations in the sidebar (5.6), the rail's Home item carries the unread pill, clicking a member opens a reduced profile popout with "Message" (5.7), and conversations use `@name` in the chat header, hero, composer and errors (5.4, 5.5); `component.conversation-row.*` and `component.profile-popover.*` tokens, Phosphor `at` icon (Bold).
- **2026-10-21, v0.7 — server membership dialogs on desktop:** the rail's `+` opens "Create a server" / "Join a server" (one dialog, two pages switched by a link, as on Discord); the server menu gets "Invite people" (accent text), "Create channel" and "Leave server" (danger, separated), each shown only when allowed (5.3); invite, create-channel and leave-server dialogs (8); a shared `ModalDialog` frame for 6.35 (title, optional sentence, inline error with icon, Cancel plus one action, focus trapped, Esc and scrim close except while busy); `TextField` leading icon (`#`) and copy-only variant (6.3); `color.text.accent`, `component.context-menu.accent-text` and `separator-height`, `component.dialog.subtitle-*`, `error-*`, `mode-link-*`, `copied-label-duration` and `motion.delay.copied-label` tokens; Phosphor `user-plus` and `sign-out` (Fill) icons.
- **2026-10-20, v0.6 — user settings and app updates on desktop:** the user panel's settings button opens the user settings screen (5.3, 5.9) instead of a one-item menu; "Sign out" moves into the settings navigation; About shows the app version and drives the self-update, with a green dot on the settings button while an update waits; Primary and disabled variants of the desktop `Button` (6.1); `component.settings.*`, `component.user-panel.update-badge*` and `component.button.disabled-opacity` tokens; Phosphor `x` (Bold) icon for the close button.
- **2026-10-20, v0.5 — channel permissions on desktop:** read-only channel rows (5.3), Delete and Reply follow the user's permissions in the hover action bar (5.4), and the read-only composer (5.5); `component.composer.locked-text` token.
- **2026-10-19, v0.4 — message actions on desktop:** edit, delete and reply presentation (5.4, 5.5); `component.dialog.*`, `component.message.editor-*`, `component.composer.reply-bar-*` and `color.neutral.fill-hover` tokens.
- **2026-10-19, v0.3 — font and icons chosen by the user:** Figtree (bundled, OFL) replaces Noto Sans as the UI and message font, Noto Sans stays as the fallback for other scripts; the icon set is Phosphor (MIT), Fill weight, recoloured from tokens. Sections 2.4 and 2.9 are authoritative where older text below still says Noto Sans.
- **2026-10-19, v0.2 — direction changed: faithful Discord interface, Mellow brand.** The user asked for an interface that is "really like Discord" and chose a faithful clone with Mellow's own brand ([ADR-0012](docs/adr/0012-clone-discord-interface-with-own-brand.md)). The previous direction (warm graphite surfaces, two planes, Atkinson Hyperlegible and Fraunces, square server icons, apricot mention badges, a calmer layout) is superseded. Mellow now copies Discord's layout, pane dimensions, density, interaction patterns, keyboard shortcuts and layered cool-grey dark theme, and keeps its own accent (apricot), logo, open-licence font (Noto Sans) and accessibility guarantees. The Slint spike results of [ADR-0010](docs/adr/0010-desktop-ui-with-slint.md) (inline-only rich text, selection within one message only) are reflected in the message list and copy patterns (sections 5.4 and 7.3).
- **2026-10-19, v0.1 — first draft** (warm, "anti-Discord" identity).

Contents:

1. [Design principles](#1-design-principles)
2. [Visual identity](#2-visual-identity)
3. [Token architecture](#3-token-architecture)
4. [Layout and information architecture](#4-layout-and-information-architecture)
5. [Key screens and states](#5-key-screens-and-states)
6. [Components inventory](#6-components-inventory)
7. [Accessibility](#7-accessibility)
8. [UX copy: voice and tone](#8-ux-copy-voice-and-tone)
9. [Open questions and items to validate](#9-open-questions-and-items-to-validate)
10. [Defaults we rejected](#10-defaults-we-rejected)

Vocabulary used in this document and in the UI:

| Term in the UI | Term in code | Meaning |
|---|---|---|
| Instance | `instance` | One Mellow installation, reachable at a domain such as `chat.example.org`. Accounts live on an instance. |
| Server | `guild` | A community inside an instance, with channels, roles and members. We keep the word users already know from Discord. |
| Channel | `channel` | A text channel inside a server, optionally inside a category. |
| Conversation | `dm` / `group_dm` | A direct message with one person (1:1) or a small group. The tab and list are called "Messages", as on Discord. |

---

## 1. Design principles

A design or a pull request that breaks a principle needs an explicit justification in its description. Since v0.15 the principles follow [ADR-0022](docs/adr/0022-give-mellow-its-own-visual-language-on-a-familiar-layout.md) (accepted 2026-10-22): Discord's concepts and shortcuts, Mellow's own layout (the Navigator) and visual language, called **Dusk**.

### 1.1 Familiar where it matters

Someone who uses Discord every day must be able to use Mellow without learning anything: the same panes in the same order, the same right-click menus, the same shortcuts, the same message grouping, the same unread and mention conventions. What may differ is how it looks and moves: colour, type, shape, density and motion. When in doubt about *where* something is or *what* it does, do what Discord does; when in doubt about *how it looks*, follow this document.

- Test: servers, channels, conversations, members and the user panel are where a Discord user looks for them (servers and channels on the leading side, the user panel bottom-leading, members on the trailing side), and every shortcut in section 7.2 works.
- Test: a Discord user, given five tasks (switch server, find an unread channel, reply to a message, mark a channel as read, open a member's profile), completes them without help on the first try.

### 1.2 One ground, a few cards, one lamp

The interface is a quiet room: a dusk ground with a few cards on it. The navigator (servers, channels, you) and the side sheet (members, profiles) sit one step above the ground; the conversation is the lit sheet, the brightest card (white in the light theme). Regions are separated by tone and space, not by lines and shadows. Apricot is the lamp: it means **"you" or "now"** and nothing else (the primary action, Home, the selected server, the unread divider, mentions, jump bars). Everything else is dusk neutrals.

- Test: a screen shows at most one apricot fill besides Home and mentions; no border separates two cards; no decorative shadow sits on a resting surface.
- Test: no token, asset or screenshot uses Discord's blurple (`#5865F2`) or any accent with a hue between 215° and 255° in OKLCH; no Discord logo, wordmark, mascot or gg sans/Whitney font file is in the repository.

### 1.3 Motion answers

Every animation answers something: a pointer, a key, a message arriving, a state changing. It shows what changed and where it went, ends within 340 ms, and never loops, except Melli (2.10) and the typing indicator while someone types. Nothing animates while the app is idle.

- Test: each animation in the product is listed in the key transitions table (2.8) with its trigger, duration and reduced-motion variant.
- Test: with the window visible and nobody typing, the desktop client draws no frame except Melli's.

### 1.4 Accessible always

Every text/background pair meets WCAG 2.2 AA, every non-text indicator meets 3:1, information is never carried by colour alone, everything reachable by pointer is reachable by keyboard and screen reader, and every animation has a reduced-motion variant.

- Test: the token generator checks every pair declared in `design/tokens.json` (`$extensions.org.mellow.contrast-pairs`) in both themes and fails the build below the threshold.
- Test: every hover action also exists in the context menu (`Shift+F10` or the Menu key), as a keyboard shortcut on the focused item, and as an accessibility action.

### 1.5 Say what is happening

Self-hosting means several places, connections that drop and servers that are sometimes down. Mellow always tells you which instance you are talking on, whether you are connected, and whether your message was delivered. Pending, failed and queued messages are labelled in words.

- Test: every screen in section 5 defines loading, empty, error, offline and reconnecting states; no state is a lone spinner or a blank area.
- Test: when the user is signed in to more than one instance, the composer placeholder and every conversation header name the instance.

### 1.6 Honest about platform limits

When the toolkit cannot reproduce a behaviour, Mellow offers an explicit equivalent instead of a broken imitation. Slint cannot select text across messages, so every message has "Copy text" and a per-message "Select text" mode (section 5.4).

- Test: each known gap is listed in section 9 with its replacement pattern, and the replacement is reachable by mouse, keyboard and screen reader.

---

## 2. Visual identity

### 2.1 Personality: Dusk

Mellow is named for the mellow hour: the light is low and warm, the day's noise has gone, and people talk. Melli is a cloud at that hour, lit by a low apricot sun against a plum-grey sky. The interface borrows that light: dusk neutrals for the room, one lit sheet for the conversation, apricot only where something is for you or happening now.

Three words guide every decision: **calm, warm, alive**.

- **Calm**: a few cards on one ground, no lines between them, sentence-case labels, generous line height. The conversation is the brightest thing on screen.
- **Warm**: apricot is the only saturated warm hue, and the neutrals lean plum rather than blue, so a screenshot of Mellow is never mistaken for Discord.
- **Alive**: things respond. Rows warm up under the pointer, dialogs land with a small settle, your own message joins the list, Melli reacts to the connection and to what arrives for you. Nothing moves on its own.

The signature is Melli and the sheet. Each screen spends its boldness in one place (Melli on sign-in and empty states, the sheet in the shell); everything around stays quiet.

### 2.2 Palette

The reference palette (`ref.*` in `design/tokens.json`) has seven families. Components never use them directly; they use the semantic tokens in 2.3.

| Family | Role | Anchors |
|---|---|---|
| Dusk | Plum-tinted neutrals for surfaces and text (OKLCH hue 322, chroma 0.004–0.024). Steps are named by OKLCH lightness × 1000, so `ref.dusk.235` is lightness 0.235 | `#150F16` (dark ground) to `#FBF9FC` (light message hover); full list in `ref.dusk` |
| Apricot | The lamp: primary actions, Home, the selected-server pill, the unread divider, mentions, jump bars | `#F2A46E` (dark fill), `#E8894B` (light fill), `#A84F1A` (light indicator), `#2B1608` (text on apricot) |
| Sky | Links and the keyboard focus ring | `#33B8FF` (dark), `#005FCC` (light) |
| Green | Online presence, positive text, add-server button | `#23A55A`, `#2DC770` (dark text), `#1A7F45` (light) |
| Amber | Idle presence, warning notices | `#F0B232`, `#A06E00` (light idle) |
| Red | Danger, do-not-disturb, mention badges | `#DA373C` (fills and badges), `#FA777C` (dark text), `#C4262B` (light text), `#F45A5E` (dark presence) |
| Melli | The mascot's own colours (2.10) | `#FFFAF3` (cloud), `#3F332D` (ink), `#F4E2D2` (peach marks) |

**Why plum-tinted neutrals.** Discord's greys sit at hue 268 with almost no chroma, a cool blue-grey. Mellow's sit at hue 322, a plum dusk, with just enough chroma to read as warm-violet rather than neutral. Apricot (hue 55) sits opposite on the wheel, so the accent glows against them the way a low sun does against an evening sky. Two other families were tried and rejected (ADR-0022): warm charcoal, which with a peach accent looks like several current AI and productivity products, and navy, which is too close to Discord's family.

**Why apricot keeps its role.** It is Mellow's brand from the first draft, the complement of blurple (the largest possible hue distance from Discord), and dark ink on apricot reaches 8.44:1. It never appears on a presence indicator. Apricot and amber are neighbours, so neither carries meaning alone: idle always has its crescent shape, warnings always have an icon and a sentence, and the mention highlight always has its leading bar.

### 2.3 Semantic colour tokens

Dark is the default theme. Light is offered and follows the system setting when the user picks "Match system". Values below are the resolved hex values; the token file stores them as aliases of `ref.*`.

#### Surfaces

Four levels: the **ground** (the window behind everything), the **cards** on it (the navigator and the side sheet), the **sheet** (the conversation, settings content, the user card), and **floating** layers (popovers, dialogs, menus), each a step lighter in dark; in light the cards and the sheet are white and floating layers get a shadow.

| Token | Dark | Light | Used for |
|---|---|---|---|
| `color.surface.rail` | `#110B11` | `#F5F1F6` | Ground: the window behind the cards; the server rail in a classic layout |
| `color.surface.sidebar` | `#110B11` | `#F5F1F6` | Ground: settings navigation, reply bar, file cards |
| `color.surface.navigator` | `#1B151C` | `#FFFFFF` | The navigator card and the side sheet |
| `color.surface.sidebar-footer` | `#221B23` | `#FFFFFF` | The user card and connection dock inside the navigator |
| `color.surface.chat` | `#221B23` | `#FFFFFF` | The sheet: message pane, chat header, settings content, rail icons without artwork |
| `color.surface.input` | `#312A32` | `#F5F1F6` | Composer, search fields |
| `color.surface.field` | `#1A141A` | `#F8F4F8` | Form text fields (always with `border.strong`) |
| `color.surface.popover` | `#2B242C` | `#FFFFFF` | Profile modal (identity column) and hover card, autocomplete, quick switcher, dialogs |
| `color.surface.floating` | `#2E272F` | `#FFFFFF` | Context menus, tooltips |
| `color.surface.code` | `#1A141A` | `#F8F4F8` | Code blocks and inline code |
| `color.border.divider` | `#3C353E` | `#E3DDE4` | Decorative dividers inside a surface, hover bar and menu outlines |
| `color.border.strong` | `#8C828D` | `#8C828D` | Form field and checkbox outlines (3:1) |
| `color.border.quote` | `#554C56` | `#CBC5CC` | Quote bar and reply spine (decorative) |
| `color.scrim` | `#080409` at 72 % | `#1B131C` at 55 % | Behind dialogs and drawers |

#### Interaction states

Solid tone steps, not translucent layers, so every state can be contrast-checked. On the ground, a hovered row lifts to the sheet's tone: the pointer "lights" it.

| Token | Dark | Light | Used for |
|---|---|---|---|
| `color.state.hover` | `#221B23` | `#ECE6ED` | Hover on channel, member, conversation and settings rows; icon button hover |
| `color.state.selected` | `#362E37` | `#DFD8DF` | Selected channel, conversation or settings page; pressed rows; hovered server without artwork; focused menu item |
| `color.state.hover-message` | `#282129` | `#FBF9FC` | Hover on a message row |

Selection is never conveyed by the background alone: selected rows also switch to `text.heading`, and the rail uses the pill.

#### Text

| Token | Dark | Light | Used for |
|---|---|---|---|
| `color.text.heading` | `#F8F4F8` | `#221B23` | Headers, author names without role colour, unread and selected channels |
| `color.text.normal` | `#D6D0D7` | `#392F3A` | Message text, menu items, hovered channels |
| `color.text.secondary` | `#C5BEC6` | `#594E5B` | Member names without role colour, interactive icons |
| `color.text.muted` | `#A99FAA` | `#695F6B` | Read channels, timestamps, group labels, placeholders, activity lines, chat header topic |
| `color.text.channel-muted` | `#988E9A` | `#726874` | Channels the user muted |
| `color.text.disabled` | `#635A64` | `#A99FAA` | Disabled controls only (exempt, always paired with a reason) |
| `color.text.link` | `#33B8FF` | `#005FCC` | Links |
| `color.text.danger` | `#FA777C` | `#C4262B` | Error text, danger menu items, "Not sent" |
| `color.text.positive` | `#2DC770` | `#1A7F45` | Success text such as "Available" |
| `color.text.accent` | `#F2A46E` | `#A84F1A` | Apricot text: "Invite people", file glyphs |
| `color.text.on-accent` | `#2B1608` | `#2B1608` | Text and icons on apricot |
| `color.text.on-danger`, `color.text.on-neutral` | `#FFFFFF` | `#FFFFFF` | Text on red, dusk and green fills; the knob of a switch that is off |

Dark normal text stays below pure white (11.1:1 on the sheet) to avoid halation on dark surfaces; headings take the brightest step.

#### Accent, fills and mention

| Token | Dark | Light | Used for |
|---|---|---|---|
| `color.accent.fill` | `#F2A46E` | `#E8894B` | Primary buttons, Home when hovered or selected, jump bars, the "New" pill, mention chip hover, drop overlay |
| `color.accent.fill-hover` | `#E8925A` | `#E07B39` | Accent fill on hover |
| `color.accent.fill-pressed` | `#D47F47` | `#CC6A2C` | Accent fill when pressed |
| `color.accent.indicator` | `#F2A46E` | `#A84F1A` | Apricot marks that must reach 3:1 on any surface: the selected-server pill, the unread divider, the mention bar |
| `color.neutral.fill` / `-hover` | `#554C56` / `#635A64` | `#695F6B` / `#594E5B` | Secondary buttons |
| `color.danger.fill` / `-hover` | `#DA373C` / `#A12829` | same | Destructive buttons, mention badges, danger menu item hover |
| `color.positive.fill` | `#23A55A` | `#1A7F45` | Success notice, the update dot (not the add-server key or switches since v0.53) |
| `color.danger.wash` | `#44252C` | `#FBEBEC` | Quiet danger ground under `text.danger`: the Sensitive permission tag, a chosen Deny |
| `color.positive.wash` | `#22312C` | `#EDF8F2` | Quiet positive ground under `text.positive`: a chosen Allow |
| `color.warning.fill` / `on-fill` | `#F0B232` / `#1A141A` | same | Warning notice bar |
| `color.mention.background` | `#37292A` | `#FDF4EF` | Message that mentions you (apricot at 10 % on the dark sheet, 9 % on white, flattened) |
| `color.mention.bar` | `#F2A46E` | `#A84F1A` | 2 px leading bar on a mentioning message (`accent.indicator`) |
| `color.mention.chip-background` | `#60443A` | `#FAE7DB` | `@user`, `@role`, `#channel` chips in messages |
| `color.mention.chip-text` | `#FFE4D1` | `#7A3A0E` | Chip text |
| `color.unread.line` | `#F2A46E` | `#A84F1A` | Unread divider rule (`accent.indicator`) |
| `color.unread.pill` | `#F8F4F8` | `#221B23` | Rail and channel-list unread and hover pills |
| `color.focus` | `#33B8FF` | `#005FCC` | Keyboard focus ring, 2 px wide with a 2 px gap |

The unread divider is apricot, not Discord's red: new messages are "now", and red stays for danger and for the mention count, the one red convention people rely on. The focus ring is sky blue, not apricot, so that "focused" and "selected" or "primary" are never confused.

#### Presence

Status colours keep the conventions users already read, with shapes.

| Token | Dark | Light | Shape (never colour alone) |
|---|---|---|---|
| `color.status.online` | `#23A55A` | `#1A7F45` | Filled circle |
| `color.status.idle` | `#F0B232` | `#A06E00` | Crescent moon |
| `color.status.dnd` | `#F45A5E` | `#DA373C` | Circle with a horizontal bar cut out |
| `color.status.offline` | `#988E9A` | `#726874` | Hollow ring |

The indicator sits in a 3 px cut-out ring of the surface it is drawn on (including hover and selected row colours), so it separates from the avatar image. The inner shapes are holes, not drawn in a second colour, so the same ring shows through them: on a 20-unit grid, the crescent is the disc minus a 7.5-radius circle centred at (5, 5); the bar is 15 × 5 with round ends, centred; the ring keeps a 5-radius hole. Invisible is drawn as offline, the way others see it; only the words differ ("Invisible" on your own card). Mobile ("on phone") presence is out of scope for the MVP.

#### Verified contrast ratios (WCAG 2.2 AA)

Ratios are computed with the WCAG 2.x relative-luminance formula by `cargo xtask tokens`, which fails below the minimum. Body text needs 4.5:1; non-text indicators need 3:1.

| Pair | Dark | Light | Minimum |
|---|---|---|---|
| `text.heading` on `surface.chat` | 15.44 | 16.81 | 4.5 |
| `text.heading` on `surface.sidebar` | 17.86 | 15.05 | 4.5 |
| `text.heading` on `state.selected` | 12.03 | 12.03 | 4.5 |
| `text.heading` on `surface.sidebar-footer` | 15.44 | 16.81 | 4.5 |
| `text.heading` on `surface.popover` | 13.86 | 16.81 | 4.5 |
| `text.normal` on `surface.chat` | 11.10 | 12.79 | 4.5 |
| `text.normal` on `surface.sidebar` | 12.84 | 11.45 | 4.5 |
| `text.normal` on `state.hover-message` | 10.35 | 12.22 | 4.5 |
| `text.normal` on `mention.background` | 9.16 | 11.79 | 4.5 |
| `text.normal` on `state.hover` | 11.10 | 10.42 | 4.5 |
| `text.normal` on `surface.input` | 9.19 | 11.45 | 4.5 |
| `text.normal` on `surface.floating` | 9.58 | 12.79 | 4.5 |
| `text.normal` on `surface.popover` | 9.96 | 12.79 | 4.5 |
| `text.normal` on `surface.code` | 11.96 | 11.75 | 4.5 |
| `text.normal` on `surface.field` | 11.96 | 11.75 | 4.5 |
| `text.secondary` on `surface.chat` | 9.25 | 7.88 | 4.5 |
| `text.secondary` on `surface.sidebar` | 10.70 | 7.05 | 4.5 |
| `text.secondary` on `surface.sidebar-footer` | 9.25 | 7.88 | 4.5 |
| `text.secondary` on `surface.input` | 7.66 | 7.05 | 4.5 |
| `text.muted` on `surface.chat` | 6.59 | 6.09 | 4.5 |
| `text.muted` on `surface.sidebar` | 7.62 | 5.45 | 4.5 |
| `text.muted` on `surface.sidebar-footer` | 6.59 | 6.09 | 4.5 |
| `text.muted` on `surface.input` | 5.46 | 5.45 | 4.5 |
| `text.muted` on `surface.popover` | 5.91 | 6.09 | 4.5 |
| `text.muted` on `surface.floating` | 5.68 | 6.09 | 4.5 |
| `text.muted` on `surface.field` | 7.10 | 5.59 | 4.5 |
| `text.muted` on `state.hover-message` | 6.14 | 5.81 | 4.5 |
| `text.muted` on `mention.background` | 5.44 | 5.61 | 4.5 |
| `text.channel-muted` on `surface.sidebar` | 6.18 | 4.76 | 4.5 |
| `text.link` on `surface.chat` | 7.56 | 5.98 | 4.5 |
| `text.link` on `mention.background` | 6.24 | 5.52 | 4.5 |
| `text.link` on `state.hover-message` | 7.05 | 5.72 | 4.5 |
| `text.link` on `surface.sidebar` | 8.74 | 5.36 | 4.5 |
| `text.accent` on `surface.sidebar` | 9.55 | 4.95 | 3.0 |
| `text.danger` on `surface.chat` | 6.40 | 5.74 | 4.5 |
| `text.danger` on `surface.sidebar` | 7.40 | 5.14 | 4.5 |
| `text.danger` on `surface.floating` | 5.52 | 5.74 | 4.5 |
| `text.danger` on `surface.popover` | 5.75 | 5.74 | 4.5 |
| `text.accent` on `surface.floating` | 7.12 | 5.53 | 4.5 |
| `text.positive` on `surface.chat` | 7.62 | 5.04 | 4.5 |
| `text.positive` on `surface.sidebar` | 8.81 | 4.51 | 4.5 |
| `text.on-accent` on `accent.fill` | 8.44 | 6.64 | 4.5 |
| `text.on-accent` on `accent.fill-hover` | 7.12 | 5.78 | 4.5 |
| `text.on-accent` on `accent.fill-pressed` | 5.67 | 4.64 | 4.5 |
| `text.on-danger` on `danger.fill` | 4.57 | 4.57 | 4.5 |
| `text.on-danger` on `danger.fill-hover` | 7.37 | 7.37 | 4.5 |
| `text.on-neutral` on `neutral.fill` | 8.22 | 6.09 | 4.5 |
| `warning.on-fill` on `warning.fill` | 9.59 | 9.59 | 4.5 |
| `text.on-neutral` on `positive.fill` | 3.18 | 5.04 | 3.0 |
| `mention.chip-text` on `mention.chip-background` | 7.24 | 7.18 | 4.5 |
| `mention.bar` on `mention.background` | 6.81 | 5.10 | 3.0 |
| `mention.bar` on `surface.chat` | 8.25 | 5.53 | 3.0 |
| `unread.pill` on `surface.rail` | 17.86 | 15.05 | 3.0 |
| `unread.pill` on `surface.sidebar` | 17.86 | 15.05 | 3.0 |
| `unread.line` on `surface.chat` | 8.25 | 5.53 | 3.0 |
| `focus` on `surface.chat` | 7.56 | 5.98 | 3.0 |
| `focus` on `surface.sidebar` | 8.74 | 5.36 | 3.0 |
| `focus` on `surface.rail` | 8.74 | 5.36 | 3.0 |
| `focus` on `surface.input` | 6.26 | 5.36 | 3.0 |
| `border.strong` on `surface.chat` | 4.56 | 3.69 | 3.0 |
| `border.strong` on `surface.sidebar` | 5.27 | 3.30 | 3.0 |
| `border.strong` on `surface.rail` (the column resize line) | 5.27 | 3.30 | 3.0 |
| `positive.fill` on `surface.chat` | 5.28 | 5.04 | 3.0 |
| `status.online` on `surface.sidebar` | 6.11 | 4.51 | 3.0 |
| `status.online` on `state.selected` | 4.12 | 3.61 | 3.0 |
| `status.idle` on `surface.sidebar` | 10.30 | 3.98 | 3.0 |
| `status.idle` on `state.selected` | 6.94 | 3.18 | 3.0 |
| `status.dnd` on `surface.sidebar` | 5.99 | 4.09 | 3.0 |
| `status.dnd` on `state.selected` | 4.04 | 3.27 | 3.0 |
| `status.offline` on `surface.sidebar` | 6.18 | 4.76 | 3.0 |
| `status.offline` on `state.selected` | 4.16 | 3.81 | 3.0 |
| `status.offline` on `surface.sidebar-footer` | 5.34 | 5.32 | 3.0 |
| `status.offline` on `surface.popover` | 4.79 | 5.32 | 3.0 |
| `text.secondary` on `surface.field` | 9.97 | 7.24 | 3.0 |
| `text.on-neutral` on `neutral.fill-hover` | 6.61 | 7.88 | 4.5 |
| `text.danger` on `state.hover` | 6.40 | 4.68 | 3.0 |
| `positive.fill` on `surface.sidebar-footer` | 5.28 | 5.04 | 3.0 |
| `text.heading` on `state.hover` | 15.44 | 13.70 | 4.5 |
| `text.muted` on `state.hover` | 6.59 | 4.96 | 4.5 |
| `text.heading` on `surface.floating` | 13.33 | 16.81 | 4.5 |
| `positive.fill` on `text.on-neutral` | 3.18 | 5.04 | 3.0 |
| `neutral.fill` on `text.on-neutral` | 8.22 | 6.09 | 3.0 |
| `text.secondary` on `state.selected` | 7.21 | 5.64 | 4.5 |
| `accent.fill-pressed` on `surface.chat` | 5.55 | 3.71 | 3.0 |
| `mascot.mark` on `component.rail.background` | 15.42 | 10.91 | 3.0 |
| `mascot.ink` on `mascot.body` | 11.74 | 11.74 | 3.0 |
| `mascot.ink` on `mascot.body-overcast` | 8.91 | 8.91 | 3.0 |
| `mascot.ink` on `accent.fill` | 5.98 | 4.71 | 3.0 |
| `mascot.ink` on `accent.fill-pressed` | 4.02 | 3.29 | 3.0 |
| `accent.indicator` on `surface.rail` | 9.55 | 4.95 | 3.0 |
| `text.muted` on `surface.rail` | 7.62 | 5.45 | 4.5 |
| `text.heading` on `surface.navigator` | 16.48 | 16.81 | 4.5 |
| `text.normal` on `surface.navigator` | 11.84 | 12.79 | 4.5 |
| `text.secondary` on `surface.navigator` | 9.87 | 7.88 | 4.5 |
| `text.muted` on `surface.navigator` | 7.03 | 6.09 | 4.5 |
| `text.channel-muted` on `surface.navigator` | 5.70 | 5.32 | 4.5 |
| `text.danger` on `surface.navigator` | 6.83 | 5.74 | 4.5 |
| `unread.pill` on `surface.navigator` | 16.48 | 16.81 | 3.0 |
| `accent.indicator` on `surface.navigator` | 8.81 | 5.53 | 3.0 |
| `focus` on `surface.navigator` | 8.06 | 5.98 | 3.0 |
| `status.online` on `surface.navigator` | 5.64 | 5.04 | 3.0 |
| `status.idle` on `surface.navigator` | 9.50 | 4.44 | 3.0 |
| `status.dnd` on `surface.navigator` | 5.53 | 4.57 | 3.0 |
| `status.offline` on `surface.navigator` | 5.70 | 5.32 | 3.0 |
| `text.danger` on `surface.sidebar-footer` | 6.40 | 5.74 | 3.0 |
| `mascot.body` on `mascot.tile-top` | 10.65 | 10.65 | 3.0 |
| `switch.track-on` on `surface.chat` | 15.44 | 16.81 | 3.0 |
| `switch.track-on` on `surface.popover` | 13.86 | 16.81 | 3.0 |
| `switch.knob-on` on `switch.track-on` | 15.44 | 16.81 | 3.0 |
| `switch.glyph-on` on `switch.knob-on` | 15.44 | 16.81 | 3.0 |
| `switch.track-on` on `switch.track-off` | 7.55 | 4.56 | 3.0 |
| `switch.knob-off` on `switch.track-off` | 8.22 | 3.69 | 3.0 |
| `switch.glyph-off` on `switch.knob-off` | 8.22 | 6.09 | 3.0 |
| `rail.add-icon` on `rail.icon-background-rest` | 7.66 | 7.05 | 3.0 |
| `rail.add-icon-hover` on `rail.add-background-hover` | 12.03 | 12.03 | 3.0 |
| `choice.knob-checked` on `choice.background` | 6.84 | 4.95 | 3.0 |
| `choice.knob-ring` on `choice.background` | 3.78 | 3.36 | 3.0 |
| `choice.knob-dot` on `choice.knob-checked` | 8.44 | 3.13 | 3.0 |
| `choice.description-text` on `choice.background` | 5.46 | 5.45 | 4.5 |
| `button.disabled-text` on `button.disabled-background` (exempt; kept readable) | 5.13 | 4.36 | 3.0 |

`color.border.divider` and `color.border.quote` are intentionally below 3:1. They are decorative and are never the only thing that shows where a control is or what a block is (quotes are also indented).

The composer field (`surface.input` on `surface.chat`) has no 3:1 boundary. It is identified by its placeholder ("Message #general", 5.46:1), its attach button and its fixed position, which satisfies WCAG 1.4.11 because the boundary is not needed to identify the control. Form text fields, which have no such context, get a 1 px `border.strong` outline.

#### User-chosen colours (role colours, default avatars)

Role colours are chosen by server admins and shown on author and member names. Mellow keeps the hue but adjusts lightness in OKLCH until the colour reaches 4.5:1 against the surface it is drawn on, separately for each theme. This adjustment lives in the shared Rust core so both clients render the same result. The role editor shows a live preview on both themes and says "Adjusted for readability" when the displayed colour differs from the picked one.

Default avatars (no uploaded picture) show the first grapheme of the display name on one of eight tints derived from the palette, picked deterministically from the user ID: FNV-1a (32 bits) over the UTF-8 bytes of the id in decimal, modulo 8, gives `color.avatar.tint-1` to `tint-8` (index 0 is tint 1), with the initial in `color.avatar.initial`. A role colour keeps its hue and its OKLCH lightness moves in 0.005 steps (up on a dark surface, down on a light one) until it reaches 4.5:1 on the least contrasting background the name sits on, its row's hover: `component.message.background-hover` for authors, `component.member-row.background-hover` in the member list; the result then reads at 4.5:1 or more on the plain sheet as well (web: `role-colors.ts` and `name-colors.svelte.ts`, desktop: `readable_role_colour` in the client core). Rows highlighted for a mention of the reader are not covered yet. Each tint/initial pair is validated at 4.5:1 by the token generator.

### 2.4 Typography

One family, bundled with the apps, so the product looks the same everywhere and works offline.

| Family | Licence | Role | Why |
|---|---|---|---|
| Figtree (variable, `wght`, upright and italic) | SIL OFL 1.1 | Everything: UI, messages, display | Chosen by the owner (v0.3): a geometric, friendly sans with round bowls that echo Melli's puffs, very legible at 15–16 px, 63 KB per style, bundled in the desktop binary and served by the web client. It carries both the quiet UI sizes and, at 700–800 with tight tracking, the display moments; no second display face is needed (ADR-0022). |
| Noto Sans (system or later bundle) | SIL OFL 1.1 | Fallback for scripts Figtree lacks (Greek, Cyrillic, others) | Humanist proportions close to Figtree's x-height; script subsets to decide (section 9). |
| Source Code Pro (variable, `wght`, upright; bundled since v0.53) | SIL OFL 1.1 (Reserved Font Name "Source", bundled unmodified) | Inline code, code blocks, invite codes in lists and fields, IDs | Clear distinction of `0O`, `1lI`, which codes from before v0.18 still need; open, even strokes that sit next to Figtree, where the platform fallback was Courier on macOS. Never preloaded: the browser downloads it (98 KB in Brotli) only when code is on screen; `ui-monospace`, Menlo, Consolas and Noto Sans Mono follow it for the scripts it lacks, and italic code is slanted by the browser. The big code in "Invite people" is Figtree (`type.invite-code`, v0.25): its alphabet has no O, I or L, and the bundled face looks the same everywhere. |
| Twemoji (COLR font build) | CC-BY 4.0 (graphics) | Emoji | See section 9. |

Rules:

- Weights used: 400 (reading), 500 (names and controls), 600 (labels, author names), 700 and 800 (titles and display only).
- **Sentence case everywhere.** Category headers, member-group headers, settings section labels and form labels are sentence case at 13 px semibold in `text.muted`, never uppercase and never tracked out. Discord's uppercase labels are one of the things Dusk drops: they shout, they are harder to read, and they are a template tell.
- Display sizes (`type.display`, `heading-xl`, `heading-lg`) use negative tracking (−2 %, −1.5 %, −1 %) so large Figtree stays compact and confident.
- Messages use a 24 px line (1.5 at 16 px): calmer to read than Discord's 22 px, and the 4 px grid stays intact.
- No text is smaller than 12 px at 100 % zoom.
- Numbers that line up (member counts, badges, file sizes, timestamps in the gutter) use tabular figures.

#### Type scale tokens

Sizes are logical pixels on desktop and the admin web, and `sp` on Android. Line height is given in px here and stored as a multiplier in the token file.

| Token | Weight | Size / line height | Tracking | Used for | Compose `Typography` slot |
|---|---|---|---|---|---|
| `type.display` | 800 | 32 / 36 | −0.64 px | Channel-start hero ("Welcome to #general"), sign-in title | `displaySmall` (emphasized) |
| `type.heading-xl` | 700 | 26 / 32 | −0.39 px | Card and page titles of first-run flows | `headlineSmall` |
| `type.heading-lg` | 700 | 20 / 26 | −0.2 px | Dialog titles, settings page titles, quick switcher input | `titleLarge` |
| `type.heading-md` | 600 | 16 / 20 | 0 | Server name in sidebar header, channel name in chat header, popover display name | `titleMedium` |
| `type.body-lg` | 400 | 16 / 20 | 0 | Settings rows, form values | `bodyLarge` (outside messages) |
| `type.body` | 400 | 14 / 20 | 0 | Descriptions, helper text, dialog body, channel topic | `bodyMedium` |
| `type.body-sm` | 400 | 12 / 16 | 0 | Activity lines, user card status, field helper text | `bodySmall` |
| `type.message` | 400 | 16 / 24 | 0 | Message text, composer text | extended `MellowTheme.typography.message` |
| `type.message-author` | 600 | 16 / 24 | 0 | Author name on the first message of a group | extended |
| `type.message-timestamp` | 500 | 12 / 24 | 0 | Timestamp after the author name, hover timestamp in the gutter, "(edited)" | extended |
| `type.message-h1` / `-h2` / `-h3` | 700 | 24/30, 20/26, 16/24 | 0 | Markdown headings inside messages | extended |
| `type.message-subtext` | 400 | 12 / 16 | 0 | Markdown subtext (`-# text`) | extended |
| `type.code` | 400 (mono) | 14 / 18 | 0 | Inline code, code blocks | extended |
| `type.channel-name` | 500 | 15 / 20 | 0 | Channel and conversation names in the sidebar | extended |
| `type.member-name` | 500 | 15 / 20 | 0 | Names in the member list | extended |
| `type.category` | 600 | 13 / 16 | 0 | Category headers, member groups, settings section labels, form labels (sentence case) | `labelLarge` |
| `type.user-panel-name` | 600 | 14 / 18 | 0 | Display name on the user card | `titleSmall` |
| `type.button` | 500 | 14 / 16 | 0 | Button labels | `labelLarge` |
| `type.menu-item` | 500 | 14 / 18 | 0 | Context menu items | extended |
| `type.tooltip` | 600 | 14 / 16 | 0 | Tooltips | extended |
| `type.badge` | 700 | 12 / 16 | 0 | Mention badges, "New" pill | `labelSmall` |
| `type.typing` | 500 | 14 / 24 | 0 | Typing indicator | extended |

Scaling:

- **Zoom level** (desktop, 50–200 %, `Ctrl+=`/`Ctrl+-`/`Ctrl+0`) scales every dimension and type token.
- **Chat font size** (12–24 px, default 16) scales the `type.message*` and `type.code` tokens only; the message gutter and avatar stay put.
- Android follows the system font scale (including non-linear scaling on Android 14+) and the chat font size setting.

### 2.5 Spacing

A 4 px grid. Odd values inherited from Discord's components (2 px row gaps, 6 px icon gaps, 6 px menu padding) live in component tokens, not in the scale.

| Token | Value | Typical use |
|---|---|---|
| `space.3xs` | 2 | Message vertical padding, chip padding |
| `space.2xs` | 4 | Badge padding, menu separator margin |
| `space.xs` | 8 | Row margins and padding, the user card's margin on the ground |
| `space.sm` | 12 | Tooltip horizontal padding |
| `space.md` | 16 | Header padding, avatar inset, composer side margins |
| `space.lg` | 24 | Composer bottom band (typing indicator), dialog padding |
| `space.xl` | 32 | Sign-in card padding, settings section spacing |
| `space.2xl` | 48 | Message trailing padding (room for the hover bar) |
| `space.3xl` | 64 | Admin dashboard top spacing on wide screens |

`size.sheet.inset` (8) is the gap between the cards (navigator, sheet, side sheet) and between them and the window edges on wide layouts (0 below 816 px, where the sheet is full-bleed). `size.dock.height` (56) and `size.dock.margin` (8) are the height of the composer's base row and of the user card and their gap to the bottom of their card, so the two line up (4.2). The space between message groups is 20 by default (`component.message.group-gap`; setting: 0, 4, 8, 16, 20, 24). Pane dimensions are in the `size.*` tokens and in the table of section 4.2.

### 2.6 Radius and shape

Radii are assigned by hierarchy, not one value everywhere, and nested corners are **concentric**: an inner radius equals its container's radius minus the padding between them (a 12 px menu with 6 px padding has 6 px items). Things that float are rounder than things that sit.

| Token | Value | Use |
|---|---|---|
| `radius.xs` | 4 | Mention chips, inline code, small tags |
| `radius.sm` | 8 | Rows (channel, member, conversation, settings), buttons, tooltips, the hover bar |
| `radius.md` | 12 | Popovers, context menus, attachments, jump bars, the user card, settings cards |
| `radius.lg` | 16 | The sheet, dialogs, the composer, the hovered or selected server squircle (at 48 px) |
| `radius.xl` | 24 | Sign-in card, Android bottom sheets |
| `radius.full` | 9999 | Avatars, badges, the "New" pill, status dots, resting server icons |

Signature shape: **server icons are circles at rest (Melli's puffs) and settle into a squircle (`radius.lg`) on hover, focus and selection**, the interaction Discord users know, timed with `motion.easing.settle` so it lands rather than snaps. Avatars are always circles. The navigator, the sheet and the side sheet all have `radius.lg` corners; the user card inside the navigator has `radius.md`, the composer inside the sheet `radius.lg` (both 8 px from their card's edge).

### 2.7 Elevation

Depth comes from tone. Shadows exist only on floating layers, and in the light theme, where white floating layers on a white sheet need one.

| Token | Dark | Light | Use |
|---|---|---|---|
| `elevation.low` | 0 1 0 black 20 % | 0 1 0 ink 8 % | Kept for the admin web; the clients' headers no longer draw a line |
| `elevation.medium` | 0 4 4 black 16 % | 0 4 4 black 10 % | Message hover bar, popovers, jump bars |
| `elevation.high` | 0 8 16 black 24 % | 0 8 16 black 16 % | Context menus, tooltips, dialogs, quick switcher |

Values are `x y blur colour`. Slint has no shadow tokens, so floating layers on desktop get a 1 px `border.divider` outline instead; Compose maps them to `shadowElevation`, CSS to `box-shadow`.

### 2.8 Motion

Motion is how Mellow feels alive without being busy. Every animation is a **state transition**: it starts because something happened, it shows what changed, and it ends. Nothing loops except Melli (2.10) and the typing dots while someone types, so the app costs nothing while idle.

#### Tokens

| Token | Value | Use |
|---|---|---|
| `motion.duration.instant` | 0 ms | Reduced-motion replacement for spatial motion |
| `motion.duration.fast` | 120 ms | Hover and pressed colour changes, focus ring, popovers and menus, dialog close |
| `motion.duration.base` | 200 ms | Rail pill height, category collapse, tooltips, channel switch, a message arriving |
| `motion.duration.slow` | 280 ms | Drawers and panels sliding, Android panel settle |
| `motion.duration.settle` | 340 ms | Things that land: dialog open, the rail squircle, your own message joining the list |
| `motion.duration.highlight` | 2000 ms | Fade-out of the highlight on a message you jumped to |
| `motion.delay.tooltip` / `tooltip-rail` | 500 ms / 0 ms | Tooltip delay; rail tooltips appear immediately |
| `motion.delay.skeleton` | 300 ms | Before skeletons appear, to avoid flicker |
| `motion.delay.loading-notice` | 340 ms | Before the notice for a part of the client still downloading appears, so a fast load does not flash it |
| `motion.delay.pending-label` | 2000 ms | Before a pending message shows "Sending…" |
| `motion.easing.standard` | cubic-bezier(0.2, 0, 0, 1) | Colour and opacity |
| `motion.easing.enter` / `exit` | (0, 0, 0, 1) / (0.3, 0, 1, 1) | Appearing / leaving elements |
| `motion.easing.settle` | cubic-bezier(0.34, 1.3, 0.64, 1) | About 5 % overshoot, Melli's bounce; only with `duration.settle` |
| `motion.spring.settle-damping-ratio` / `settle-stiffness` | 0.72 / 500 | Android: `spring()` for the same moments as `settle` |

Slint does not receive easing tokens (the generator skips `cubicBezier`); Slint components write `cubic-bezier(0.34, 1.3, 0.64, 1)` (or `ease-out-back`) next to the token's duration, citing the token in a comment.

#### Key transitions

| Moment | Trigger | What moves | Duration and curve | Reduced motion |
|---|---|---|---|---|
| Row hover | Pointer enters a channel, member, conversation or settings row | Background ground → `state.hover`, text to `text.normal` | `fast`, standard | Same (colour only) |
| Server hover and select | Pointer, focus or selection on a rail icon | Circle → squircle; pill grows to 20 (hover) or 40 (selected, apricot) | Morph `settle` with the settle curve; pill `base`, standard | Instant shape and pill; colour kept |
| Channel switch | A channel or conversation is opened | Header title cross-fades; the new message list fades in from 0 and rises `channel-switch.offset` (8 px) | `channel-switch.duration` (`base`), enter | Instant swap |
| Message arrives | A message from someone else is added while the list is at the bottom | The new row fades in and rises `message.enter-offset` (8 px) | `message.enter-duration` (`base`), enter | Appears in place |
| Your message | You press Enter | Your message joins the list as pending (muted text), rising 8 px with the settle curve; when the server confirms, its text eases to `text.normal` | `settle`, then `fast` for the colour | Appears in place; colour change kept |
| Dialog open | A dialog is opened | Scrim fades in; the card grows from `dialog.enter-scale` (0.96) and fades in | Scrim `base`, card `dialog.enter-duration` (`settle`), settle curve | Scrim and card appear at once |
| Dialog close | Esc, Cancel, scrim, or the action completes | Card and scrim fade out | `dialog.exit-duration` (`fast`), exit | Instant |
| Menu and popover | Context menu, server menu | Fade in and slide 4 px from the anchor side | `fast`, enter | Fade only |
| Profile hover card | The pointer rests on a name, or keyboard focus stays on it, for `motion.delay.hover-card` (450 ms) | Fades in and slides `profile-hover-card.enter-offset` (4 px) from the name's side; closes at once | `fast`, enter | Appears at once (the delay is kept: it is a wait, not motion) |
| Profile modal | A person is chosen (click, `Enter`, "Voir le profil", "Profil") | Scrim fades in with its 4 px blur already set; the card grows from 0.96 with the settle curve. Phones: the bottom sheet rises from the bottom edge | Scrim `base`; card `settle`, settle curve; sheet `slow`, enter | Scrim and card appear at once, without blur |
| Unread divider, jump bar | Opening a channel with unread messages; scrolling up | Jump bar slides 8 px from its edge and fades | `base`, enter | Appears at once |
| Melli | Connection and direct-message state | See 2.10 | Per-state loops | Still poses |
| Melli's chime (web) | A mention or a conversation message alerts you (not in Do not disturb) | Melli hops once with happy eyes; a bell swings beside its head and fades | `component.melli.chime-duration` (1400 ms), once per alert, not restarted by a burst | None: the resting pose says it |
| Page card hover | Pointer over a page link card | Card ground → `link-preview.card-background-hover`, title underlined | `fast`, standard | Same (colour only) |
| Video key lit | Pointer over a video poster, or keyboard focus on it | Key circle → squircle (`radius.lg`), `media.stage` → apricot; poster scales to 1.03 | Key `settle`, settle curve; poster `base`, standard | Key colour and shape at once; poster still |
| Video key pressed | Pointer or key down on the poster | Key to `accent.fill-pressed`, scale 0.94 | `fast`, settle curve | Colour only |
| Waveform arrives | A sound's shape was read after its first play | Bars grow from the flat line to their levels (`scaleY`) | `base`, enter | At once |
| Checklist tick | A click, Space or Enter on an item (yours, or someone else's arriving) | The box fills with the lamp and its check grows from nothing; the level's segment lights; the text dims | Box colour `fast`, standard; check `settle`, settle curve; segment `base`, standard | Box, check and segment at once |

What never animates: list items on first load or history load (they appear in place), skeletons (static), scrolling (except "Jump to present", which scrolls smoothly unless motion is reduced), the composer while typing, badges and counts.

#### Cost rules

- Web: animate only `opacity` and `transform` (plus colour); no layout properties, no filters, no `backdrop-filter`. One exception, asked for by the owner: the profile modal's scrim (5.7.1) carries a static `backdrop-filter: blur(4px)` (`component.profile-modal.scrim-blur`). Its radius never animates (only the scrim's opacity fades in); it is dropped under `prefers-reduced-motion: reduce`, under `prefers-reduced-transparency: reduce` and where the browser lacks `backdrop-filter`, leaving the plain scrim of every dialog; no other surface blurs. Transitions end; no `animation-iteration-count: infinite` outside Melli and the typing dots.
- Desktop (Slint): an `animate` block runs only while its property changes, so transitions cost frames only while they play. New animations go on the few elements that change (the new row, the dialog card, the rail item), never on a whole list. Melli's clock stays the only continuous one (about 7 % of a core while visible, 2.10).
- Android: `MotionScheme.expressive()` springs for the settle moments only; `standard()` everywhere else.

#### Reduced motion

- Web and the admin web: `@media (prefers-reduced-motion: reduce)` sets every `motion.duration.*` to 0 ms (generated); delays keep their value.
- Desktop: reads the OS preference where available (macOS "Reduce motion", Windows "Show animations in Windows", GNOME `enable-animations`) and offers an in-app override: "Match system", "Reduce motion", "Allow motion". Slint 1.18 does not expose the OS preference, so the desktop stores its own choice instead: Appearance → Motion, "Allow motion" or "Reduce motion" (`MotionPreference` in `ui/preferences.slint`, saved per device by `preferences.rs`). Switch to "Match system" once Slint exposes the setting.
- Android follows "Remove animations" and the same in-app override.
- When reduced motion is on: spatial motion (squircle, pill growth, rises, scales, panel slides, smooth scrolling) is instant; colour changes are kept where the platform allows; "jump to message" scrolls instantly and keeps the highlight as a static background for `motion.duration.highlight`; animated media never autoplays; the typing indicator shows static dots; Melli shows its still pose.
- Animated pictures and Melli (web, v0.34): the reader's "Images animées" choice (5.9 Accessibility) decides with the system's preference, in one pure function (`shouldPictureAnimate`, `web/src/lib/picture-animation.ts`) that every picture and Melli ask through `isPictureAnimationWanted` (`web/src/lib/motion.svelte.ts`). "Toujours animer" plays them whatever the system says: it is an explicit choice made in Mellow, and the only way out for people whose system reports reduced motion without their asking (Windows with "Animation effects" off, some remote desktops, KDE and GNOME with animations reduced). "Animer au survol" plays avatars and server icons on hover or focus and the rest all the time, unless the system asks to reduce motion: then every picture and Melli stay still, hovered or not, because hovering a message row is incidental (the pointer crosses rows while reading), not a deliberate request for motion. UI motion never reads this choice.

### 2.9 Iconography

One icon set everywhere: **Phosphor Icons** (MIT), **Fill** weight, which matches the solid, compact feel of Discord's icons without copying their artwork. Sizes: 20 px in rows and the hover bar, 24 px in headers, the composer, the user panel and on Android. A few open glyphs use the **Bold** weight instead, where Fill would turn them into solid shapes (listed in `design/icons/README.md`); the search magnifier is one of them, since the Fill lens reads as a target. Icons are exported as SVG for Slint and the admin web UI, and converted to `ImageVector` for Compose. Emoji are never used as icons.

The **Home button** shows Melli, the Mellow logo (2.10): the cloud fills about 28 px of the 48 px rail icon, straight on the rail at rest and on the apricot fill when hovered, focused or selected.

### 2.10 Melli, the logo and mascot

Melli (Melli / Mellow) is a round cloud with two pill eyes, drawn by the owner. Inside the interface it is shown alone (the Home button, sign-in, empty states); as an icon (favicon, window and app icons) it sits on its dusk tile (below). It is the logo and the only character in the interface. It floats, blinks and slowly turns its puffs; everything else it does is built from the same soft, round, bouncy motion. Melli is Mellow's own artwork and shares nothing with Discord's logo or mascot.

#### Parts

The drawing lives in a 256 × 256 viewBox (`web/src/components/Melli.svelte`). One part is one element or group with a stable class, so a state only shows, hides or restyles parts:

| Part | What it is | Notes |
|---|---|---|
| `shadow` | Ellipse under the cloud | Translucent and themed, so it works on the rail and on apricot |
| `motion` | Group holding the cloud and the face | The state's loop (float, hop, rock, bob, bounce, breathe) pivots on the cloud's base (128, 200) |
| `puff` > `cloud-outline`, `cloud-body` | Seven circles: a core of radius 62 and six puffs of radius 30; the outline is the same circles 6 units larger, drawn behind | Turns once per `puff-spin-duration` around (128, 124); pauses when the connection is lost. Only the cloud's outer edge shows the outline |
| `face` | Eyes, cheeks, mouth | Moves as one (looks up while connecting) |
| `eyes` > `eyes-blink` | The two pill eyes, plus `glint`s | `eyes` holds the pose (droop, wide), `eyes-blink` the blink, so both combine |
| `eyes-happy`, `eyes-closed` | Arcs replacing the pill eyes | Happy "^ ^"; sleeping "‿ ‿" |
| `blush`, `mouth` | Cheeks, a small talking mouth | Hidden at rest |
| Marks | `dots`, `drops`, `sparkle`, `rings`, `waves`, `arrow`, `zzz`, `bell`, `bell-slash` | Drawn in `color.mascot.mark`, like comic marks, on the surface Melli sits on; hidden at rest. `drops` sit behind the cloud so they fall out of it |

#### Palette

| Token | Value | Role |
|---|---|---|
| `color.mascot.shadow` | Dark: black at 35 %. Light: `#A46338` at 15 % | Ground shadow, visible on the rail and on apricot |
| `color.mascot.body` | `#FFFAF3` | The cloud and the eye glints |
| `color.mascot.body-overcast` | `#E2DBD7` | The cloud while the connection is lost |
| `color.mascot.ink` | `#3F332D` | Eyes and mouth; marks on apricot |
| `color.mascot.outline` | `#3F332D` | The cloud's edge: keeps it whole on light surfaces and light docks (on dark ones the cloud itself stands out) |
| `color.mascot.mark` | Dark: `#F4E2D2`. Light: `#3F332D` | Marks drawn around Melli, on the rail |
| `color.mascot.blush` | `#F5B3A1` | Cheeks (decorative) |
| `color.mascot.tile-top` / `tile-bottom` | `#4A3450` / `#140C15` | The icon tile's vertical dusk gradient |
| `color.mascot.tile-glow` | `#F2A46E` at 55 % | A low apricot glow behind the cloud on the icon tile: the cloud at sunset |

Melli is brand artwork: the cloud, its face and its outline are the same in both themes. Melli has no tile, so what it draws outside the cloud depends on the surface: marks use `color.mascot.mark`, at least 3:1 on the rail in both themes, and a host that puts Melli on apricot (Home when hovered, focused or selected) switches them to ink, which reaches at least 3:1 on both apricot fills, the cloud and the overcast cloud (contrast pairs in `design/tokens.json`). The cloud stands out on the dark rail by itself (cream on near black) and on light surfaces by its ink outline. Blush is the only colour that carries no meaning.

#### States

| State | When | Motion | Still pose (reduced motion) |
|---|---|---|---|
| `idle` | Nothing to report; the logo and favicon | Float 8 units and back, shadow shrinks; blink; puffs turn | The logo |
| `connecting` | The client is connecting | Float; looks up at three dots that rise and brighten in turn | Looking up, three dots |
| `connection-lost` | The connection dropped and the client reconnects | Cloud turns overcast, eyes half-closed, puffs stop, slow sag; three drops fall out of the cloud | Overcast, heavy eyes, three drops under the cloud |
| `notification` | Unread conversations or unread mentions | Web: floats as at idle with happy eyes, blush and two sparkles twinkling; the hop now plays once per alert (the chime, below). Desktop: squash, hop 22 units with a stretch, land, in a loop | Happy eyes, blush, sparkles |
| `do-not-disturb` (web) | Your status is Do not disturb | Eyes softly closed, a small crossed-out bell above the head, puffs still, a slow breath (`sleep-duration`) | Closed eyes, crossed-out bell |
| `incoming-call` | A call rings you (web: the incoming call card, and the Home button) | Rocks ±9° in a burst, then rests, like a ringing phone; wide eyes; ring arcs on both sides flash with each burst | Wide eyes, ring arcs, tilted 10° |
| `in-call` | In a call (not wired yet) | Calm 4-unit bob; mouth talks; two sound waves pulse on the right | Open mouth, sound waves |
| `update-available` | A new version is ready (not wired yet) | Double bounce; glints in the eyes, blush; an arrow rising above the head | Glints, blush, arrow |
| `sleeping` | Away or idle presence (not wired yet) | Eyes closed, slow breath (squash 4 %), two Zs drifting up in turn | Closed eyes, two Zs |

Wherever Melli shows a state, the state is also said in words: Home keeps its accessible name ("Direct messages, unread") and its unread pill, and the connection notice above the chat says what the connection is doing. Melli itself is `aria-hidden`.

#### Motion rules

- **Chime (web)**: not a state but a one-shot over any state. `Melli.svelte` takes a `chime` counter; each increase plays the hop (`chime-hop`, a group around `motion`, so it adds to the state's own loop), happy eyes and the swinging `bell` once, over `component.melli.chime-duration`. An increase during a chime does not restart it, and a still Melli never chimes.
- Timings are tokens (`component.melli.*`): one loop duration per state, plus `state-change-duration` (360 ms, `motion.easing.standard`) for poses, colours and marks easing between states. Keyframe shapes and amplitudes are part of the drawing, like the paths, and stay in the component.
- Every loop starts and ends at rest; a state change restarts the loop from rest, a jump of up to 22 units when leaving the notification hop; poses (eyes, face, colours, marks) ease over `state-change-duration`. Pausing the puffs (`animation-play-state`) keeps their angle.
- Melli is always animated, idle included, in the rail too (the owner's choice, 2026-10-21): an always-visible infinite SVG loop repaints every frame, a cost accepted for a living mascot; reduced motion still stops it.
- Under `prefers-reduced-motion: reduce` (or the gallery's "Still poses"), Melli stops every animation and transition and shows the still pose of its state, unless the reader chose "Toujours animer" for animated pictures (2.8, web). A still pose must show the state on its own: add a static offset or tilt when the motion was the only sign.
- Marks stay within 126 units of the centre (128, 128), so the Home button's circle (radius 128) never clips them.
- The favicon and the app icons are the still idle Melli (outline, cloud and eyes, no shadow) centred on a rounded tile (radius 57 of 256, close to Apple's corner) filled with the dusk gradient and the apricot glow, so the icon reads on light and dark tabs, docks and taskbars alike (ADR-0022). The tile fills the PNGs; macOS insets it into its 824/1024 grid. `cargo xtask tokens` writes `web/public/favicon.svg` from the mascot tokens and rasterises it into every app icon; icons never animate. The installed web app (4.5) gets the same tile at 192 and 512 px, and a **maskable** variant with square corners: the launcher (Android) cuts its own shape, and Melli, which reaches 29 % of the width from the centre, stays inside the 40 % safe zone of any mask; the Apple touch icon is the maskable tile at 180 px, since iOS rounds it itself and would fill transparent corners with black. A textured variant (a few faint stars on the gradient) is reserved for large marketing artwork, because texture turns to noise at 16 and 32 px.

#### Adding a state

1. Add its name to `MelliState` in `web/src/components/melli.ts` and its line to the gallery (`web/src/dev/MelliGallery.svelte`).
2. If it needs a new part, draw it in ink inside the 120-unit circle, hidden by default (`.mark` or `opacity: 0`).
3. Add `[data-state="…"]` rules: which parts show, the pose, and a loop with a `component.melli.*-duration` token. Loops start and end at rest.
4. Give it a still pose under `.is-still` if the pose alone does not show the state.
5. Add the row to the table above, check it in the gallery at 192 px and 48 px on the rail and on apricot, in both themes, animated and still.

#### Desktop (GPUI)

The desktop client draws the same Melli (`crates/mellow-desktop/src/components/melli.rs`, ADR-0051), a port of the web drawing part for part:

- **Parts.** The web's 256-unit viewBox and draw order: `shadow`, `drops`, `motion` > `puff` (outline circles, then body circles), `face` (`blush`, `eyes` > `eyes-blink`, `eyes-happy`, `eyes-closed`) and the marks `dots`, `sparkle`, `bell`, `bell-slash`. Each part is a vector path (circles and ellipses as four cubic quarters, the web's quadratic and arc commands as Béziers) mapped through its group's transform before tessellation, so Melli stays sharp at any size, zoom and squash. Stroked arcs get round caps as discs; a part that fades as a whole (the bell's slash) is one filled outline, and the arc eyes fade by blending their ink over the cloud, so no overlap shows darker.
- **States.** `MelliState`: `idle`, `connecting`, `connection-lost`, `notification`, `do-not-disturb`, the states the Home rule produces (`MelliState::for_home`, the web's `homeMelliState`). The call, update and sleeping states and the chime are not ported yet. A state's pose (eyes, face, overcast cloud, which marks show) eases over `component.melli.state-change-duration` with its easing; its loops (the keyframes of `Melli.svelte`, each segment eased as CSS does) restart from rest; the puffs keep their angle while they pause.
- **Clock and cost.** Loops are pure functions of the time since the state started, taken modulo the loop in whole milliseconds before dividing, so the motion stays exact however long the app runs. Each Melli is its own cached view; every animated Melli shares one timer that wakes for the next Melli due, on a steady cadence: 15 frames a second up to the rail's 48 px (the puffs' turn, the fastest steady motion, then moves under 0.3 px a step) and 30 above. A frame of the window costs about the same whatever it draws, so the rate is what Melli costs. Circles and pills that keep their shape (a move, a turn, a uniform scale) are drawn as rounded quads, without tessellation. The timer stops by itself when no Melli was drawn since it last woke: a hidden or minimized window gets no frames, so it costs nothing. Melli keeps moving in a visible window that is not focused, as the owner chose (GPUI caps such a window at 30 frames a second anyway). GPUI redraws the views around a notified view, so a host whose other panes are not cached views redraws them at Melli's rate. Measured in a release build, the gallery's Melli section alone (5 Melli at 96 px, 10 at 48 px, Linux, inactive window): 11.1 % of a core when every Melli asked for every frame, 5.0 % now, 0 % still.
- **Still.** Under the reduced-motion setting (2.8) or the gallery's "Still poses", Melli shows the still pose of its state and asks for no frame.
- **Hosts.** `Melli::new(id, state, size_token).still(…).marks_on_accent(…)`: a stable id per Melli on screen, the size from a length token (`component.rail.item-size`, `component.auth-card.melli-size`, `component.friends-empty.melli-size`), and ink marks when the host puts Melli on apricot (Home hovered, focused or selected). The component gallery shows every state, animated and still, on the rail ground and on apricot.
- **Icons.** `cargo xtask tokens` rasterises the favicon into `release/icons/` (`mellow-16.png` to `mellow-512.png`, full bleed) and writes `Mellow.icns` (`ic07` to `ic14`, the artwork inside Apple's 824/1024 grid); `--check` compares pixels within a small tolerance. The window icon is `mellow-256.png`, embedded in the binary. The signed binary also embeds `Mellow.icns` and `mellow-256.png` and, at every start and off the UI thread, writes them into `Mellow.app/Contents/Resources` or the user's hicolor icon theme next to the menu entry `install.sh` wrote, when they differ; installs from before get `CFBundleIconFile` or `Icon=mellow` added. It never writes through a link or into anything but a regular file, and replaces files atomically. Nothing unsigned is downloaded, and in-app updates refresh the icon. If the macOS app is ever signed with an Apple Developer ID and notarized, `Mellow.icns` must ship inside the signed bundle and this runtime writer must go on macOS: writing into a signed bundle breaks its signature. The window's app id is `mellow`, like the menu entry, so Linux docks match them. Windows has no installer yet, so no `.ico`.

### 2.11 Interface sounds

Mellow answers what you do with a soft, short sound, as a well-made game does: it says "done" before the eye finds the change. On by default (owner, 2026-12-07). **User settings, Sounds** ("Sons") turns them all off, or one group at a time, each row with a play key to hear it first (owner: « les désactiver un par un pour garder uniquement ce que l'on souhaite »); stored on the device, on the web in the browser.

| Sound | When | File |
|---|---|---|
| Press | A button or icon button runs its action, a choice is picked | `ui-press-1.opus`, `ui-press-2.opus` (they take turns) |
| Switch on / off | A switch changes; played after the change, so turning the sounds on is heard and turning them off is not | `ui-switch-on.opus`, `ui-switch-off.opus` |
| Open / Close | A context menu or dialog opens or closes | `ui-open.opus`, `ui-close.opus` |
| Send | Your message leaves | `ui-send.opus` |
| Attach | A file joins the message you are writing | `ui-attach.opus` |
| Type | A key typed in the message field (35 ms apart at least) | `ui-type-1.opus` to `ui-type-3.opus`: three real keystrokes taking turns, a short crisp tack quieter than the rest (−40 dB RMS) |
| Delete | Text deleted in the message field (Backspace, Delete, cut; 35 ms apart at least), in the Typing group | `ui-delete.opus`, a rounder click (−38 dB RMS) |
| React | You add or remove a reaction | `ui-react.opus` |
| Navigate | You open another channel, conversation or server, or another tab | `ui-navigate.opus` |
| Error | A dialog or a message action reports a failure | `ui-error.opus` |
| Share start / stop | Your screen share starts or stops | `ui-share-start.opus`, `ui-share-stop.opus` |

- **Groups.** Settings, Sounds lists, most frequent first: Clicks, Typing, Sending, Files, Reactions, Navigation, Menus and dialogs, Switches, Errors, Screen share (`InterfaceSoundGroup`, stored by key: `clicks`, `typing`, … the same on both clients).
- **Calls and messages.** The message chime is `notification.opus` (a short rising melody, −23 dB RMS), the caller's waiting tone is `ringback.opus` (a calm melody, every 4 s, at 0.8 of the output volume), both replacing generated tones that were too faint (owner, 2026-12-07: « pour qu'ils soient entendables »); the incoming ringtone stays the owner's file, raised from 0.5 to 0.8 of the output volume.
- **Level.** The files are levelled around −30 dB RMS, under the chime and the cues, and play at full level like them: they are punctuation, never louder than a voice.
- **Variation.** Each play moves the pitch by up to ±4 % (`PITCH_VARIATION`, a golden-ratio walk, the same sequence on both clients), so a run of clicks never sounds mechanical.
- **No buzz.** A sound waits 60 ms (press, navigate, react), 90 ms (switches, menus, send) or 250 ms (error, share) before it plays again.
- **Where.** During a call they play through the call's output, where the echo canceller hears them, so the others never do; otherwise on the chosen output. On the web they play through the shared audio context once a gesture allowed audio.
- **Press feel.** The sound comes with a visible press: the web shrinks the control to `motion.press.scale` (0.96) and springs back with the settle curve; the desktop, which cannot scale an element, sinks it by `motion.press.offset` (1 px). Neither moves under reduced motion; the sounds have their own switch.
- **Code.** `mellow_client_core::interface_sounds` and `web/src/lib/interface-sounds.ts` hold the same table; the desktop's `interface_sounds.rs` and the web's `interface-sounds.svelte.ts` play them. Origin and licence: `design/sounds/README.md`.

---

## 3. Token architecture

### 3.1 Single source of truth

All tokens live in one file: `design/tokens.json`, in the W3C Design Tokens Community Group format (`$value`, `$type`, `$description`), using string values for colours (`#RRGGBB` or `#RRGGBBAA`), dimensions (`"72px"`) and durations (`"200ms"`). A generator (a `cargo xtask tokens` command in the workspace) produces the platform files. Nobody edits generated files by hand.

```
design/
  tokens.json              # source of truth (palette, semantic, type, size, motion, components)
  fonts/                   # bundled font files (OFL texts included)
  icons/                   # Phosphor SVG subset actually used
generated (committed, checked in CI):
  web/src/lib/tokens.css
  web/public/favicon.svg, web/public/icons/*, web/public/manifest.webmanifest
  crates/mellow-desktop/src/theme/tokens.rs, crates/mellow-desktop/src/theme/icons.rs
  (other native clients and the admin UI get their generators when they start)
```

### 3.2 Three tiers

1. **Reference tokens** (`ref.*`): raw values with no meaning, for example `ref.apricot.300 = #F2A46E`, `ref.dusk.235 = #221B23`. Dusk steps are named by OKLCH lightness × 1000 (`ref.dusk.180` is the dark ground, `ref.dusk.985` the light message hover). Flattened tints (`ref.apricot.wash-dark`, `chip-dark`, …) are also reference values, so semantic tokens never hold raw hex. Only semantic tokens may reference this tier.
2. **Semantic tokens** (`color.*`, `font.*`, `type.*`, `space.*`, `radius.*`, `size.*`, `elevation.*`, `motion.*`): the tokens documented in section 2 and in the dimension table of 4.2.
3. **Component tokens** (`component.<name>.*`): aliases of semantic tokens for the components that define the shell: `rail`, `sidebar`, `category`, `channel-row`, `user-panel`, `chat-header`, `message`, `action-bar`, `mention`, `unread-divider`, `jump-bar`, `composer`, `member-list`, `member-row`, `status`, `badge`, `tooltip`, `context-menu`, `button`, `focus-ring`. Components read this tier first and the semantic tier for anything not listed.

### 3.3 Themes and naming

- **Themes are values, not names.** A colour token's `$value` is the dark value (dark is the default theme); its light value is in `$extensions["org.mellow.theme"].light`. Elevation tokens use the same extension. Aliases resolve within the active theme, so component tokens need no light value of their own.
- Source names are dot-separated, lowercase, kebab-case within a segment: `color.text.on-accent`, `component.channel-row.text-selected`.
- Names describe the role, never the hue: `color.danger.fill`, not `color.red`.
- Labels are sentence case (2.4). The `org.mellow.text-transform` typography extension stays available, but no token uses it since v0.15; strings are never baked in capitals.

| Platform | Transformation | Example for `color.text.on-accent` | Example for `component.channel-row.height` |
|---|---|---|---|
| GPUI | Field of `ThemeTokens` for themed values, otherwise a constant, path in snake case | `DARK_THEME.color_text_on_accent` | `COMPONENT_CHANNEL_ROW_HEIGHT` |
| Compose | Material slot when one exists (3.4), otherwise a camelCase property in `MellowTheme` | `MaterialTheme.colorScheme.onPrimary` | `MellowTheme.components.channelRow.height` |
| CSS | Custom property prefixed with `--mw-`, dots become dashes | `--mw-color-text-on-accent` | `--mw-component-channel-row-height` |

### 3.4 Platform mapping

#### GPUI (desktop)

The generator writes `crates/mellow-desktop/src/theme/tokens.rs`, plain Rust data with no GPUI type (ADR-0051), so it survives GPUI upgrades and its tests need no window:

- **Themed values** (colours as `0xRRGGBBAA`, shadows as `ShadowLayer` lists) are the fields of one `ThemeTokens` struct, with the constants `DARK_THEME` and `LIGHT_THEME`. The window's appearance picks one (`theme::ActiveTheme`) and switching theme swaps one reference. Generation fails if any other token differs per theme.
- **Everything else** is a constant named after its path in capitals (`component.channel-row.height` → `COMPONENT_CHANNEL_ROW_HEIGHT`): lengths in logical pixels (`f32`) that `theme::length` turns into rems, so the window's rem size is the zoom; numbers `f32`; font weights `u16`; families `&[&str]`; easings `[f32; 4]`; type styles `TypeToken`, whose `scales_with_chat_font` marks `type.message*` and `type.code`.
- **Durations are typed.** A duration that is, or aliases through, `motion.duration.*` is an `AnimationDuration`, which `theme::animation_duration` returns as zero under reduced motion (the OS setting: read by gpui-component at start and followed live on Linux, re-read whenever the window is activated on macOS and Windows); every other one is a `Delay` and keeps its value. Literal loop periods (Melli, typing dots) are delays: their reduced-motion form is drawn still.
- **Breakpoints** `BREAKPOINT_NAVIGATOR` (816), `BREAKPOINT_SIDE_SHEET` (1064) and `BREAKPOINT_SEARCH_SHEET` (1224) are summed from the pane tokens as the web client does (4.2).
- The same run writes `icons.rs`: an `IconName` enum with one variant per `design/icons/*.svg`, its asset path and its bytes (`include_bytes!` from `design/icons`), so a missing icon fails to compile. Figtree and Source Code Pro are embedded from `design/fonts` the same way.

#### Compose (Android, Material 3 Expressive)

The generator writes `MellowTokens.kt` containing the light and dark `ColorScheme`, the `Typography`, the `Shapes`, and an extended `MellowColors`/`MellowSpacing`/`MellowSizes`/`MellowComponents` object provided through a `CompositionLocal`. `MellowTheme { }` wraps `MaterialExpressiveTheme` (or `MaterialTheme` if the expressive theme is not available in the pinned version) with `motionScheme = MotionScheme.standard()`; the settle moments of 2.8 use `spring(motion.spring.settle-damping-ratio, motion.spring.settle-stiffness)`. Dynamic colour is off (section 9): the dusk neutrals are the brand.

| Material role | Mellow token |
|---|---|
| `primary` / `onPrimary` | `accent.fill` / `text.on-accent` |
| `primaryContainer` / `onPrimaryContainer` | `mention.chip-background` / `mention.chip-text` |
| `secondary` / `onSecondary` | `neutral.fill` / `text.on-neutral` |
| `secondaryContainer` / `onSecondaryContainer` (navigation indicator) | `state.selected` / `text.heading` |
| `tertiary` / `onTertiary` | `text.link` / `surface.chat` |
| `error` / `onError`, `errorContainer` / `onErrorContainer` | `danger.fill` / `text.on-danger` |
| `background`, `surfaceDim` / `onBackground` | `surface.sidebar` (the ground) / `text.normal` |
| `surface` / `onSurface` | `surface.chat` (the sheet) / `text.normal` |
| `onSurfaceVariant` | `text.muted` |
| `surfaceContainerLowest` | `surface.field` |
| `surfaceContainerLow` | `surface.sidebar-footer` |
| `surfaceContainer` | `surface.popover` |
| `surfaceContainerHigh` | `surface.input` |
| `surfaceContainerHighest`, `surfaceBright` | `state.selected` |
| `outline` / `outlineVariant` | `border.strong` / `border.divider` |
| `inverseSurface` / `inverseOnSurface` / `inversePrimary` | the other theme's `surface.chat` / `text.normal` / `accent.fill` |
| `scrim` | `scrim` |

Menus, tooltips and the message hover bar do not rely on Material defaults; they read `MellowTheme.components.*`. `Shapes`: `extraSmall = radius.xs`, `small = radius.sm`, `medium = radius.md`, `large = radius.lg`, `extraLarge = radius.xl`. Screens never contain raw `dp` values.

#### Admin web (CSS custom properties)

- `:root` holds the dark values, `@media (prefers-color-scheme: light)` and `[data-theme="light"]` hold the light values, `[data-theme="dark"]` forces dark.
- Every token becomes `--mw-<path>`; spacing and type sizes are emitted in `rem` (16 px base) so browser zoom works.
- Motion durations get `@media (prefers-reduced-motion: reduce)` overrides.
- Fonts are embedded as WOFF2 files served by the server binary, with `font-display: swap`.

### 3.5 Generator guarantees (acceptance criteria, not code)

- `cargo xtask tokens --check` fails if a generated file is stale. CI runs it.
- The generator re-computes every pair in `$extensions["org.mellow.contrast-pairs"]` in both themes and fails if any falls below its `minimum`.
- The generator fails if an alias does not resolve, if an alias cycle exists, or if a `color.*` token lacks a light value.
- The generator fails if any colour used as an accent has an OKLCH hue between 215° and 255° (principle 1.2).

---

## 4. Layout and information architecture

### 4.1 Mental model

```
Instance (chat.example.org)            ← account lives here
 ├─ Home: conversations (Messages)
 └─ Servers
     └─ Server "Rust Lyon"
         ├─ Category "General"
         │   ├─ #welcome
         │   └─ #general
         └─ Category "Projects"
             └─ #mellow
```

One client can be signed in to several instances. Discord has no equivalent, so Mellow adds the smallest possible thing: in the rail, each instance's servers follow a rail separator, and the first icon after it is the instance icon (a server-sized icon whose tooltip and accessible name give the domain). With one instance, nothing is added. Home merges conversations from all instances and labels each with its instance when more than one is connected.

### 4.2 Desktop (Slint)

Mellow keeps Discord's concepts and where people look for them, but not its silhouette (ADR-0022). The window is a dusk ground holding up to three cards, each inset by `size.sheet.inset`: the **navigator** (server strip, channel list, user card), the **sheet** (the conversation) and, on demand, the **side sheet** (members, a member's profile; later threads and pins). Every dimension below is a token.

#### Dimension table

| Element | Dimension | Token(s) |
|---|---|---|
| Window minimum / default | 480 × 560 / 1280 × 800 (or 80 % of the screen if smaller) | `size.window.*` |
| Navigator | Card with radius 16 on `surface.navigator`: server strip (72) beside the channel list (240), user card across both at the bottom | `component.navigator.*` |
| Server strip width | 72 | `size.rail.width`, `component.navigator.strip-width` |
| Rail icon | 48 × 48; circle at rest (radius 24), squircle radius 16 on hover, focus, selection | `size.rail.icon`, `component.rail.icon-radius-*` |
| Rail item gap / top padding | 8 / 12 | `size.rail.gap`, `size.rail.padding-top` |
| Rail pill | 8 wide (4 visible at the rail edge); 8 high unread, 20 hover (`unread.pill`), 40 selected (`accent.indicator`, apricot) | `component.rail.pill-*` |
| Rail separator | 32 × 2, centred | `size.rail.separator-*` |
| Mention badge | 16 high, min 16 wide, 3 px cut-out ring, bottom trailing corner of the icon | `component.badge.*` |
| Channel list width | 240 (resizable 240–360 on the web, 4.5) | `size.sidebar.*` |
| Sidebar header (server name) | 48 high, 16 horizontal padding, no line below (the ground continues) | `size.sidebar.header-height` |
| Category header | 24 high, 16 top margin, 8 padding, 12 px chevron, sentence case | `component.category.*` |
| Channel row | 32 high, 2 gap (34 pitch), 8 margin and 8 padding, radius 8, 20 px icon, 6 px icon gap, 15 px name | `component.channel-row.*` |
| Channel unread pill | 8 × 8 (4 visible) at the sidebar's leading edge | `component.channel-row.unread-pill-*` |
| User card | `size.dock.height` (56) high, `size.dock.margin` (8) from the navigator's bottom and sides, radius 12, `surface.sidebar-footer`, 8 padding, 36 px avatar, three 32 px buttons (microphone, headset, settings) | `size.dock.*`, `component.user-panel.*` |
| Sheet | The conversation card: inset 8 on every side; radius 16; full-bleed and square below 816 | `size.sheet.inset`, `component.sheet.*` |
| Chat header | 48 high, 16 padding, 24 px icons, inside the sheet, no line below | `size.chat.header-height` |
| Chat pane minimum width | 480 | `size.chat.min-width` |
| Message avatar | 40, inset 16 from the pane edge; text gutter 72; trailing padding 48 | `size.message.*`, `component.message.*` |
| Message row | 2 px top and bottom padding, 24 px line height | `component.message.padding-block`, `type.message` |
| Space between message groups | 20 by default (setting: 0, 4, 8, 16, 20, 24) | `component.message.group-gap` |
| Reply reference | 16 px avatar, 2 px spine from the avatar centre | `component.message.reply-*` |
| Hover action bar | 32 high, 32 px buttons, 20 px icons, offset 16 above the row top and 16 from the trailing edge | `component.action-bar.*` |
| Mention bar | 2 wide | `component.mention.bar-width` |
| Composer | Base row `size.dock.height` (56) high, `size.dock.margin` (8) from the sheet's bottom, grows upward to 50 % of the sheet; radius 16; 16 margin each side; the typing indicator's 24 px row sits above it | `size.dock.*`, `component.composer.*` |
| Jump bars | 32 high, radius 12 | `component.jump-bar.*` |
| Side sheet | 240 wide (resizable 240–320 on the web, 4.5), radius 16, `surface.navigator`; docked beside the sheet from 1064 px, over it below | `component.side-sheet.*`, `size.member-list.*` |
| Member group header | 40 high, label at the bottom, sentence case, count as a separate tabular number at the trailing end | `component.member-list.group-height` |
| Member row | 42 high, 2 gap, 8 margin and padding, 32 px avatar, radius 8, 15 px name | `component.member-row.*` |
| Status dot | 10 on 32 px avatars, 16 on 80 px avatars, 3 px ring | `component.status.*` |
| Column resize handle (web) | 24 wide (44 under a coarse pointer), over the 8 px gap and the leading edge of the next card (never the scrollbar edge before it); 2 px line centred on the gap, inset 16 from the cards' ends | `component.column-resize.*` |
| Profile card | 300 wide: the modal's identity column and the settings preview | `size.popover.profile-width` |
| Profile modal (web) | 720 wide (identity 300 + details 420), at least 440 high, at most the window less 16 on each side, radius 16; a bottom sheet 48 below the top below 752 px | `component.profile-modal.*` |
| Profile hover card (web) | 300 wide, 12 padding, radius 12, 56 px avatar, 8 from its name | `component.profile-hover-card.*` |
| Quick switcher / small dialog | 570 / 440 wide | `size.dialog.*` |
| Tooltip | max 190 wide, 8 × 12 padding, 5 px arrow | `component.tooltip.*` |
| Context menu | 188–320 wide, radius 12, 6 padding, 32 px items with radius 6 (concentric) | `component.context-menu.*` |

#### Breakpoints

The navigator needs 8 + 312 + 8 px beside a sheet of at least 480 px plus its trailing 8: 816 px. A docked side sheet adds 240 + 8: 1064 px. Both are computed from the tokens.

| Window width | Layout |
|---|---|
| ≥ 1064 | Navigator + sheet; the side sheet docks beside the sheet when opened (member button or `Ctrl+U`, remembered per server; closed by default) |
| 816–1063 | Navigator + sheet; the side sheet slides over the sheet's trailing side, with a scrim |
| 480–815 | The sheet alone, full-bleed; the navigator opens as a drawer from the leading edge (header button, or `F6` into the navigation regions); the side sheet covers the sheet |

#### Layout (≥ 1064, side sheet open, dark)

```
 8      72          240         8                flexible (≥ 480)                  8      240       8
┌──────────────────────────────────────────────────────────────────────────────────────────────────┐
│ ╭─────────────────────────────╮ ╭─────────────────────────────────────────────╮ ╭──────────────╮ │
│ │ (M)  │ Rust Lyon         ⌄  │ │ # général │ Parle de tout…  [Aller à… Ctrl K] ☰│ │ Membres    ✕ │ │
│ │ ──── │                      │ │                                             │ │              │ │
│ │▌(RL) │ ⌄ Général         +  │ │ (A) Ana  Aujourd'hui à 14:02                │ │ Modération 2 │ │
│ │ (LC) │   # bienvenue        │ │     Quelqu'un a testé Slint sous Wayland ?  │ │ (A) Ana      │ │
│ │ (SF)②│ ▌ # général          │ │ ──────────────────────────────── (Nouveau)  │ │ (L) Léo  ◐   │ │
│ │  +   │   # hors-sujet       │ │▌(Z) Zoé  Aujourd'hui à 14:33     [↩ ⧉ ⋯]    │ │              │ │
│ │      │ ⌄ Projets            │ │▌    @Paul tu peux relire la PR… ?           │ │ En ligne   4 │ │
│ │      │ ▪ # mellow        ①  │ │  ••• Léo écrit…                             │ │ (P) Paul     │ │
│ │ ╭─────────────────────────╮ │ │ ╭─────────────────────────────────────────╮ │ │              │ │ 56
│ │ │(P) Paul Carouge  🎙 🎧 ⚙ │ │ │ │ ⊕  Écrire dans #général                 │ │ │              │ │
│ │ ╰─────────────────────────╯ │ │ ╰─────────────────────────────────────────╯ │ │              │ │
│ ╰─────────────────────────────╯ ╰─────────────────────────────────────────────╯ ╰──────────────╯ │ 8 + 8
└──────────────────────────────────────────────────────────────────────────────────────────────────┘
  navigator (surface.navigator)        the sheet (surface.chat)                     side sheet
```

Legend:

- `(M)` is Home with Melli; the separator below it is the strip separator.
- In the server strip, `▌` is the tall selected pill (40, apricot) and the unread pill is 8 (`unread.pill`). `②` is a red mention badge.
- In the channel list, `▌` is the selected row (`state.selected`, heading text), `▪` the channel unread pill, `①` a mention badge. Category labels are sentence case.
- `(Nouveau)` is the apricot "New" pill at the trailing end of the apricot unread divider; `▌` in the chat marks the 2 px apricot mention bar.
- `[↩ ⧉ ⋯]` is the hover action bar (Reply, Copy text, More; Edit replaces Reply on your own messages, see 5.4).
- The header holds the channel icon and name (`type.heading-md`), a 1 × 24 divider, the topic (`type.body`, `text.muted`, single line), the "Aller à… Ctrl K" button that opens the quick switcher (5.10), and the member button that opens or closes the side sheet.
- The user card and the composer's base row line up: same height (`size.dock.height`), same gap to the bottom of their card (`size.dock.margin`), cards with the same inset. The typing indicator sits above the composer.

**When the composer grows** (several lines, a reply bar, an attachment tray), it grows upward from its base row: the base row keeps `size.dock.height` and stays aligned with the user card; only the composer's top edge moves, and the message list above it shrinks. The user card never grows with it. On desktop the base row is the field's last line with the attach button; on the web it is the same, laid out with `align-items: end`.

Below 816 px the sheet is full-bleed (no inset, no radius) and the navigator opens as a drawer: the same card, full height, over a scrim. The side sheet then covers the sheet from the trailing edge.

#### Connection dock

Discord shows voice connection status in a panel directly above the user panel. Mellow uses the same slot (a card like the user card, `surface.sidebar-footer`, directly above it inside the navigator) for connection and sync status (section 5.2). Web (v0.30): the slot holds the voice panel while voice is connecting, connected or reconnecting, or after a voice problem (5.3); the gateway's own connection keeps its banner at the top of the window.

#### Density

Cozy (default): avatar, author and timestamp on the first message of a group; following messages aligned on the 72 px gutter, with their time shown in the gutter on hover and focus. Compact: one line per message, timestamp in a 56 px column starting at 16 px, author inline, wrapped lines indented to the 72 px gutter, avatars hidden unless "Show avatars in compact mode" is on. Both are set in Appearance settings, as on Discord.

#### Window chrome (desktop, GPUI)

The desktop window has no grey system title bar on Linux and Windows: the dusk ground (`color.surface.rail`) runs to the window's top edge, and a **title band** of that ground above the cards moves the window and holds its three buttons, as Discord and Zed do. macOS keeps its transparent title bar with the traffic lights in the same 32 px band.

| Element | Dimension and states | Token(s) |
|---|---|---|
| Title band | 32 high, full width, above the cards (which then start right under it, as on macOS); dragging moves the window (after 3 px, so a shaky click stays a click), a double click maximises or restores it, a right click opens the system's window menu where there is one | `component.window-chrome.band-height` |
| Buttons | Minimise (`minus`), Maximise (`square`) or Restore (`copy-outline`) while maximised, Close (`x`), Phosphor **Bold** at 16 px, at the band's trailing end; each target 44 wide and the band's full height (a pointer pushed to the top of a maximised window still hits it), its visible pill 24 high, radius 8, 2 px inset, the last pill 8 px from the edge; when the window's trailing edge touches the screen (maximised, tiled), Close's target runs to the edge | `component.window-chrome.button-*`, `icon-size`, `band-padding-end` |
| Button states | Rest: icon `text.secondary` on the ground. Hover: `state.hover` pill, icon `text.heading`. Pressed: `state.selected`. Close under the pointer: `danger.fill` pill, icon `text.on-danger`; pressed `danger.fill-hover`. Keyboard focus: the 2 px focus ring around the pill (7.2). Colours ease with `motion.duration.fast` | `component.window-chrome.icon*`, `background-*`, `close-*` |
| Floating frame (Linux) | A 12 px transparent margin around the window holds the shadow and the resize grips; the window has `radius.lg` corners (the cards' radius, 8 px out), a 1 px `border.divider` outline and the `elevation.window` shadow | `component.window-chrome.frame-*` |
| Resize grips (Linux) | The margin on each edge, and an 18 px square at each corner; the pointer shows the matching resize cursor | `component.window-chrome.frame-inset` |

- **Tiling.** An edge that is tiled (snapped to the screen side or a tiling layout) loses its margin, its grip, its outline and its rounded corners; any tiled edge removes the shadow. Maximised and full-screen windows are tiled on every edge, so they show the ground edge to edge. Full screen also hides the band.
- **System decorations win.** If the system draws its own frame (a Wayland compositor that insists on server-side decorations, X11 without a compositor), Mellow shows neither its band nor its buttons nor its shadow: the window looks as before, never with two title bars.
- **Windows** keeps its own frame, shadow and rounded corners; Mellow hides the system title bar and marks its band and buttons for the system (drag, minimise, maximise, close), so snapping, the window menu and Snap Layouts on the maximise button keep working.
- **Layers stay under the band.** Dialogs, scrims, drawers, the quick switcher, the media viewer and menus cover only the content: inside the frame and under the band, which keeps moving, minimising and closing the window while they are open. Their bottom corners, and those of any fill reaching them (the full-bleed sheet, the settings sheet, the call view), follow a floating window's rounding.
- **Close** closes the window, exactly like the system's button: Mellow keeps running in the background unless that setting is off (ADR-0056).
- **Names.** The buttons are named "Réduire", "Agrandir" or "Restaurer", "Fermer" / "Minimise", "Maximise" or "Restore", "Close" (`desktop.*Window` in the catalogue), reachable with Tab after the window's content.

### 4.3 Android (Compose, adaptive)

Android follows Discord's mobile navigation model, built with Material 3 Expressive components and Mellow tokens.

Top-level tabs (a Material `NavigationBar`, shown while the channel panel is open and hidden in chat, as on Discord mobile):

| Tab | Content |
|---|---|
| Servers | Server rail and channel list, with the chat panel on top |
| Messages | Conversations from all connected instances, with a "New message" extended FAB |
| Notifications | Recent mentions and replies across instances |
| You | Profile, status, settings, instances |

#### Compact width (< 600 dp, phones): three sliding panels

```
Channel panel open             Chat (centre)                 Members open
┌────┬───────────────┬──┐     ┌───────────────────────────┐ ┌──┬───────────────────┐
│(M) │ Rust Lyon   ⌄ │ C│     │ ☰  # general         [M]  │ │ C│ MODERATORS — 2    │
│────│ ⌄ GENERAL     │ h│     │                           │ │ h│ (A) Ana           │
│▌RL │   # welcome   │ a│     │ (A) Ana  14:02            │ │ a│ ONLINE — 12       │
│ MB │ ▌ # general   │ t│     │     Has anyone tried…     │ │ t│ (P) Paul          │
│ XY │   # mellow ③  │  │     │ ──────────────── [NEW] ── │ │  │                   │
│ +  │               │  │     │▌(L) Léo  14:33            │ │  │                   │
│    │ (P) Paul   ⚙  │  │     │ ┌───────────────────────┐ │ │  │                   │
├────┴───────────────┴──┤     │ │ ⊕ Message #general  ➤ │ │ │  │                   │
│Servers Msgs Notifs You │     │ └───────────────────────┘ │ │  │                   │
└────────────────────────┘     └───────────────────────────┘ └──┴───────────────────┘
   56 dp of chat stays visible                                  56 dp of chat stays visible
```

("Msgs" and "Notifs" abbreviate the Messages and Notifications tabs in the sketch only.)

- The three panels are one horizontal surface with three anchors (channel panel, chat, members), built with `Modifier.anchoredDraggable` and the theme's spring. A horizontal drag anywhere in the chat moves it: drag right to reveal the rail and channel list, drag left to reveal the member list. When a side panel is open, `size.mobile.panel-peek` (56 dp) of the chat stays visible and tapping it returns to the chat.
- Tapping a channel slides the chat back to the centre and hides the tab bar so the composer has room.
- Every gesture has a button: the top app bar has "Channels" (leading) and "Members" (trailing) icon buttons, and TalkBack users get the same actions as custom accessibility actions on the chat pane.
- Back (including predictive back): from chat, back reveals the channel panel; from the member panel, back returns to the chat; from the channel panel, back leaves the app or returns to the previous tab. This matches Discord mobile and keeps the system back gesture coherent with the drag direction.
- Rows are 48 dp (`size.mobile.row-height`) with a 40 dp visible highlight, so every target meets 48 dp while keeping Discord's look. The rail keeps 72 dp width and 48 dp icons.
- The composer sits above the keyboard with correct IME insets; the app is edge-to-edge with system bar insets handled. On phones the send button is always visible.
- Message actions: long-press opens a `ModalBottomSheet` with Reply, Edit (own), Copy text, Mark unread, Copy message link, Delete. The same actions are TalkBack custom actions. Swipe-to-reply is not used, because horizontal drags belong to the panels.
- Expressive moment, one per screen: the selected server icon morphs from circle to squircle with `MaterialShapes`/`Morph` and the expressive spring, the Android expression of Discord's signature interaction. `LoadingIndicator` shows attachment upload progress on the send button.

#### Medium width (600–839 dp, foldables in portrait, small tablets)

- The rail and channel list are persistent on the leading side, the chat fills the rest; the tab bar sits at the bottom of the leading column.
- The member list opens from the trailing edge with the same drag and button as on phones.

#### Expanded and larger (≥ 840 dp, tablets, foldables in landscape, ChromeOS)

- Rail, channel list and chat are persistent; from 1200 dp the member list is a supporting pane shown by default and togglable.
- Book posture on foldables: the pane split follows the hinge so no content sits on the fold.

#### Push notifications

- One notification channel group per instance, each with channels "Direct messages", "Mentions and replies", "Other messages" (off by default) and "Connection problems" (low importance).
- `MessagingStyle` with the sender's avatar, conversation title `#general · Rust Lyon` or the conversation name, inline reply and "Mark as read" actions.
- Lock screen: content hidden by default ("New message from Ana") until the user allows previews in settings, a privacy choice for a self-hosted product.
- The first time a user signs in, Mellow explains notifications before showing the Android 13+ permission prompt. If permission is denied, You → Notifications shows "Notifications are off for Mellow. You won't hear about mentions or messages." with "Open Android settings".

### 4.5 Web client (Svelte)

The web client ([ADR-0019](docs/adr/0019-web-client-served-by-the-server-binary.md), `web/`) is the desktop shell in a browser, for people who join from a link or a phone until the Android app ships. It reuses everything above: the dimension table, the tokens (as `--mw-*` custom properties and Tailwind classes generated from `design/tokens.json`), the Phosphor icons of the desktop client and the copy of section 8. It has no instance address field: it talks to the instance that served it and names it ("Sign in to chat.example.org.").

| Window width | Layout |
|---|---|
| ≥ 1064 | As on desktop: navigator, sheet, and the side sheet docked when opened |
| 816–1063 | Navigator and sheet; the side sheet opens over the sheet from the trailing edge, with a scrim |
| < 816 (phones included) | The sheet alone; an "Open servers and channels" button (`list` icon) at the leading end of the chat header opens the navigator as a drawer from the leading edge, leaving `size.mobile.panel-peek` of the sheet visible; choosing a channel closes it and focuses the composer. The chat header then keeps the drawer key, the name (all the room left, so "#general" is whole at 320 px), search's magnifier, the member toggle and **More options** (« Plus d'options », `dots-three`), a menu holding "Aller à…" (`compass`, `Ctrl K`), "Messages épinglés", "Ajouter des amis au groupe" in a group and "Paramètres du salon" for those who may (design pass H1, 2026-11-05); the unread bar shows only its count there ("12 nouveaux"), the whole sentence kept for screen readers. Where the window cannot hold the strip, the full channel list and the peek (below 368 px), the channel list gives up width and truncates, never its trailing controls |

```
Phone (< 816)                     Drawer open
┌─────────────────────────────┐   ┌──────┬──────────────┬────┐
│ ☰  # general           [M]  │   │ (M)  │ Rust Lyon  ⌄ │░░░░│
│                             │   │ ──── │ ⌄ GENERAL    │░░░░│
│ (#) Welcome to #general     │   │▌(RL) │ ▌# general   │░░░░│
│ (A) Ana  Today at 14:02     │   │  +   │              │░░░░│
│     Has anyone tried…       │   │      │ (P) Paul  ⇥  │░░░░│
│ ┌─────────────────────────┐ │   └──────┴──────────────┴────┘
│ │ Message #general      ➤ │ │     drawer = rail + sidebar, scrim
│ └─────────────────────────┘ │
│ Ana is typing…              │
└─────────────────────────────┘
```

- Breakpoints are computed from the pane width tokens, as on desktop, so they follow the tokens. They hold from 320 px phones to 1920 px screens, in phone landscape (740 to 844 × 360 to 390: the navigator layout from 816 px; with a side notch the shell's insets narrow it, and the wide settings sheets and side sheet grow their inset to the safe area) and with text at 200 %; no Tailwind screen breakpoint (`sm`, `md`…) is used, since none matches the tokens.
- Window edges: the page runs under notches, rounded corners, the installed app's status bar and the home indicator (`viewport-fit=cover`), so the ground colours them; the shell, the navigator drawer, the full-window members sheets (server and group), the phone settings and the bottom sheets pad themselves by `env(safe-area-inset-*)` (zero on screens without such areas).
- Soft keyboard: `interactive-widget=resizes-content` makes the keyboard shrink the layout in Chrome and Firefox on Android, so the shell (`100dvh`) shrinks, the message list stays on the latest message and the composer sits right above the keyboard. Dialogs and the quick switcher are sized in `dvh` for the same reason.
- Menus opened from a button (a message's More, a friend's More) open under it, or above it when the window has no room below (`menu-placement.ts`); pickers and panels already keep within the window, and become bottom sheets on phones.
- Installable app: the server serves `manifest.webmanifest` (name and short name "Mellow", `id`, `start_url` and `scope` `/`, `standalone`, the ground `color.surface.rail` of the dark theme as theme and background colour, icons of 2.10), and `index.html` carries one `theme-color` per colour scheme, so an installed window's title bar is the ground it frames. All of it is generated by `cargo xtask tokens`. There is no service worker: Chrome installs without one, nothing personal can be cached, and an installed window always loads the client the server currently serves. No install banner either: Chrome, Edge and Android Chrome offer installation in their own interface.
- **Resizable columns** (`ColumnResizeHandle.svelte`, `column-widths.ts`): in the navigator layout, the gap after the navigator resizes the channel list (`size.sidebar.width-min` to `-max`, 240–360) and the gap before a docked side sheet resizes it: the members (`size.member-list.*`, 240–320) or the search results (`component.search.panel-width` to `panel-width-max`, 400–560), each width kept apart. The overlays and drawers keep their token widths. The handle is `component.column-resize.hit-width` (24 px, `size.hit.web-min` under a coarse pointer) over the gap and the leading 16 px (36 px under a coarse pointer) of the card after it, the conversation or the side sheet, whose leading edge holds no control and no scrollbar; it never covers the trailing edge of the card before it, where the channel list's and the message list's scrollbars run. The line stays centred on the gap; at rest only the `col-resize` cursor says it moves; a `component.column-resize.line-width` line, inset by the cards' radius, shows on hover (`line-hover`, `border.strong`, 5.27:1 on the ground in dark, 3.30:1 in light), while dragging (`line-active`, apricot: "you, now") and on keyboard focus (`line-focus`, which replaces the focus ring). It is a WAI-ARIA window splitter: `role="separator"`, `aria-orientation="vertical"`, `aria-controls` on its column, `aria-valuenow/min/max` in CSS pixels with "280 pixels wide" / "280 pixels de large" as value text, named "Resize the channel list" / "Redimensionner la colonne des salons" (members: "…the member list" / "…la colonne des membres"; results: "…the search results" / "…la colonne des résultats"). Left and Right move the edge by `component.column-resize.keyboard-step` (16 px) in the direction pressed, Home and End go to the narrowest and widest, a double-click puts the default back (today the narrowest), Esc during a drag puts back the widths remembered before it (the reader's own, not the ones fitted to a narrow window); a column that closes mid-drag ends the drag. The pointer is captured, so a drag follows outside the handle; only the column's width custom property changes while dragging, no transition. Widths are remembered on this device (`localStorage`, `mellow.column-widths`: read, checked and clamped on the way in) and fitted to the window on every resize: the room left beside the strip, a 480 px conversation and the four insets goes first to the channel list, then to the side sheet, which gives way first down to its minimum. The breakpoints stay computed from the minimum widths, so the drawers take over at 816 px and the side sheet becomes an overlay below 1 064 px (results 1 224 px) whatever the reader chose; widening the window again brings the chosen widths back.
- Under a coarse pointer (`@media (pointer: coarse)`), rows, header and hover-bar buttons, menu items and inline links grow to `size.hit.web-min` (44 px), and the composer shows a send button (`paper-plane-right`), as on Android; with a mouse the composer keeps Discord's Enter-to-send without a button.
- Dialogs and drawers are native modal `<dialog>` elements: the page behind is inert, Esc and the scrim close them (dialogs not while busy), focus returns to the control that opened them; a drawer opened by a tap or a click gives it back without the keyboard's ring (`focusVisible: false`). The server menu uses the popover API (light dismiss, Esc), with focus returning to the header; the profile modal is a modal `<dialog>` and the profile hover card a `popover="manual"` (5.7.1, 5.7.2).
- The message list has one Tab stop: `Up`/`Down`/`Home`/`End` move between messages, and the focused message shows its hover bar, so every action is reachable by keyboard and by tap. New messages from others are announced through a polite live region; action errors through an alert.
- Message text is rendered as Discord's Markdown (5.4) by a parser of its own (`markdown.ts`, a typed tree rendered element by element, never as HTML): bold, italic, underline, strikethrough, inline code, fenced code blocks (language kept, no highlighting), `>` and `>>>` quotes, `||spoilers||` (a button, "Spoiler, select to reveal", that gives way to the text and moves focus to it; `component.message.spoiler-*`), headings `#` to `###`, subtext `-# ` (`type.message-subtext`, `text.muted`), `-`/`*` and numbered `1.`/`1)` lists (an `<ol>` from the first item's number, markers in tabular figures with room for the last number's digits, so "10." never hangs into the gutter), one level of nesting by two spaces or a tab (hollow bullets), masked links `[text](url)` (destination in the tooltip, no confirmation dialog yet) and bare URLs, backslash escapes. Only `http:` and `https:` become links, opened in a new tab with `rel="noopener noreferrer"`. Mentions are never read inside code. Code blocks (v0.48) carry "Copy code" and fold past 20 lines (5.4, "Message body rendering"). Lists, subtext and nesting: design pass WP5 (`docs/design/web-markdown-lists-and-subtext.md`).
- User settings (5.9) open from the user panel's gear button ("User settings"), as on desktop; "Sign out" is the last item of their navigation.
- Attachments (5.4, 5.5): images open the picture viewer (6.76), with a fit / actual size toggle instead of zoom steps and no swipe; an image that fails to load becomes its download card instead of "Couldn't load this image."; no upload progress percentage (the tray says "Uploading…"), no "Add a description" or "Mark as spoiler" yet.
- Server settings follow 5.8 ([design/web-server-settings.md](docs/design/web-server-settings.md)); channel settings are not there yet.
- Mentions are found by the server with the client's rule (`Message.mention_ids`, and `Message.mention_role_ids` for roles and `@everyone`, ADR-0040) and counted in `Ready.channel_unreads` for the red badges; the client still reads names itself to draw chips, and to highlight messages written before the server found mentions ([design/web-dusk-navigator.md](docs/design/web-dusk-navigator.md)).

### 4.4 Admin web UI (server-rendered HTML + htmx)

Purpose: instance administrators check health and manage users, servers, invites and settings. Usage is occasional, often from a laptop, sometimes from a phone. The layout reuses Discord's settings screen, so admins recognise it: a navigation column on `surface.sidebar` and content on `surface.chat`, with the same palette, font and sentence-case section labels.

```
Wide (≥ 960 px)                                   Narrow (< 960 px)
┌──────────────┬───────────────────────────────┐  ┌──────────────────────────┐
│ (M) chat.ex… │ Overview                      │  │ (M) chat.ex.org   Menu ⌄ │
│ INSTANCE     │                               │  │ Overview                 │
│ Overview   ▌ │ ┌────────┐┌────────┐┌────────┐│  │ ┌──────────────────────┐ │
│ Users        │ │Healthy ││Users   ││Storage ││  │ │ Healthy              │ │
│ Servers      │ │v0.4.1  ││1,204   ││12/50 GB││  │ └──────────────────────┘ │
│ Invites      │ └────────┘└────────┘└────────┘│  │ ┌──────────────────────┐ │
│ MAINTENANCE  │ RECENT SIGN-UPS               │  │ │ Users 1,204          │ │
│ Storage      │ ┌───────────────────────────┐ │  │ └──────────────────────┘ │
│ Backups      │ │ table                     │ │  │ ...                      │
│ Updates      │ └───────────────────────────┘ │  │                          │
│ Settings     │                               │  │                          │
│ Paul · Sign out                              │  │                          │
└──────────────┴───────────────────────────────┘  └──────────────────────────┘
```

- Navigation items look like Discord settings items (`type.body-lg`, `radius.sm`, `state.hover`/`state.selected`) but are 44 px high, the web target minimum. Section labels use `type.category`.
- Content is capped at 740 px for forms (Discord's settings width) and 1120 px for tables. Under 960 px the navigation becomes a `<details>` disclosure menu in the header.
- Every page works without JavaScript for reading (plain links and forms); htmx enhances searching, pagination, inline actions and the health refresh.
- The health summary refreshes every 15 s with `hx-trigger="every 15s"` only while the page is visible.
- Destructive actions use a native `<dialog>` with the confirmation pattern in section 8, and a server-side confirmation page when JavaScript is off. Primary buttons are apricot, destructive buttons red, as everywhere else.

---

## 5. Key screens and states

Common state rules for every screen:

- **Loading**: static skeletons shaped like the real content, shown after `motion.delay.skeleton` (shorter loads show nothing, to avoid flicker). Never a lone centred spinner.
- **Empty**: a short title, one sentence that explains, one action.
- **Error**: what happened, why if known, what to do, and a retry action. Errors keep any content already loaded visible.
- **Offline**: cached content stays readable; actions that need the network are disabled with a reason; messages typed offline are queued.
- **Reconnecting**: shown in the connection dock (desktop) or a slim banner under the top app bar (Android), never as a modal.

### 5.1 Instance connect, sign in, register

Flow: Welcome → Instance address → Instance card → Sign in or Create account → (first server or invite) → Home.

All steps use one centred card (480 px wide, `surface.chat`, `radius.xl`, `space.xl` padding, `elevation.high` in light) on the ground (`surface.rail`). This is the one screen where Melli is the hero: Melli sits above the title at `component.auth-card.melli-size` (96 px), animated in its current state (`connecting` while the instance is checked, `connection-lost` when it cannot be reached, otherwise `idle`), half outside the card's top edge so the card and the cloud read as one object. Titles use `type.heading-xl`, field labels `type.category` (sentence case). The card opens with the dialog transition (2.8); nothing else moves.

**Welcome (first run)**: title "Chat that you can host yourself." One sentence: "Connect to a Mellow instance to sign in or create an account." Primary button "Connect to an instance". Link button "I have an invite link".

**Instance address**: one field "Instance address", placeholder `chat.example.org`. We accept full URLs and strip the scheme and path. Primary button "Continue".

| State | Presentation |
|---|---|
| Checking | Button shows a progress indicator and the label "Checking chat.example.org…"; field stays editable; "Cancel" appears |
| Not reachable | Field error: "We couldn't reach chat.example.org. Check the address, or try again if your connection is down." |
| Not a Mellow instance | "chat.example.org is online but doesn't look like a Mellow instance. Check the address with the person who invited you." |
| Incompatible version | "chat.example.org runs Mellow 0.3. This app needs 0.5 or later. Ask the instance admin to update." |
| Certificate problem | "The security certificate of chat.example.org isn't valid, so we didn't connect. The instance admin needs to fix it." No bypass in the MVP (section 9). |
| Offline | Field disabled, info banner: "You're offline. Connect to the internet to add an instance." |

**Instance card**: icon (circle, as a server), name, description, member count if public, registration mode ("Open to everyone", "Invite only", "Registrations closed"), link to rules. Actions: "Sign in" (primary when the account likely exists), "Create account".

**Sign in**: "Username or email", "Password" (show/hide toggle with accessible label "Show password"), primary "Sign in", link "Forgot your password?" (only when the instance has email configured).

| State | Copy |
|---|---|
| Wrong credentials | "That username and password don't match. Check them and try again." |
| Rate limited | "Too many attempts. You can try again in 5 minutes." (time from the server) |
| Account suspended | "This account is suspended on chat.example.org. Contact the instance admin if you think this is a mistake." |
| Empty or malformed field (web) | Under the field, with `warning-circle` in `text.danger`, the field edged in `text.danger`: "Enter your username or email.", "Enter your password." (register: "Enter your email.", "Enter an email address, like ana@example.org.", "Choose a username.", "Choose a password."); the form has `novalidate`, so the browser's bubble never shows, and focus goes to the first field to fix |
| Session ended (web) | The session expired or was revoked elsewhere: the subtitle becomes the "Session expired" sentence of 5.2, read as an alert; the card's "Sign in" is the action |

Web (design pass WP7, [docs/design/web-connection-and-sign-in-states.md](docs/design/web-connection-and-sign-in-states.md)): `auth-card.melli-size` sizes the cloud itself (its box is 256/164 of it); the cloud stands above the card's top edge and its shadow falls on the card, and Melli shows `connecting` while the form is sent.

**Create account**: username (live availability check after 400 ms idle: "Available" in `text.positive` with an icon, or "Taken. Try another one."), display name (optional, "Shown to others. You can change it later."), email (if required), password with its requirements listed up front ("At least 12 characters"), invite code (prefilled from an invite link, shown only when invite-only), and a checkbox "I agree to the rules of chat.example.org" when the instance has rules. Primary "Create account".

**Adding another instance**: the `+` at the bottom of the rail opens a menu: "Create a server", "Join with an invite", "Connect another instance". The connect flow is the same, in a dialog on desktop and full screen on Android.

### 5.2 Server strip (the rail)

The rail is now the **server strip** inside the navigator card (4.2): same items, sizes, pills and badges, on `surface.navigator` instead of a column of its own.

Contents, top to bottom: Home (Mellow mark; mention badge aggregating conversations from all instances), unread conversations as avatars (as on Discord, shown only while unread), rail separator, the servers of the first instance, then for each further instance a separator, its instance icon and its servers, then `+` (add). The `+` is neutral (owner decision, 2026-11-05): `rail.add-icon` (`text.secondary`) on the initials circle, and on hover and focus the squircle in `state.selected` with `text.heading`, as servers without artwork; its name and tooltip are "Add a server". Discord's green add key was the rail's last Discord tell.

| Element state | Presentation |
|---|---|
| Rest | Server artwork in a 48 px circle; servers without artwork show initials in `text.normal` on `surface.chat` |
| Hover / focus | Settle into the squircle (radius 16, `motion.duration.settle`, settle curve); icons without artwork switch to `state.selected` with `text.heading`; pill grows to 20; tooltip with the server name (and instance when ≥ 2) appears immediately, to the trailing side |
| Unread messages | Pill 8 high |
| Mentions | Red badge with the count (`danger.fill`, `text.on-danger`, 3 px ring of `surface.rail`) at the bottom trailing corner; "99+" beyond 99; also unread pill |
| Selected | Squircle, apricot pill 40 high (`component.rail.pill-color-selected`); icons without artwork stay on `state.selected` |
| Home selected | Squircle on `accent.fill` behind Melli, apricot pill 40 |
| Home states | At rest Home is Melli alone on the rail, with no fill; hover, focus and selection fill it apricot and switch Melli's marks to ink. Melli shows `connection-lost` while reconnecting, `connecting` while connecting, `do-not-disturb` while your status is Do not disturb (web), `notification` while a conversation or a mention is unread, otherwise `idle` (2.10); each alert plays the chime once (web). The pill and the accessible name ("Direct messages, unread") still carry unread on their own; the connection notice says what the connection is doing |
| Muted server | No unread pill; mention badges still show, because direct mentions are never muted. Web (v0.28): its accessible name gains ", muted" |
| Instance offline | Its icons are shown at 60 % opacity with a tooltip "chat.example.org is unreachable. Showing saved messages." and the instance icon gets an offline status dot |
| Loading (first sync) | Static circle skeletons for the expected number of servers |
| Empty (no servers) | Only Home and `+`; Home shows the empty state in 5.6 |

Reordering: drag and drop with the pointer, `Ctrl+Shift+Up/Down` with the keyboard, "Move up"/"Move down" in the context menu. Server folders are out of scope for the MVP.

**Create a server (web, v0.24)**: the `+` opens one dialog, `size.dialog.medium-width` wide: a form column (the icon at 80 px with "Upload icon", which opens the crop dialog of 6.54, and "Remove icon"; "Server name"; "Start with", five radio rows of 6.55 named Friends, Community, Study group, Gaming and Blank, each described by the channels it brings) beside a live preview (6.56) that follows the name, the icon and the template as they change; below 2 × `server-preview.width` of room the preview wraps under the form. The title and body are left-aligned over the left-aligned form, as in the poll and forward dialogs, and "Upload icon" (ghost) is pulled by its inline padding so its label lines up with the icon above it (WP8 of the 2026-11 design pass). Templates are lists of categories and text channels in the interface's language, sent as `initial_categories`; Blank still gives "Text channels" with "general". The server opens on its first channel; the icon is sent once the server exists, and if it is refused the dialog says so ("Rust Lyon was created, but its icon couldn't be saved: … Add it from Server settings.") with only Close left.

Server context menu (right-click, `Shift+F10`): Mark as read, Invite people, Mute server, Notification settings, Server settings, Copy server link, Leave server (danger, last, separated). Web (v0.23): Invite people, Server settings, Copy server ID, Leave server, for that server without opening it; also on a long press, and beside the icon from the keyboard.

**Connection dock** (desktop, above the user panel) and slim banner (Android):

| State | Copy |
|---|---|
| Connected | Hidden |
| Reconnecting | "Reconnecting to chat.example.org…" with a small progress indicator; after 30 s: "Still trying to reconnect. Messages you send will wait until you're back." with "Retry now" |
| Offline (device) | "You're offline. Showing saved messages." |
| Back online | "Back online" for 2 s, then hidden; missed messages are fetched and the unread divider marks them |
| Session expired | "Your session on chat.example.org has ended. Sign in again to keep chatting." with "Sign in" |

Web: the connection dock is the notice bar at the top of the window (6.37). Offline (the browser's own `online` state, ahead of the gateway) and reconnecting are amber; "Retry now" is the bar's ink as a fill, its focus ring inside; "Back online" is `positive.wash` with `text.positive` and `check`, never Discord's green fill, and follows only a lost connection. Session expired is said on the sign-in card (5.1), since the session's data goes with it. On phones (< 816 px) the notification invitation is one 48 px row: "Notifications are off", "Turn on", close, the full sentence kept as its accessible name ([docs/design/web-connection-and-sign-in-states.md](docs/design/web-connection-and-sign-in-states.md)).

### 5.3 Channel sidebar

Header (48 px): server name (`type.heading-md`, `text.heading`) with a chevron opening the server menu (Invite people, Server settings, Create channel, Create category, Notification settings, Mark as read, Leave server). Then categories and channels, then the connection dock and the user panel.

**Invite people (web, v0.25)**: opening the dialog creates an invite with the default limits (7 days, no use limit, as on Discord). The code sits in a well (`component.invite.code-*`: `surface.field`, 1 px `border.divider`, `radius.md`), centred, in `type.invite-code` with its dashes in `text.muted`; it never wraps: its size is the smaller of the token and the well's width divided by `component.invite.code-width-in-em`. A click on it selects the whole code; screen readers hear "Invite code: A E 8 C, 7 8 A 9, K 2 Q F". "Copy code" (primary, full width, focused on opening) turns into "Copied" for `motion.delay.copied-label` (and stays under reduced motion); "Invite code copied" is read out. Under it, one sentence in `text.secondary` says what the invite allows. "Change expiry and uses" is a disclosure (`aria-expanded`, a caret) that shows "Expire after" (30 minutes, 1 hour, 6 hours, 12 hours, 1 day, 7 days, 30 days, Never) and "Maximum uses" (No limit, 1, 5, 10, 25, 50, 100 uses) as native selects (6.57), "The current code keeps working until it expires." and "Create a new code" (secondary). The new code replaces the shown one and is read out ("New invite code: …"). States: creating ("Creating an invite…" inside the well, which keeps its height), failed (the error under the dialog and "Try again" in the well), a new code refused (the old code stays with the error).

| Row | Presentation |
|---|---|
| Read channel | `#` icon and name in `text.muted` |
| Hover | `state.hover` background, `text.normal` |
| Unread channel | Name and icon in `text.heading`, unread pill at the sidebar edge |
| Channel with mentions | As unread, plus a red count badge at the trailing end |
| Selected | `state.selected` background, `text.heading` |
| Muted | `text.channel-muted`, no unread pill or heading colour; mention badges still show. Web (v0.28): a 16 px bell-slash after the name (`component.channel-row.muted-*`) and ", muted" in its accessible name, so colour is not the only sign. A muted conversation row looks the same and shows no badge, since every message of a conversation counts there |
| Locked (cannot send) | Lock icon (Phosphor `lock`, Fill) replaces `#`, with the same size and colour as `#` in every row state; the accessible name gets ", read-only" (for example "announcements, read-only, unread") |
| Category | `type.category` (sentence case, as the server admin typed it), chevron, collapsible by click or `Left`/`Right`; collapsed categories still show unread and selected channels, as on Discord |

Channel context menu: Mark as read, Mute channel, Notification settings, Copy channel link, Edit channel (if allowed), Delete channel (danger, if allowed). Web (v0.23): Edit channel (when a settings page is visible to the reader) and Copy channel ID, on the row and its gear. Web (v0.24): Edit channel · Move up, Move down, Move to category… · Copy channel ID · Delete channel; category headers: Rename category · Move up, Move down · Copy category ID · Delete category. The moves need `MANAGE_CHANNELS` on the server (Move to category also in the channel), are hidden at the ends of their section and while another move is in flight; rename and delete need `MANAGE_CHANNELS` in the channel or category.

**Reordering (web, v0.24)**: managers drag a channel row or a category header. A mouse or pen drag starts past `channel-drag.start-distance` (4 px); a finger holds for `motion.delay.long-press`, then moves (a quick swipe still scrolls, a held press that lifts still opens the menu). The row lifts into `surface.floating` with `elevation.high` (`channel-drag.lift-scale` over `motion.duration.fast`, settle curve; none under reduced motion) and its old place stays at `channel-drag.source-opacity`. A 2 px `accent.indicator` line with an 8 px ring at its leading end marks the gap where it lands; over a category header the header takes `state.selected` and `text.heading` and the row goes to the top of that category, the only way into a collapsed one. A category drags with its channels between the other categories. Without `MANAGE_CHANNELS` in the channel only its own section's gaps count. Near the list's top or bottom (`channel-drag.autoscroll-edge`) the list scrolls under the row. Esc cancels; a drop where it already was sends nothing. The new order shows at once and gives way to the instance's when its `GUILD_CREATE` arrives (or after 5 s); a refusal brings the old order back with "Couldn't move the channel: …" above the list, with a close button. Each move is read out ("Moved #photos to Games."). Conversation rows (web): a one-to-one conversation's row has the person's menu (5.7) without Profile and Message, plus Copy channel ID; a group's row has Rename group, Copy channel ID and Leave group (danger).

States:

- Loading: 6–8 static row skeletons with varied widths.
- Empty server (no channels, user can manage): "No channels yet" + "Create a channel". User cannot manage: "No channels you can see yet. Ask a moderator for access."
- Error: inline banner "Couldn't load channels for Rust Lyon." with "Try again", while keeping cached channels.

User card (`size.dock.height`, `surface.sidebar-footer`, radius 12, across the whole navigator at its bottom, aligned with the composer, 4.2): avatar 36 with status dot, display name (`type.user-panel-name`), a second line with the custom status or `@username` (and `@instance` when ≥ 2 instances) in `text.muted`, then three 32 px buttons: microphone, headset, settings. Clicking the avatar or name opens the status menu (Online, Idle, Do not disturb, Invisible, custom status).

Status menu (web, v0.19): the avatar and the two lines are one button (`aria-haspopup="menu"`, `aria-expanded`; its accessible name is "Ana, Idle, Reviewing PRs. Set your status"), at least 44 px tall, washed in `component.user-panel.button-background-hover` while hovered or open; the status ring follows that wash and the second line turns `component.user-panel.status-text-hover`. The menu is the ContextMenu of 6.33 opened above the card, as wide as the card, lifting in by `space.2xs` over `motion.duration.fast` (at once under reduced motion):
- Online, Idle, Do not disturb ("You won't get notifications" / « Tu ne recevras pas de notifications »), Invisible ("You'll look offline" / « Tu apparaîtras hors ligne »): `menuitemradio`, each with its 12 px shape (`component.status.size-menu`) leading and a check trailing on yours. Picking one keeps the menu open, its status items dimmed (`aria-disabled`), until the instance agrees, then closes it; picking yours closes it.
- A separator, then "Set a custom status" or "Edit custom status" (smiley icon), then a separator and "Copy user ID" (copy icon).
- Focus goes to your current status when the menu opens; arrows wrap, Home and End jump, Esc and a click outside close it, and focus returns to the button.
- Errors ("Couldn't change your status: too many attempts…", "Couldn't copy your user ID. Allow clipboard access and try again.") show at the foot of the menu with the warning icon, in a live region; the menu stays usable.
- Copy user ID closes the menu and the card's second line shows a check icon and "User ID copied" for `motion.delay.copied-label`, also announced politely, where focus lands rather than in a toast.

Custom status dialog (Dialog, 6.35): titled "Set a custom status" or "Edit custom status"; one field "Custom status" with the placeholder "What are you up to?" and, as its helper, "120 characters left" or "3 characters too many" (Unicode characters of the trimmed text, as the instance counts, up to 128); "Clear status" (ghost button, its label aligned with the field) when one exists; Cancel and "Save status", which stays disabled until the text changed and fits. Enter saves, Esc cancels; while saving the field is read-only and the buttons wait. A refusal for hidden characters says "remove line breaks and invisible characters, then try again"; other errors use the usual "Couldn't save your custom status: …". The status shape is kept; your own card shows your custom status even while invisible, others see none then. The settings button opens the user settings screen (5.9); closing it returns focus to the button (to the composer when the navigator is a drawer). While an app update is available or ready to install, the settings button carries a 10 px dot in `component.user-panel.update-badge` (`positive.fill`, 3 px cut-out ring in the card colour, top trailing corner, like presence dots) and its accessible label becomes "User settings, update available" (« Paramètres utilisateur, mise à jour disponible »); the dot is a shape on the button, so it does not rely on colour alone.

**Microphone and headset** (Discord's convention, ADR-0022):

| Control | Rest | Muted | Accessible name (stays the same) | Tooltip at rest / muted |
|---|---|---|---|---|
| Microphone (`microphone`) | `text.secondary` icon | The icon with a 2 px diagonal strike-through cut out of the card colour, both in `component.user-panel.toggle-muted-icon` (`text.danger`) | "Mute microphone" / « Couper le micro », with `aria-pressed` (desktop: `accessible-checked`) | "Mute microphone" / "Unmute microphone" · « Couper le micro » / « Réactiver le micro » |
| Headset (`headphones`) | `text.secondary` icon | Same treatment | "Deafen" / « Couper le son », with `aria-pressed` | "Deafen" / "Undeafen" · « Couper le son » / « Réactiver le son » |

- Deafening also mutes the microphone (it shows muted); undeafening restores the microphone to what it was before, as on Discord. Shortcuts: `Ctrl+Shift+M` (microphone) and `Ctrl+Shift+D` (headset), as on Discord.
- The strike-through and the colour change together, so the state never relies on colour alone; `text.danger` reaches 6.40:1 (dark) and 5.74:1 (light) on the card.
- Web (v0.30, ADR-0030): both buttons ship and drive the voice connection: muting stops sending at once and tells the instance; deafening silences every voice. They work before joining too, stored in the browser (`mellow.voice-toggles`), as on Discord, with a soft cue on each change. Connected without a microphone, the microphone shows muted and its tooltip says why; a click asks the browser again. Desktop keeps them in development builds until its port.

**Voice channels (web, v0.30, ADR-0030)**:

| Element | Presentation |
|---|---|
| Voice channel row | Phosphor `speaker-high` (Fill) where text rows have `#`, `lock` without `CONNECT`; same row states as text channels, but the channel you are in reads `text.heading` without the selected wash, which stays on the open text channel. With a user limit, "2/5" in `type.body-sm`, tabular, `component.voice-participant.limit-text`, where the gear shows on hover. Accessible name: "Salon, salon vocal, 2 personnes, tu es dedans" ("…, tu ne peux pas t'y connecter" without `CONNECT`). A click, Enter or Space joins (or moves); it never opens a chat. Collapsed categories still show voice channels with people in them |
| Participants | Under the row, in join order: 28 px rows indented to the channel's name, 20 px avatar, display name in `type.body-sm`, `microphone-slash` when muted or without `SPEAK`, `speaker-slash` when deafened (14 px, `text.muted`); a list named "Dans Salon", each item "Ana, micro coupé" for screen readers. Since v0.31 each row is a button (`state.hover` on hover, 44 px under a coarse pointer): a click, Enter, right-click, long press or Shift+F10 opens the person menu (resting the pointer or keyboard focus shows the hover card, 5.7.2; the menu's « Profil » opens the modal), which starts with "Volume de l'utilisateur" (a 0 to 200 % slider, in this browser) and the checkbox item "Rendre muet pour moi" for anyone but you; someone muted for you shows `speaker-x` in `voice-participant.local-mute-icon` (`text.danger`) and reads "…, muet pour toi" |
| Speaking | A 2 px `accent.indicator` ring with a 2 px gap in the navigator colour around the avatar, and the name turns `text.heading`; it fades over `motion.duration.fast` (instant under reduced motion). Others' speaking comes from the instance (`SPEAKING`); yours from your microphone's level, so it answers at once. Never announced |
| Voice panel | Above the user card (4.2): `component.voice-panel.*`, radius 12, 8 padding. First line: 16 px signal bars (`cell-signal-high`, `-medium`, `-low`) in `voice-panel.signal-good` / `-medium` / `-poor` (`signal-unknown` before the first measure and while not connected) and the state in `type.user-panel-name`: "Voix connectée" (`text.positive`), "Connexion…", "Reconnexion…" (`text.secondary`). Tooltip "Latence : 42 ms, bonne connexion", also read after the state. Second line: "Salon / Rust Lyon" (`text.muted`, underlined and `text.heading` on hover), a button that opens the server. Trailing: Disconnect (`phone-disconnect`, 32 px, warms to `text.danger`). Without a microphone, a third line with `microphone-slash` says why and how to fix it |
| Voice problem | The same card: `warning-circle` in `text.danger` (a speaker in `text.secondary` for "Voix déplacée", which is not an error), the title in `type.user-panel-name`, one sentence in `type.body-sm`, a close button, and "Réessayer" (secondary, full width) when waiting may help. `role="alert"` |
| Screen sharing | ADR-0037, [docs/design/web-screen-sharing.md](docs/design/web-screen-sharing.md). Panel: a second row, the split button "Partager l'écran" / "Arrêter le partage" (`voice-panel.share-*`, apricot chip wash while sharing) and the share's options ("1080p" and a caret: a menu with two radio groups, Qualité (720p, 1080p, 1440p at 30 i/s) and Son ("Écran partagé", then the audio inputs, system sound first), plus "Partager le son d'une application" on Linux, docs/design/web-stream-watching.md); while sharing, "EN DIRECT Tu partages ton écran" and what goes as sound ("Son : écran partagé", "Son : {entrée}", "Sans son"); a share problem is one dismissible line, and a share without sound one quiet notice with what to do on this browser. Participants: an "EN DIRECT" chip (`live-badge.*`) after the state icons, a button "Regarder l'écran de {nom}" in your call, shown only for your own share and elsewhere. Watching: the stream view (6.72) in the sheet's place |
| Cameras | ADR-0035, [docs/design/web-cameras.md](docs/design/web-cameras.md). Panel: the video row starts with the camera split button (`video-camera` half, "Allumer la caméra" / "Éteindre la caméra", apricot wash while on; caret "Caméra : {nom}" opening Options de la caméra), `voice-panel.share-*` tokens for the whole row; a camera problem is one dismissible line with the warning sign. Participants: a `video-camera` mark after the state icons ("caméra allumée" for screen readers), a button "Voir la caméra de {nom}" in your call that opens the call view, shown only elsewhere ("Rejoins {salon} pour la voir"). The row of the channel you are in opens the call view (6.74) in the sheet's place |

- Joining asks for the microphone; refused, missing, busy or unavailable (not HTTPS), the connection still opens to listen, shown muted with the reason, as Discord does.
- Leaving: Disconnect in the panel, or Leave in the channel menu. Voice stays connected while the reader goes anywhere in the app.
- Connection: "Connexion…" until sound flows; a lost connection (ICE disconnected 3 s, failed, the browser back online, a gateway that came back without the voice session) reconnects in silence with a fresh offer ("Reconnexion…"), up to 5 attempts, then "Déconnexion de Salon · La connexion a été perdue…" with Try again. A first join that never gets sound says the instance's voice port may be closed. A media timeout reconnects once, then explains. Voice moved to another tab or device ends this one quietly, without reconnecting.
- Read out (polite): "Connexion à Salon…", "Voix connectée à Salon.", "Reconnexion de la voix à Salon…", and "Ana a rejoint Salon." / "Ana a quitté Salon." for others in your channel.
- Sounds (Web Audio, no files, through the chime's context): joining rises a fifth (C5 to G5), leaving falls; others joining or leaving, a softer third higher (E5 and B5); muting one short A4, unmuting D5, deafening F4, undeafening C5. Push-to-talk sounds (off by default, v0.31): a 60 ms tick, E6 on press and B5 on release, quieter than the toggles. Where the browser lets a page choose (Chromium), the sounds play on the chosen output, like the voices.
- Push-to-talk and devices in the panel (v0.31, `voice-panel.hint-text`, `type.body-sm`): "Appuyer pour parler : Ctrl droit" under the channel line; without a key, a `warning-circle` and "Appuyer pour parler n'a pas encore de touche : choisis-en une dans Paramètres utilisateur, Voix."; an unplugged remembered microphone or output adds its own line, read out politely. Connecting in push-to-talk adds the key to "Voix connectée à Salon."

### 5.4 Message list

#### Structure and grouping

- Messages from the same author are grouped when they follow each other within 7 minutes, with no day divider, no unread divider and no reply in between (Discord's rule).
- Cozy group start: avatar 40 at 16 px, author name (`type.message-author`, role colour adjusted for readability, otherwise `text.heading`), role icon if any, timestamp (`type.message-timestamp`, `text.muted`: "Today at 14:02", "Yesterday at 09:15", or a locale-formatted date for older messages; full date and time in the tooltip and accessible name). Group starts are separated by `component.message.group-gap`.
- Continuation messages align on the 72 px gutter; their time ("14:03") appears in the gutter on hover and focus.
- Day dividers: a `border.divider` rule with a centred date ("13 October 2026") in `type.message-timestamp`, `text.muted`.
  - On the web (design pass WP3, 2026-11-05): the date is the reader's long date with the month in words (« 5 novembre 2026 », "November 5, 2026" or "5 November 2026" as the locale writes it), days are the reader's local days (a clock change included), and the rule is a separator named by its date. The oldest loaded message opens its day only at the channel's start, so a day never shows twice while older pages load (a divider an older page reveals appears above the row being read, which the list keeps in place). A day divider ends a folded run of blocked messages, so a fold never hides a date. Where new messages start a day, the two dividers are one row, as on Discord: the apricot `unread.line` on both sides of the date and the "New" pill at its end, read out as « 5 novembre 2026, nouveaux messages depuis 08:05 ».

#### Message body rendering (Slint constraint)

Per ADR-0010, Slint's `StyledText` renders inline formatting only. The Rust side splits each message body into blocks, and each block is rendered by its own element:

| Block | Rendering |
|---|---|
| Paragraph | `StyledText`: bold, italic, strikethrough, inline code (`surface.code`, `radius.xs`), links (`text.link`), masked links `[text](url)` (the URL is shown in a confirmation dialog before opening, as on Discord), emoji, mention chips |
| Heading (`#`, `##`, `###`) | `type.message-h1` / `-h2` / `-h3` |
| Subtext (`-# text`) | `type.message-subtext`, `text.muted` |
| Quote (`> text`) | 4 px `border.quote` bar, text indented by 12 |
| Code block | `surface.code` with a 1 px `component.message.code-border` edge (`surface.rail` in dark, `border.divider` in light, where the rail tone is the well's own colour), `radius.sm`, `type.code` (Source Code Pro), horizontal scroll inside the block only, "Copy code" button on hover and focus (Mellow addition, because text cannot be selected across blocks). Web (v0.48): the button is a 24 px key at the trailing top (`component.message.code-copy-*`: the sheet, 1 px `border.divider`, a `copy` glyph in `text.secondary`), always shown at 44 px under a coarse pointer, with room kept at the end of the lines so it covers nothing that fits; "Copied" with a check for `motion.delay.copied-label`, announced. More than 20 lines (`MAXIMUM_CODE_BLOCK_LINES_SHOWN_WHOLE`) fold to the first 12 (`FOLDED_CODE_BLOCK_VISIBLE_LINES`), the last two lines masked to transparent (`code-fade-height`), over a full-width strip (`code-fold-height`, 32 px, 44 px coarse; `type.body-sm` semibold, `text.secondary`, `state.hover` on hover) reading "Show all (42 lines)" or "Collapse" with a caret, `aria-expanded` and `aria-controls`. Opening keeps the block's top in place, folding keeps the strip under the pointer; only the shown lines are in the page. |
| List (`-`, `1.`) | Indented list items, each a paragraph; a numbered list starts at its first number; an item indented by two spaces or a tab nests once under the one above (hollow bullets) |
| Spoiler (`\|\|text\|\|`) | Rendered as a block-level hidden span ("Spoiler, select to reveal") until revealed; inline spoilers inside a sentence are a known gap (section 9) |

Raw HTML is escaped before parsing so senders cannot restyle text (covered by a unit test). Discord's `__underline__` is not supported by Slint's Markdown parser and renders as bold; this is listed in section 9.

#### Selecting and copying text

Discord lets people drag-select across several messages; Slint cannot (ADR-0010). Mellow replaces it with explicit, per-message actions:

- **Copy text** is in the hover action bar (an extra icon next to Reply), in the context menu, and on `Ctrl+C` when a message is focused. It copies the message's source text, as Discord's "Copy Text" does.
- **Select text** (context menu, or `F2` on a focused message) turns that one message into a read-only text field showing its plain text, so part of it can be selected and copied with the pointer or `Shift+Arrow`. `Esc` or moving focus away returns to the formatted view. The message shows a hint under it: "Selecting text · Esc to finish".
- **Copy code** on code blocks and **Copy link** on links cover the most common partial copies.
- Selection across messages is not offered; there is no fake multi-message selection.

#### Unread divider and jump bars

- When opening a channel with unread messages, the list scrolls to the first unread message and shows the divider: a 1 px `unread.line` rule (apricot) with an apricot "New" pill (`type.badge`, `text.on-accent`, fully rounded) at its trailing end. Discord's divider is red; Mellow's is apricot because new messages are "now", and red stays for danger and mention counts (ADR-0022). The accessible name is "New messages since 14:32".
- A bar pinned to the top of the sheet, in `accent.fill` with `text.on-accent`, `radius.md`, sliding in with the jump-bar transition (2.8): "12 new messages since 14:32" and "Mark as read" (`Esc`). It disappears when the divider has been seen and the user reaches the bottom.
- When the user scrolls up, a bar appears directly above the composer, in `accent.fill`: "You're viewing older messages" and "Jump to present" (or "Jump to present · 3 new" when new messages arrived). `End` (list focused) or `Esc` (composer focused) jumps. The list never auto-scrolls while the user reads older messages.
  - On the web it rests on the composer (since item 17, 2026-11-02): over the list (it never moves the rows being read) and the typing row, its foot tucked under the composer's rounded top; the composer zone lets clicks through its empty parts and the typing row, which the bar hides while it shows. A composer growing while the reader is at the latest message keeps the list pinned, so the bar does not appear.
  - "· 3 new" counts messages others sent after the newest message at the moment the reader scrolled away (WP3). Below the drawer breakpoint the bar keeps only its action, centred on one line after a 16 px `caret-down` (`component.jump-bar.icon-size`): « Revenir au présent · 3 nouveaux »; the sentence "You're viewing older messages" stays in its accessible name. Opening a channel at its first new message leaves that divider below the top unread bar's real height (it wraps and grows to 44 px under touch), not below a 32 px bar.

#### Replies

- A reply shows a one-line reference above the message: a 2 px `border.quote` spine curving from the avatar column, the replied author's 16 px avatar and name, and a single-line excerpt in `text.secondary`. Clicking it or pressing `Enter` on it jumps to the original and highlights it with `mention.background` fading over `motion.duration.highlight`.
- If the original was deleted: "Original message was deleted" in `text.muted`, not clickable.
- If the original is not loaded yet, jumping loads the surrounding history first (with skeletons) and keeps "Jump to present" available. Jumping to a message whose row height is only estimated by `ListView` must land exactly on the message (ADR-0010 note).

#### Mentions

- A message that mentions you (directly, via a role you have, or `@everyone`) gets `mention.background` and a 2 px `mention.bar` on the leading edge. The bar ensures the state is not carried by the background alone; the accessible name starts with "Mentions you". Your own message never does, even when it names a role you hold (web v0.47, ADR-0040: the instance's `mention_ids` and `mention_role_ids`, read by `doesMessageMentionReader`, which notifications and the red badges share).
- Role chips (web v0.47): `<@&id>` shows the role's name, `@Modérateurs`, on the sheet washed with the role's colour at 20 % (flattened to an opaque colour), the name in the role's colour moved in OKLCH lightness to 4.5:1 on that wash (`roleMentionChipColors`, per theme); hovered, background and text swap, which keeps the ratio. A role without colour and `@everyone` take the amber `mention.chip-*` chip; a role the client does not know reads as plain text, `@rôle-supprimé` / `@deleted-role`. `@everyone` is a chip only when the instance kept it as a mention; otherwise it is the plain word, as on Discord. A role chip shows even when its author could not notify the role, as on Discord: the markup was written, only the ping was refused.
- Mention chips inside text (`@Ana`, `@Moderators`, `#general`) use `mention.chip-background` / `mention.chip-text` with `radius.xs`; on hover and focus they switch to `accent.fill` / `text.on-accent`. They are focusable and open the profile, role description or channel.

#### Hover action bar

On hover or focus, a bar appears at the trailing top of the message (`component.action-bar.*`: `surface.chat`, 1 px `border.divider`, `elevation.medium`). Buttons, each 32 px with a tooltip: three quick reactions (the user's latest picks, else 👍 ❤️ 😂; hidden under a coarse pointer) and Add reaction, with "Add reactions"; Reply (others' messages) or Edit (your own), Forward, Copy text, More. More opens the message context menu: Reply, Forward, Edit (own), Copy text, Select text, Copy message link, Mark unread, Pin or Unpin message ("Manage messages", or anyone in a conversation; after a confirmation with the message's preview), Reactions (who reacted, by emoji), Remove all reactions (moderators, danger, confirmed), Delete (own, or with "Manage messages", danger, last). The web client (v0.23) has Add reaction, Reply, Edit message, Copy text (when the message has text), Pin or Unpin, Reactions, Remove all reactions and Delete message; Select text, Copy message link and Mark unread wait for their own work. Forward (web, v0.46, ADR-0039) is on every sent message, read-only channels included, and opens the forward dialog (6.78); Edit is never offered on a forward. Web (design pass WP4, `hoverBarActions` in `message-actions.ts`): your own message's bar is the quick reactions, Edit, Forward, Copy text (only when the message has text) and More; others' is the quick reactions, Reply, Forward, Copy text and More, for moderators too; your own forward or poll, which cannot be edited, shows Reply. Delete lives in More, and joins the bar before More only while Shift is held with the pointer over the message, where a click deletes at once. On a phone's touch screen (coarse pointer, navigator in a drawer) the menu is a bottom sheet over the scrim: rows of `size.mobile-row-height` (48 px), led by the quick reactions as 48 px keys drawn like reaction chips (yours checked, in the `reaction.*-me` colours), the hover bar hidden while it is open, and focus back on the message when it closes. Right-click, a long press and `Shift+F10` or the Menu key on a focused message open the same menu (from the keyboard where More would open it); a right-click on links and on selected text, and anywhere with Shift held, keeps the browser's menu. A pending or failed message has no menu. Right-click or a long press on the author's avatar or name opens the person's menu (5.7).

**Reactions** (`component.reaction.*`): chips under the message's text and files, `reaction.row-gap` apart: the emoji and its count, 28 px tall (44 px under a coarse pointer), `surface.input` with an edge only on hover; the user's own take `mention.background` with an `accent.indicator` edge and `mention.chip-text` count, and are `aria-pressed`. A click adds or takes back the user's reaction at once and undoes it if the instance refuses. Hovering or focusing a chip shows, after `motion.delay.tooltip`, "You, Ana and 3 others reacted with 👍" (« Toi, Ana et 3 autres avez réagi avec 👍 »), asked from the instance only then. A smiley chip after them opens the picker (on hover or focus, always under a coarse pointer). Without "Add reactions" no new emoji can be added, but existing ones can be joined; without "Read message history" nothing reacts. Moderators remove someone's reaction from the Reactions dialog.

**Forwards** (web, ADR-0039, [docs/design/web-forward-messages.md](docs/design/web-forward-messages.md)): a forward is a new message by the forwarder holding a copy of another message's words and files. Under the author line, the copy sits behind the 4 px quote bar (`component.message.quote-bar-*`, the plum line that means "from elsewhere" for quotes and replies too): first "Forwarded" (« Transféré ») with the `arrow-bend-up-right` glyph in `type.message-timestamp` and `text.muted`, then the words and files rendered as in any message, then the origin: "#general · Yesterday at 14:32" (the conversation's name at Home), a button "Go to the original message in #general, …" that opens the original as a search result does (5.12), or the date alone when the reader does not know that channel. Reactions stay outside the bar. A forward never takes the mention tint or bar, whatever its words; it cannot be edited (no Edit, and Up in an empty composer skips it).

**Pins**: a pinned message shows a 14 px pin (`reaction.pinned-icon`) after its time, or in the gutter of a continuation, with "Pinned" for screen readers. The chat header's pin button opens the pinned messages panel (6.53).

Desktop, until the More menu exists: your own messages show Edit, Reply, Copy text, Delete and More, in that order; others' messages show Reply, Copy text and More, plus Delete before More when you have "Manage messages" there. Reply and Edit are hidden in channels where you cannot send messages, since the server refuses both there. The Delete icon turns `text.danger` on hover, as on Discord. Delete opens the "Delete this message?" dialog (section 8: `component.dialog.*`, window-wide scrim, the message's author and text as a preview, focus on "Cancel", `Tab` cycles between the two buttons, `Esc` or a click on the scrim cancels); `Shift`+click deletes at once, as on Discord.

#### Edited, deleted, pending, failed

| State | Presentation |
|---|---|
| Edited | "(edited)" after the text, `type.message-timestamp` at 12 px, `text.muted`; tooltip and accessible description give the edit time. Desktop: the body is a Rust-built `StyledText`, which can neither carry a differently styled suffix nor keep its wrapping inside a horizontal layout, so "(edited)" sits on its own line under the text rather than at the end of the last line; the row's accessible name ends with "(edited)" |
| Deleted by author | Removed from the list for everyone |
| Deleted by a moderator | Removed; the moderation log keeps the record |
| Pending | Text in `text.muted`; after `motion.delay.pending-label` a "Sending…" label appears |
| Queued offline | `text.muted`, label "Will send when you're back online", with "Cancel" |
| Failed | `text.danger` icon and "Not sent." followed by the instance's reason when it gave one ("The instance refused what was entered."), then "Retry" and "Delete"; the text stays intact so nothing is lost |

#### Attachments

- Images: inline, aspect ratio preserved, max 400 × 300 (cozy) or 320 × 240 (compact), `radius.md`, a dominant-colour block while loading. Click or `Enter` opens the viewer (zoom, next/previous, "Save image", "Copy link", `Esc` to close). Alt text, when present, is the accessible name; otherwise "Image, no description, file name.jpg".
- Animated images: first frame shown; play on hover or focus (or always, per accessibility setting).
- Other files: a `surface.sidebar` card with `radius.md`, file-type icon, file name (middle-truncated, full name in tooltip and accessible name), size, and a "Download" icon button labelled "Download file name.pdf".
- Loading failed: "Couldn't load this image." with "Try again"; the card keeps its size. Removed by the server: "This file is no longer available."
- Previewable images are the four types the instance serves inline (PNG, JPEG, GIF, WebP, checked by their bytes, ADR-0020); everything else, SVG included, is a file card.
- Web client (`component.attachment.*`): attachments sit under the text, `attachment.gap` apart, in a list named "2 attachments" (7.3). Images are links to the full file with the file name as alt text; until loaded they hold a 400 × 300 `image-placeholder` block (the protocol has no pixel size yet), then shrink to the image, and the list stays pinned to the latest message. A plain click or Enter opens the **picture viewer** (6.76, [docs/design/web-picture-viewer.md](docs/design/web-picture-viewer.md)) on that picture with the message's other pictures as its set, while modified clicks keep the link's new-tab behaviour. The viewer is an opaque `media.stage` room over the app, the picture fitted and never upscaled, and a band under it (`component.picture-viewer.*`): the file name, "Ana · Aujourd’hui à 14:32 · 3,4 Mo", "2 / 4" with previous and next, download, copy link, open the original, close. File cards (max 432 px wide, `surface.sidebar`, 1 px `border.divider`, `radius.md`): apricot file glyph (`file-icon`, decorative), the name middle-truncated as the download link (`text.link`, full name in its tooltip and accessible name "Download report.pdf"), the size ("2.4 MB", binary units with Discord's labels) in `text.muted`, and a download icon duplicating the link for the pointer only. A message still sending shows its files as cards without links, its name in `message.pending-text`.
- Videos and sounds (web, ADR-0038, [docs/design/web-inline-media.md](docs/design/web-inline-media.md)): a video is a `media.stage` box (16:9 within the image maxima, or its stored size) with the browser's controls and a band under it (name as the download link in `media.text`, size, download icon); a sound is the file card with the `file-audio` glyph and the browser's audio player under its name row. Since 2026-11-14 a sound is Mellow's own player in that card instead (Sound player, below Link cards). Below `attachment.video-band-compact-width` (280 px, phones) the band hides the size from sight (a screen reader still reads it after the name; the viewer's band shows it), so the name keeps both its start and its extension; a name with no start left ellipsizes its end inside the link. `preload="none"`, never autoplay, one playing at a time. What the browser cannot play becomes the download card with "Couldn't play this file here. Download it to open it in another app." (`playback-note-text`).
- Desktop, until it handles files: one compact row per attachment under the text, a 16 px file glyph and "name · size" in `attachment.row-text`; the row's accessible name ends with "2 attachments".

#### Link previews

> Since 2026-11-14 the look of every preview follows **Link cards** below (no pill, the seal; videos as screens); what this section says about data, kinds, players and states still holds.

- Web (v0.49, ADR-0041, [docs/design/web-link-previews.md](docs/design/web-link-previews.md), `component.link-preview.*`): the instance fetches up to three links per message and sends their previews later (`MESSAGE_LINK_PREVIEWS_UPDATE`); they show under the text and the files, before the reactions, one card each, 432 px at most. A card is a piece of the ground (`surface.sidebar`, 1 px `border.divider`, `radius.md`, `space.sm` inside) with a 4 px rounded pill on its leading side in the page's `theme-color`, or `border.quote` without one: the colour is the page's, decorative, and never the lamp. Then the site name (`type.body-sm`, `text.muted`), the title as the only link in the Tab order (`type.body-lg` semibold, `text.link`, new tab, `rel="noopener noreferrer"`, the host name when there is no title), and the description (`type.body`, `text.normal`, `link-preview.description-lines` lines at most (3), line breaks kept). Every text is plain, never HTML or Markdown.
- Pictures come from the instance (`/api/v1/channels/{channel}/messages/{message}/link-previews/{id}/image`), never from the site, `loading="lazy"`, with their stored size so the card never grows when they arrive. Landscape at least 1.6:1 and 300 px wide: large under the text, at most its own width (`radius.sm`). Otherwise: a thumbnail fitted in 80 px at the trailing top. The pictures repeat the title link for the pointer only (out of the Tab order, hidden from screen readers). A picture that fails twice is dropped; the card stays.
- A link that is itself a picture (no title, no description) shows the picture alone with the attached pictures' maxima and radius, alt "Picture from example.org", opening the link in a new tab (the picture viewer takes attachments only, for now).
- Provider embeds (v0.54, ADR-0044, [docs/design/web-provider-embeds.md](docs/design/web-provider-embeds.md) slices E1 and E2): every kind keeps the card's frame (`EmbedCard`: pill, site name on the first line, a `role="group"` named by the title) and changes only what sits inside. One player plays in the whole list: opening one returns the open one to its poster (its iframe unmounted, so its sound stops) without moving the focus. Every player iframe gets ADR-0044's `sandbox`, `referrerpolicy` and `allow` list, and its address is built from an id the client checks again.
  - YouTube video or Short: the instance's poster (oEmbed's title, the channel as the description). A link with a start time shows a chip at the poster's bottom leading corner, "Commence à 1:30" / "Starts at 1:30" (`start-chip-*`: the media stage, `media.text`, `radius.xs`, `type.body-sm`, tabular), and the key's name says it in words ("…, à partir de 1 min 30 s"); a Short's key is "Lire le Short YouTube : {titre}", its 9:16 box 270 × 480 at most, and the card shrinks to it with its text wrapping to the player's width. While it plays, "Fermer le lecteur" / "Close player" (`x`, `close-player-icon`, 32 px, 44 px under a coarse pointer) sits at the first line's trailing end and gives the focus back to the play key. Pressed while offline, nothing loads and `warning-circle` with "Hors ligne : le lecteur ne peut pas se charger." shows under the box in `text.danger`.
  - YouTube Music track (when the instance named its artist): a row of the square cover (`cover-size` 96 px, at least `cover-size-min` 64 px, 30 % of the card between them, `radius.sm`, cropped to fill; `cover-placeholder` with the Phosphor `music-notes` glyph in `text.muted` without one), the title link, the artist, and **Écouter** / **Listen** (secondary button, 32 px, 44 px under a coarse pointer, `play` glyph), named "Écouter {titre} de {artiste} sur YouTube Music" and described "Charge le lecteur de YouTube Music". YouTube's terms forbid sound without its player, so it opens the visible 16:9 YouTube player under the row; the key becomes **Masquer le lecteur** / **Hide player** (`caret-up`, `aria-expanded`), which removes it and keeps the focus. The text column keeps `text-min-width` (120 px) beside the cover, else wraps under it. Without an artist, the track gets the video card.
  - A page's `theme-color` lighter than WCAG luminance 0.85 (YouTube's white) gives the dusk pill instead.
- YouTube (watch, `youtu.be`, Shorts and YouTube Music links, the 11-character id checked): the card's picture becomes a 16:9 box (`media.stage`, the picture cropped to fill), a 56 px round key in its centre (`media.stage` disc, `media.text` play glyph, `media.control-hover` on hover); the whole box is the button "Play YouTube video: {title}". A click (or Enter) puts `https://www.youtube-nocookie.com/embed/{id}?autoplay=1` in the same box (`allow="autoplay; encrypted-media; picture-in-picture; fullscreen"`, `referrerpolicy="strict-origin-when-cross-origin"`, titled "YouTube video: {title}") and moves focus into it. Nothing loads from YouTube before the click. Spotify, Deezer and other sites show the card only.
- GitHub (ADR-0044, [docs/design/web-provider-embeds.md](docs/design/web-provider-embeds.md) §4.3, `component.link-preview.stat-*`, `topic-*`, `state-*`): a repository is a banner of facts, not GitHub's social picture: "GitHub", then the owner's avatar (40 px, `radius.sm`, the owner's initial on `picture-placeholder` when it fails) beside the one link "owner / name" (owner at 400, name semibold, `text.link`), an "Archivé" / "Archived" outlined badge when archived; the description (3 lines); up to five topics as `state.selected` chips (`text.secondary`, `radius.xs`) in a list named "Sujets" / "Topics"; the stats row (`type.body-sm`, `text.secondary`, tabular, 16 px glyphs in `text.muted`, 16 px apart, wrapping): a 10 px dot in the language's Linguist colour (ringed in `border.divider`, `border.quote` when unknown) and its name, `star` and `git-fork` with compact counts ("121 k", "17,3 k") whose exact numbers are spoken and in the tooltip, `scales` and the SPDX licence. An issue or pull request: "GitHub" and "owner/repo" in `text.muted`; a 24 px state badge (`radius.full`, 16 px glyph, semibold word) and "#number"; the title link; the body's opening (3 lines, comments, heading marks and link addresses removed by the instance); the author and dates ("ana-dev l'a ouverte le 3 nov. 2026", "fusionnée le 5 nov. 2026") and `chat-circle` with the comment count. Badges never use GitHub's colours: open is `positive.wash` / `text.positive` (`record` for issues, `git-pull-request` for pull requests), merged (`git-merge`) and completed (`check-circle`) are `state.selected` / `text.heading`, not planned and closed are `danger.wash` / `text.danger` (`x-circle`), draft is the only outlined one (`border.strong`, `text.muted`).
- Wikipedia (ADR-0044, §4.6): the thumbnail card with the article's summary on `link-preview.wikipedia-extract-lines` lines (6); the first line is "Wikipédia" / "Wikipedia", or "Wikipédia en anglais" / "French Wikipedia" when the wiki's language is not the interface's; a disambiguation page says "Page d'homonymie" / "Disambiguation page" instead of its list.
- No skeleton: a message shows its text at once and its cards when they come. Suppressed links (`<https://…>`) never get one; forwards copy none. Not yet: a setting to hide previews, removing a preview from one's own message, previews in search results.

#### Link cards (2026-11-14)

The owner's brief: "a YouTube video looks like a message embed; I want a real custom thing for links, for all of them but above all for YouTube". Since 2026-11-14 the look of every preview follows this section; the bullets of "Link previews" above still hold for the data, the kinds, the players' rules and the states, except where this section says otherwise (the pill is gone, the YouTube card is a screen). Web: `MessageLinkPreviews.svelte`, `components/embeds/` (`PageCard`, `SiteLabel`, `EmbedCard`, `VideoEmbed`, `YouTubeMark`), `link-previews.ts`. Desktop: `crates/mellow-desktop/src/messages/link_previews.rs` ports it from this section alone.

**Two families, one rule.** What you *read* is a **page**: a piece of the ground headed by the site's seal. What you *watch* is a **screen**: a small screen of the media stage (`color.media.stage`, dark in both themes as a cinema is, like video attachments and the picture viewer), its poster full-bleed. A glance at the conversation tells a video from an article before any word is read, and the poster keeps its own colours in the light theme. Apricot stays the lamp: it lights only the play key the pointer or the focus is on, and, on the desktop, the video playing in the Mellow player.

##### Page card (plain links; the frame of GitHub, Wikipedia and YouTube Music cards)

```
Hero (wide picture)                         Thumbnail                                Text only
┌──────────────────────────────────────┐    ┌──────────────────────────────────────┐ ┌──────────────────────────────────────┐
│ picture, full-bleed, its own ratio   │    │ [S] Smashing Magazine      ┌───────┐ │ │ [R] rust-lang.org                  ⧉ │
│                                      │    │ What Are CSS Container     │ 80 px │ │ │ www.rust-lang.org                    │
├──────────────────────────────────────┤    │ Style Queries Good For?    └───────┘ │ │ A language empowering everyone to    │
│ [S] Smashing Magazine              ⧉ │    │ What are these CSS Container…        │ │ build reliable and efficient …       │
│ What Are CSS Container Style …       │    └──────────────────────────────────────┘ └──────────────────────────────────────┘
│ What are these CSS Container …       │      [S] = the seal, 20 × 20; ⧉ = arrow-square-out, 16 px
└──────────────────────────────────────┘      432 px at most (link-preview.max-width), the column's width below
```

- **Frame**: `link-preview.background` (`surface.sidebar`), 1 px `link-preview.border`, `link-preview.radius` (`radius.md`), the content `link-preview.padding` (12) inside. No pill: the 4 px leading bar of v0.49 is dropped (a coloured side stripe is Discord's embed and a template tell); the page's colour moves to the seal.
- **First line** (`SiteLabel`): the **seal**, `seal-size` 20 × 20, `seal-radius` (`radius.xs`): a small tag, never a circle (circles are Mellow's people). It holds the site's initial in `type.badge` (12/16, 700): the first character of the label, upper-cased. Its fill is the page's `theme-color` when it is usable: lighter than WCAG luminance 0.85 is not (`linkPreviewBarColor`), and one of the two inks must reach 4.5:1 on it; the ink is `seal-ink-dark` (`#110B11`) or `seal-ink-light` (white), whichever contrasts more (`siteSealInkOn`). Otherwise `seal-fallback` (`state.selected`) with `seal-fallback-text` (`text.heading`). Then `link-preview.gap` (8) and the **label**: the page's site name, else its host without `www.` ("rust-lang.org"), `type.body-sm`, `site-text` (`text.muted`), one line, ellipsis. A GitHub issue or pull request adds "owner/repo" after it, `space.xs` apart. At the trailing end: `arrow-square-out` (16 px, `external-icon`, decorative) on a card that opens a new tab, or the card's "Fermer le lecteur" key while its player is open. When the instance sends a favicon (open question 42), it replaces the initial, 20 × 20, `seal-radius`, on no fill.
- **Pictures**, chosen as before (`linkPreviewLayout`): a **hero** for a landscape picture at least 1.6:1 and 300 px wide: full-bleed across the top of the card, as wide as the card, at its own ratio from the stored size (so nothing moves when it loads; `picture-placeholder` behind it), clipped by the card's top corners; the content follows under it with its padding. A **thumbnail** otherwise: fitted in `thumbnail-size` (80) at the content row's trailing top, `picture-radius` (`radius.sm`); the external glyph is then left out (the thumbnail holds that corner). A picture that fails twice is dropped and the card keeps its text.
- **Title** `type.body-lg` semibold in `page-title-text` (`text.heading`), wrapping (`break-words`), `text-gap` (2) under the first line plus 2; **description** `type.body`, `description-text` (`text.normal`), `description-lines` (3) lines, its line breaks kept.
- **The whole card is the link** (plain page cards only): the title is a link stretched over the card, so a press anywhere opens the page in a new tab (`rel="noopener noreferrer"`, tooltip: the full address) and the card is **one Tab stop**. Under the pointer the card lights like a row: `card-background-hover` (`state.hover`) over `motion.duration.fast`, and the title underlines. Keyboard focus draws the focus ring around the whole card (2 px, 2 px gap). The text cannot be selected inside the card; the address stays selectable in the message.
- **Provider cards** (GitHub repository, issue and pull request, Wikipedia, YouTube Music) keep the frame and the first line above and their own contents (bullets above); only their title is a link, so it keeps `title-text` (`text.link`): when the card is not the link, the colour says what is.
- **Kinds the protocol cannot tell yet** (open question 42): an **article** would add a byline under the title, "{auteur}, 3 nov. 2026" (`type.body-sm`, `text.secondary`) from `article:author` and `article:published_time`; a **profile** (`og:type=profile`) would lead with a 56 px picture, `radius.sm`, beside the name as title and "@handle" in `text.muted`. An image alone keeps the picture-only preview.

##### Screen card (YouTube video, Short and playlist)

```
Desktop, 16:9 (480 px wide)                       Short (270 px wide)          Desktop app, playing in the Mellow player
┌────────────────────────────────────────┐        ┌──────────────────┐         ┌────────────────────────────────────────┐
│ [≡ Playlist]                            │        │                  │         │ poster under now-playing-scrim (72 %)  │
│                                         │        │   poster 9:16    │         │                                        │
│          poster, cover, 480 × 270       │        │     270 × 480    │         │   ( ▣ En lecture dans le lecteur )     │
│                 ( ▶ )  56 px key        │        │      ( ▶ )       │         │        apricot, 32 px (44 touch)       │
│ [Commence à 1:30]               [14:48] │        │                  │         │                                        │
│ ░░░░░ fade into the stage, 40 % ░░░░░░░ │        │ ░░░░░ fade ░░░░░ │         │ ░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░ │
├ title ──────────────────────────────────┤        │ Improved Actions │         │ Sintel - Open Movie by Blender    [ × ]│
│ Sintel - Open Movie by Blender Found…   │        │ in Blender       │         │ Blender                        [▶ mark]│
│ Blender                        [▶ mark] │        │ Blender  [▶mark] │         └────────────────────────────────────────┘
└────────────────────────────────────────┘        └──────────────────┘           [ × ] closes the player window
```

- **Frame**: `screen-background` (`media.stage`), `link-preview.radius` (`radius.md`), contents clipped to it, no border. A video's card is `video-player-width` (480) wide at most and the column's width below it, so YouTube's own volume slider stays usable once it plays (v0.56); a Short's is `short-player-max-height` × 9/16 (270) wide at most.
- **Poster**: the instance's picture (never YouTube's), `object-fit: cover` in a 16:9 box (9:16 for a Short), full-bleed, its box sized before it loads. Its lower `screen-fade-ratio` (40 %) fades from transparent to `screen-fade`, so the picture sets into the stage instead of ending on a hard edge; chips and keys sit on opaque grounds, so their contrast never depends on the picture. Under the pointer the picture grows to `poster-hover-scale` (1.03) over `motion.duration.base`, `easing.standard`, inside its clip (none under reduced motion). Before it loads: the stage with the key. Without a picture (none sent, or failed twice): the stage alone, the key's disc on `play-button-background-hover` (`media.control-hover`) so it does not vanish into the stage.
- **Play key**: `play-button-size` (56) in the poster's centre; the **whole poster is the button**. At rest a circle of `play-button-background` (`media.stage`) with the 24 px `play` glyph in `play-button-icon` (`media.text`). **Lit**, while the pointer is over the poster or the button has keyboard focus: it settles into a squircle (`play-button-radius-lit`, `radius.lg`, as the rail's server icons do, 2.6) and lights with the lamp, `play-button-background-lit` (`accent.fill`) and `play-button-icon-lit` (`text.on-accent`), over `motion.duration.settle` with `easing.settle`. **Pressed**: `play-button-background-pressed` and `play-button-pressed-scale` (0.94) over `motion.duration.fast`. Keyboard focus also draws `screen-focus-ring` (`media.focus`) inside the poster's edge. Reduced motion: shape, colour and scale change at once.
- **Chips** on the poster, each a `start-chip-*` pill (`media.stage`, `media.text`, `radius.xs`, `type.body-sm`, tabular, `space.xs` × `space.3xs`), `start-chip-inset` (8) from its corners, decorative (`aria-hidden`; the key's name says it): **playlist** at the top leading corner (`list-bullets`, 16 px, "Playlist") when the link plays in a public playlist; **start** at the bottom leading corner ("Commence à 1:30") when the link starts later; **length** at the bottom trailing corner ("14:48") only when the instance sends `duration_seconds` (open question 42), never guessed.
- **Band** under the poster: `screen-padding` (12) on the sides and the bottom, none on top (the fade is the transition). First row: the **title** as the link to the video on YouTube (new tab), `type.body-lg` semibold, `screen-title-text` (`media.text`), 2 lines at most (3 for a Short), underlined on hover, focus ring around it; while the player is open, "Fermer le lecteur" at its trailing end (`x` 16 px, `button.height-small` 32 px, 44 under a coarse pointer, `screen-control-icon`, hovered `screen-control-icon-hover` on `screen-control-background-hover`), which gives the focus back to the play key. Second row, at least `screen-avatar-size` (24) high: the channel's avatar when the instance sends one (24 px, `picture-radius`, open question 9), the **channel** (oEmbed's author, today the preview's description) in `type.body-sm`, `screen-meta-text` (`media.text-secondary`), one line, then at the trailing end **YouTube's mark**.
- **YouTube's mark** (`design/brands/youtube-icon.svg`, rules in `design/brands/README.md`): YouTube's own icon, unaltered, in its white monochrome version (`brand-mark-color`, `#FFFFFF`, on the dark stage only), `brand-mark-height` (20 px) high, a link to the video on YouTube in a new tab with the tooltip "Ouvrir sur YouTube : {titre}" / "Open on YouTube: {title}", out of the Tab order and hidden from screen readers (the title link already does it), its pointer target padded by `space.2xs` (`space.sm` under a coarse pointer). YouTube's branding guidelines ask for exactly this: next to the content it attributes, linking to it, never recoloured, never the most prominent element; Mellow never uses it as a control's glyph or puts it on a page card.
- **Web, playing**: a press (or Enter or Space on the focused poster) puts `youtube-nocookie.com`'s player in the poster's box, unchanged rules (ADR-0041, ADR-0044, one player at a time, focus into it, remembered volume); the band stays, with its close key. Offline when pressed: nothing loads and `warning-circle` with "Hors ligne : le lecteur ne peut pas se charger." shows in the band in `screen-error-text` (the dark theme's danger text, in both themes, since the stage is dark).
- **Desktop app**: the app embeds no player; a press opens the **Mellow player window** (another track builds it). While that window plays this card's video, the poster stays under `now-playing-scrim` (`media.label-background`, the stage at 72 %), and the key gives way to a pill **"En lecture dans le lecteur" / "Playing in the player"**: `picture-in-picture` 16 px glyph then the words in `type.button`, `now-playing-text` (`text.on-accent`) on `now-playing-background` (`accent.fill`, hovered `now-playing-background-hover`), `now-playing-height` (32, 44 under touch), `radius.full`, `space.md` inline padding, centred. It is a button named "Afficher le lecteur Mellow : {titre}" / "Show the Mellow player: {title}" that brings the window to the front. The band's close key appears and closes the window. When the window closes or plays another video, the card returns to its poster at once (no animation of its own). Apricot here is right: it is what is happening now.
- **Accessibility**: the card is a group named "{titre}, {chaîne}". The key's name says everything the chips show: "Lire la vidéo YouTube : {titre}, par {chaîne}, durée 14 min 48 s, à partir de 1 min 30 s, dans une playlist" (Short: "Lire le Short YouTube : …"). Tab order: the play key, the title link, then the close key while playing. Targets: the poster (at least 196 × 110 at 320 px) and 32 px keys, 44 px under a coarse pointer.
- **YouTube Music** tracks keep the page card's frame (seal and label, cover, "Écouter"); their player opens under the row as before.

```
Measures (desktop, 16:9 at 480 px)            Phone (375 px, column ≈ 287 px)
poster 480 × 270                              poster 287 × 161, key 56
band: 0 / 12 / 12 padding                     band padding 12, mark target 44
title 16/20 semibold × 2 lines max            title wraps to 2 lines
channel row 24 high, mark 20 high (≈ 28 wide) channel ellipsised before the mark
```

#### Sound player (2026-11-14)

The owner's brief: "for audio playback I want something nicer". A sound attachment (MP3, AAC, M4A, Ogg, WAV, FLAC, as ADR-0038 sniffs them) is no longer the browser's grey `<audio>` bar under a file card: it is the file card holding Mellow's own player, a play key and the sound's **waveform as the seek bar**. Web: `AudioPlayer.svelte`, `audio-player.ts`, `audio-waveforms.svelte.ts`, in `MessageAttachments.svelte`. Desktop: `crates/mellow-desktop/src/messages/audio_attachment.rs` ports it from here (its controls today are play, time, a seek bar, mute and volume, in another order).

```
Desktop (432 px card)                                       Phone (coarse pointer)
┌────────────────────────────────────────────────────┐      ┌────────────────────────────────┐
│ note-vocale-ana.ogg                            [⤓] │      │ note-vocale-ana.ogg        [⤓] │
│ ( ▶ ) ▂▅▇▅▂▃▆█▆▃▂▄▆▄▂▁▃▅▃▁▂▅▇▅▂▃▆█▆▃▂▄▆▄▂▁▃▅▃▁▂▅▇ │      │ ( ▶ ) ▂▅▇▅▂▃▆█▆▃▂▄▆▄▂▁▃▅▃▁▂▅▇▅ │
│       0:05 / 0:14   51,9 Ko        1×  🔈  ━━━━○  │      │       0:05 / 0:14  51,9 Ko     │
└────────────────────────────────────────────────────┘      │                    1×    🔈    │
  key 44 · waveform 32 high, 48 bars · volume 72 px         └────────────────────────────────┘
```

- **Frame**: the file card, unchanged (`attachment.file-*`: `surface.sidebar`, 1 px `border.divider`, `radius.md`, 12 px padding, 432 px at most). Rows `attachment.row-gap` (4) apart.
- **Row 1, the name**: the file name as the download link (`type.body-lg`, `file-name-text`, cut in the middle, full name in the tooltip, named "Télécharger {nom}"), then the download key (24 px glyph in a 32 px target, 44 under a coarse pointer), which repeats the link for the pointer only. The `file-audio` glyph is gone: the play key leads.
- **Row 2, the player**: the **play key**, `play-button-size` 44 × 44 on every pointer, a circle. Paused: `play-button-background` (`neutral.fill`), glyph `play-button-icon` (`text.on-neutral`), hovered `play-button-background-hover`. **Playing** (and while it loads after a press): the lamp, `play-button-background-playing` (`accent.fill`) with `pause` in `play-button-icon-playing` (`text.on-accent`), hovered `-playing-hover`: one sound plays at a time, so one key on screen is apricot. Glyph `play-button-icon-size` (20). Colours change over `motion.duration.fast`. Then `attachment.file-gap` (12) and the **waveform**, taking the rest of the row: `wave-bar-count` (48) bars, `wave-bar-gap` (2) apart, sharing the width (≈ 5 px each at 432 px, ≈ 2 px on a 320 px phone), fully rounded, centred on the row's axis in a `wave-height` (32) box; a bar's height is its level × 32, never under `wave-bar-min-height` (3). Bars before the playhead (a bar counts once the playhead passed its middle) are `wave-played` (`accent.indicator`) while it plays and `wave-played-paused` (`text.heading`) while paused; the rest `wave-unplayed` (`border.strong`, 3:1 on the card in both themes).
- **Row 3, under the waveform** (indented by the key and the gap): the time "0:05 / 0:14" (`type.body-sm`, `time-text`, tabular; shown once the length is known) then the size ("51,9 Ko"), `attachment.file-gap` apart; at the trailing end the **speed** key (text "1×", "1,5×", "2×", `type.body-sm` semibold, tabular, `control-text`, 32 px high and at least 32 wide, 44 under a coarse pointer; each press goes to the next speed and back to 1×), the **mute** key (`speaker-high` / `speaker-x`, 16 px, same sizes) and, with a mouse only, the **volume** slider (`volume-width` 72 px, `volume-accent`, 0 to 100 %): phones use their own volume buttons. Controls hovered: `control-background-hover` and `control-text-hover`. The volume and mute state are the remembered ones every player shares (v0.56).
- **The sound's shape**: unknown at first, so every bar stands at `wave-placeholder-level` (0.16): a flat, honest line, never an invented shape. The first time the sound plays, if the file is at most 10 MiB and the sound at most 15 minutes long (as the player reads it; 10 MiB of silent Opus or FLAC last hours), the client fetches it again (the browser revalidates it by entity tag), decodes it at 8 kHz (`OfflineAudioContext`; the desktop with `mellow-media`'s Symphonia clip decoder, same rule), takes the loudest sample of each 48th and scales them so the loudest bar fills the box. The shape and the length are kept in memory for the session (200 sounds), never on disk: a shared computer keeps no trace of what was heard. When the shape arrives the bars grow to it over `motion.duration.base` with `easing.enter` (`transform: scaleY`, once; at once under reduced motion). Larger files and longer sounds keep the line; a sound whose shape could not be read keeps it too and is not asked again in the session. A sound found longer once decoded than its header said is dropped before its samples are walked. A server-computed waveform would show it before the first play (open question 42).
- **Seeking**: the waveform is a slider over the whole sound. A press or a drag puts the playhead there; before the length is known, the press is kept and the sound starts there when played. Keys on the focused waveform: Left and Down go back 5 s, Right and Up forward 5 s, Page Down and Page Up a tenth, Home and End to the ends, **Space plays or pauses**. Focus draws the ring around the waveform's box (`radius.xs`). Under a coarse pointer its target is 44 px high.
- **States**: *ready* (nothing loaded: `preload="none"`, each request decrypts the whole file on the instance; flat or known shape; the time once known); *loading* after a press (key already apricot with `pause`; "Chargement…" in place of the time after `motion.delay.loading-notice`, 340 ms, so a quick start does not flash it); *playing*; *paused*; *ended* (every bar played, `wave-played-paused`; play starts again from the beginning); *connection lost* (the instance stopped serving it: the key goes back to play; pressing it loads the file again from where it stopped, since a media element in error never fetches again by itself; a line under the controls says "Le son ne se charge plus. Appuie sur Lecture pour réessayer." in `error-text` with `warning-circle`); *offline* when pressing play ("Hors ligne : ce son ne peut pas se charger."); *unreadable* (the browser cannot decode it: the card becomes the download card with "Impossible de lire ce fichier ici. Télécharge-le pour l'ouvrir dans une autre application.", the focus moving to its name, as before); *sending* (in the outbox: the file card without links, as before).
- **Accessibility**: the card is a group named "Audio {nom}". Tab order: name link, play key ("Lire {nom}" / "Mettre en pause {nom}"), waveform (a slider named "Position dans {nom}", its value spoken "5 s sur 14 s" through `aria-valuetext`), speed ("Vitesse de lecture : 1,5 fois"), mute ("Couper le son" / "Rétablir le son"), volume ("Volume", "80 %"). Nothing plays by itself; starting one sound pauses any other (ADR-0038).

| Key | Français | English |
|---|---|---|
| `playSound` / `pauseSound` | Lire {nom} / Mettre en pause {nom} | Play {name} / Pause {name} |
| `soundPosition`, `soundPositionValue` | Position dans {nom}; {écoulé} sur {durée} | Position in {name}; {elapsed} of {total} |
| `playbackSpeed` | Vitesse de lecture : {vitesse} fois | Playback speed: {speed} times |
| `muteSound` / `unmuteSound` / `soundVolume` | Couper le son / Rétablir le son / Volume | Mute / Unmute / Volume |
| `soundLoading` | Chargement… | Loading… |
| `soundOffline` | Hors ligne : ce son ne peut pas se charger. | You're offline, so this sound can't load. |
| `soundStopped` | Le son ne se charge plus. Appuie sur Lecture pour réessayer. | The sound stopped loading. Press play to try again. |
| `byChannel`, `lasting`, `inPlaylist`, `playlist`, `openOnYouTube` (link cards) | , par {chaîne}; , durée {durée}; , dans une playlist; Playlist; Ouvrir sur YouTube : {titre} | , by {channel}; , {duration} long; , in a playlist; Playlist; Open on YouTube: {title} |
| Desktop only: `nowPlayingInPlayer`, `showPlayer` | En lecture dans le lecteur; Afficher le lecteur Mellow : {titre} | Playing in the player; Show the Mellow player: {title} |

#### GIFs

- Web (v0.51, ADR-0042, [docs/design/web-gif-picker.md](docs/design/web-gif-picker.md), `component.gif.message-*`): a message whose whole text is one `https://static.klipy.com` (or `static1`, `static2`) address of a picture (`.webp`, `.gif`, `.jpg`, `.png`) or a clip (`.mp4`, `.webm`, muted and looping) shows the GIF itself, without link text, named "GIF de KLIPY", when the instance has GIFs (otherwise the link stays). It is always 224 px high; its width follows its shape (a square until it loads), at most 400 px and the column, and a wider picture is letterboxed on `attachment.image-placeholder`, `radius.md`: the height never changes, so the list does not move. It plays as custom emoji do; with reduced motion and without "Toujours animer", its first frame stays on a canvas with a "GIF ▶" key on the media stage ("Lire le GIF", `aria-pressed`, 44 px under a coarse pointer). A GIF that cannot load gives the link back. Words around the address, a second address or `<…>` keep the link. Stars from messages are not offered: the address does not hold Klipy's slug.

#### Checklists and progress bars

- Web (v0.55, ADR-0047, [docs/design/web-checklists-and-progress.md](docs/design/web-checklists-and-progress.md)) and desktop, redesigned 2026-11-15 (`component.checklist.*`, `component.poll.*` for the well): each is its card alone, the poll's well (`surface.sidebar`, 1 px `border.divider`, `radius.md`) but **600 px at most** and 12 px of padding (4 px below a 360 px card, phones, where rows keep 8 px instead of 12). A **checklist** heads with the `list-checks` glyph at the box size (22 px, `text.muted`) and its title (`type.heading-md`), inset like the rows so the glyph sits over the column of boxes, centred on the title's first line; under it the **level**: one segment per item (6 px tall, 2 px apart, `radius.full`), the first *done* in `checklist.meter-fill` (`accent.indicator`), the rest in `checklist.meter-track`, and the figure "3/5" (`type.body` semibold, `text.heading`), replaced by `check-circle` + "Tout est coché" in `text.positive` once every item is ticked. The level is `role=progressbar` named by the title, `aria-valuetext` "3 sur 5 faites", with a polite live region saying each change but not the first value. Then one **row** per item, no border: 44 px at least (10 px above and below a 24 px line), `radius.sm`, `state.hover` under the pointer; a 22 px box (`radius` 6 px, 2 px edge in `text.muted`, `text.heading` under the pointer, `border.strong` when inert) centred on the first line (offset computed from `type.message` and the box size), and the item in `type.message` (`text.normal`) that wraps and is never truncated. Ticked: the box fills with `accent.indicator` and its 14 px check (`surface.chat`) grows in (`motion.duration.settle`, settle curve; at once under reduced motion; never on first render), the text dims to `text.muted` and is struck through, and "{nom} · {quand}" follows in `type.body-sm` (`text.secondary` name, `text.muted` time, `messageTimestampLabel`: "Aujourd'hui à 14:32"). The row is a `role=checkbox` named by the item's text alone and described by "Cochée par {nom}, {date complète}"; on the web the button stretches over its row (`::after`) so the "who" line ticks too while staying outside its name (WCAG 2.5.3). A reader who may not tick sees inert boxes and, under the rows, "Lecture seule : tu ne peux pas écrire ici." when they may not write, else "Tu ne peux pas cocher cette liste."; a pending card shows as it will arrive, inert, without that line. Its author, or "Gérer les messages" in a server channel, gets **Modifier la liste**, a quiet button (pencil, `type.body` medium in `text.secondary`, `text.heading` and `state.hover` under the pointer, 32 px tall, 44 px under a coarse pointer); in editing, items become text fields (Enter or blur renames) with a trash button except on the last, then "Nouvel élément" and **Ajouter** (secondary button) up to 25, and **Terminé** with a check. A **progress bar** takes the same frame, header, a continuous level in the same colours (filled from its leading side, easing over `motion.duration.slow`), read "40 %" out of 100 and "3/5" otherwise, and "Mettre à jour" (author or moderator) as the same quiet button, opening its dialog filled in.

#### Polls

- Web (v0.52, ADR-0043, [docs/design/web-polls.md](docs/design/web-polls.md), `component.poll.*`): a poll message is its card alone (the message has no text): the file card's well (`surface.sidebar`, 1 px `border.divider`, `radius.md`, 432 px at most, 12 px padding), the question (`type.heading-md`, `text.heading`), a hint in `text.muted` while it is open, the answers, then the footer. An answer row is `surface.chat` with a 1 px `border.divider` edge (`border.strong` on hover while you may vote; `accent.indicator` on your own), `radius.sm`, 40 px at least (44 px under a coarse pointer), growing with wrapped text: an 18 px mark (a circle for one choice, a 4 px-radius square for several; `text.muted` ring, filled `accent.indicator` with a `surface.chat` dot or check once yours), the answer in `type.message`. With results shown, the row fills from its leading side to its share: `component.poll.bar` (dusk 340 / 890) behind others' answers, `bar-mine` (apricot chip dark / `ref.apricot.bar-light`) behind yours; a 56 px column at the trailing end holds "2 votes" (`type.body-sm`, `text.secondary`) over "67 %" (`type.body` semibold, `text.heading`), a button to the voters when anyone voted. Below `poll.compact-width` (360 px of card, phones) the column keeps only the percentage, without its 56 px minimum (the voters button keeps the hit target, `size.hit-web-min` under a coarse pointer) and with `space.2xs` of inline padding, the answer's trailing padding also `space.2xs`, the count staying in the row's and the voters button's accessible names, so an answer keeps 20 to 30 px more. Results show once you voted, once the poll ended, or after "Voir les résultats" (a local toggle). Ended: no hint, the leading answers semibold with a 16 px crown in `text.heading`, the marks inert. Pending (in the outbox): the card as it will arrive, nothing pressable. A poll is never edited, forwarded or copied as text; it is pinned, replied to, reacted to and deleted like any message.

#### List states

| State | Presentation |
|---|---|
| Initial load | 5 static message skeletons (avatar circle, name bar, 1–3 text bars) |
| Loading older history | 3 skeletons at the top; scroll position stays stable |
| Beginning of channel | Discord's channel-start hero: a 68 px circle with the channel icon, "Welcome to #general" (`type.display`), "This is the start of the #general channel." and the topic, then "Edit channel" (if allowed) |
| Empty channel | Same hero; composer placeholder "Message #general" |
| Error (initial) | Replaces the skeletons: "Couldn't load messages in #general. The instance didn't respond." with "Try again" |
| Error (older history) | Inline at the top: "Couldn't load older messages." with "Try again"; newer messages stay visible |
| Offline | Cached messages shown; info pill at the top: "Offline. Showing saved messages." |
| No access (permissions changed) | "You no longer have access to #general." with "Go to #welcome" (first accessible channel) |
| Messages from someone you blocked (web, ADR-0025) | Each run of consecutive messages by one blocked author folds into one row in the message column: a `prohibit` icon in the avatar column, "2 blocked messages" in `component.message.blocked-text` and a "Show" button (`blocked-action-text`, `aria-expanded`); shown, the messages follow the row and the button reads "Hide", for the visit (remembered by message, so an older page extending the run keeps it shown and the reading position). The row takes the list's one Tab stop like a message, where Enter or Space toggles it, and its button stays out of the Tab order (7.2). The "New" divider sits above the folded row when it holds the first unread message, and above the message itself once shown, never twice. Such messages are never announced; a reply to one, and its pinned copy in the pins panel, read "Blocked message", and Jump from the pins panel shows the run first. The member list and the profile keep working. |

### 5.5 Composer

Layout: a `surface.input` field with `radius.lg` whose base row is `size.dock.height` (56) high, `size.dock.margin` (8) above the sheet's bottom and aligned with the user card (4.2), 16 px side margins, with the typing indicator's 24 px row above it (not below, as on Discord, so the composer and the user card share a bottom edge). Attach button (`⊕`, 24 px) on the leading side; emoji button on the trailing side when the emoji picker ships (section 9). Desktop has no send button by default, as on Discord (`Enter` sends); the accessibility setting "Show send button" adds one. Android always shows the send button. On the web (WP1 of the 2026-11 note) the placeholder stays on one line and ends with an ellipsis when the field is narrower (Chrome hides the ellipsis while the field has focus; the full text stays the field's accessible name), the 44 px buttons of a coarse pointer keep the base row at 56 px, and the emoji and GIF pickers open their own `gap` token above the composer's top edge, never over it.

- Placeholder: "Message #general", "Message @Ana" in conversations, or "Message #general on chat.example.org" when ≥ 2 instances are connected.
- Markdown is typed as plain text (the composer field cannot render inline styles, section 9) and rendered in messages as in 5.4.
- Shortcuts: `Ctrl+B` and `Ctrl+I` wrap the selection in bold and italic markers. `Ctrl+E` is reserved for the emoji picker, as on Discord. Web (v0.50): `Ctrl+B` bold, `Ctrl+I` italic, `Ctrl+U` underline, `Ctrl+Shift+X` strikethrough (`Cmd` on macOS); they keep the selection selected and take the marks off when pressed again; spaces at the selection's edges stay outside the marks; without a selection they write an empty pair around the caret, except `Ctrl+U`, which then stays the member list's shortcut.
- "/" menu, web (v0.50, [docs/design/web-slash-menu.md](docs/design/web-slash-menu.md)): `/` at the start of the message or of a line (only spaces before it) opens "Mise en forme et commandes" in the suggestions list, 416 px at most (`component.composer-suggestions.command-list-width`), the same keys as `@`. A row is a 24 px glyph box, the command's name, its description (`text.secondary`, truncated first) and the Markdown it writes as an inline-code chip (`component.message.code-background`, `text.normal`, `type-code`). Order before typing: Titre 1, 2, 3, Gras, Italique, Souligné, Barré, Spoiler, Code, Bloc de code, Citation, Liste à puces, Liste numérotée, Lien, `shrug`, `tableflip`. Typing narrows: the reader's name starting with the query, then an English name or Markdown word (`h1`, `ul`, `ol`, `blockquote`, `url`, `strong`, `strike`), then a word inside a name; ties keep that order; case and accents ignored; nothing found closes the list. Choosing replaces the "/query" (and the spaces before it, for line commands): `# `, `## `, `### `, `> `, `- `, `1. ` start the line; marks become an empty pair with the caret inside; a code block opens with the caret on its empty line; a link writes `[texte](https://)` with "texte" selected; `shrug` and `tableflip` write `¯\_(ツ)_/¯` (escaped) and `(╯°□°)╯︵ ┻━┻`. One undo step gives the "/query" back. The field stays plain text: live formatting comes later (section 9).
- Polls, web (v0.52, ADR-0043, 6.82): "Sondage" / "Poll" in the "/" menu (found by "/sond", "/poll", "/vote"), only where you may create polls; it removes the "/query" and opens "Créer un sondage". Chosen over a sixth composer button (the row already holds attach, GIF, emoji and, on phones, send; at 320 px the field would lose its width) and over turning the attach button into a menu (one click to files is a habit worth keeping).
- Checklists and progress bars, web (v0.55, ADR-0047, 6.85, 6.87): "Checklist" and "Progression" / "Progress bar" in the "/" menu after "Sondage" (found by "/checklist", "/todo", "/progression", "/progress"), only where you may create them; each removes the "/query" and opens its dialog.
- GIFs, web (v0.51, ADR-0042, 6.80): when the instance has a Klipy key, a **GIF** button (`gif`, "Choisir un GIF") sits before the emoji button and opens the GIF picker; picking sends the GIF as its own message (a reply in progress goes with it, the text being written stays). Without a key, no button.
- Autocomplete popovers (`surface.popover`) for `@`, `#` and `:` (emoji shortcodes), above the field, navigable with arrows, `Tab`/`Enter` to insert, `Esc` to close.
- Custom emoji, web (v0.27, 6.58): `:` then two name characters, at the start or after a space, opens "Emoji matching :pa" above the field: the open server's emoji (names starting with the query first), then built-in emoji by their first search word, ten at most, as context-menu rows (`component.custom-emoji.suggestion-*`). Up and Down wrap, Enter or Tab inserts, Esc hides them until the word changes, a click inserts without moving focus; the field carries `aria-activedescendant` and a polite count. Choosing writes `:name:` and a space; `@` opens people the same way (v0.42: avatar, shown name, `@username`; choosing writes `@username`; v0.47: then `@everyone` with "Notifie tout le salon" for holders of "Mentionner @everyone et tous les rôles", then the roles the writer may mention, highest first, with their colour dot and "Rôle", in server channels only; choosing a role writes `@Name`, sent as `<@&id>` (outside code, not after a backslash, never a name that is someone's username or "everyone", longest name first)); on send (and when an edit is saved) every `:name:` of the open server's emoji, whatever the case, outside code and not after a backslash, becomes `<:name:id>` or `<a:name:id>`; the length counter counts that converted text. The emoji button (smiley, trailing) and `Ctrl+E` open the picker for the composer; a pick goes in at the caret.
- Sending: `Enter` sends, `Shift+Enter` inserts a new line (desktop). Android: Enter inserts a new line and the send button sends; a setting swaps this for hardware keyboards.
- Edit mode: `Up` in an empty composer edits your last message inline. The message shows "Esc to cancel · Enter to save" with the two words as link buttons, as on Discord. Saving an empty message asks to delete it. Desktop: the field (`component.message.editor-*`, `surface.input`, `radius.md`) takes focus with the caret at the end; `Shift+Enter` inserts a new line; saving unchanged text just closes the editor; focus returns to the composer. Near the limit the editor shows the composer's characters-left counter; a too long text is not saved and says why under the field. When the instance refuses an edit, the editor reopens with the typed text (or, if another message is being edited or the chat moved on, keeps it for that message's next edit).
- Reply mode: a bar attached above the field (`surface.sidebar`): "Replying to Ana", a "@ On/Off" toggle for pinging the author (on by default, accessible label "Mention Ana"), and a close button (`Esc`). Desktop (`component.composer.reply-bar-*`): the field's top corners square off under the bar, the composer takes focus when a reply starts, and the close button is a filled x-circle labelled "Cancel reply"; the "@ On/Off" toggle comes with mention notifications.
- Action errors: when an edit or delete fails, one line in `text.danger` sits above the composer (or the reply bar) and is announced assertively.
- Attachments: attach button, drag and drop anywhere on the chat pane (overlay "Drop to attach to #general"), or paste. An attachment tray above the field shows thumbnails with "Add a description" (alt text), "Mark as spoiler" and "Remove". Upload progress is shown per file. Upload errors: "photo.heic is 48 MB. chat.example.org accepts files up to 25 MB."
- Attachments in the web client (first version, ADR-0020: upload first, then send):
  - The attach button ("Attach files", `plus-circle`, `composer.attach-button-size`) sits at the leading end of the field, only where the user has "Attach files" (and can send). It opens the browser's file picker (several files at once).
  - Dragging files over the chat pane shows the drop overlay: the window scrim, then an apricot card (`drop-overlay.*`, `accent.fill`, `text.on-accent`) with a dashed inner outline marking the drop zone, the `file-arrow-up` glyph, "Drop to attach to #general" (or "@Ana") and "You can add a message before sending." It is the screen's one loud moment, as Discord's blurple drop card is. It never takes focus and has no controls, so it cannot trap the keyboard; the attach button does the same job. Without "Attach files", the pointer shows that dropping is refused and no overlay appears. A file dropped elsewhere in the window is refused rather than opened by the browser, which would leave Mellow.
  - Pasting files into the field attaches them; pasted text stays text.
  - Each file uploads at once into the tray, inside the composer box above the field, separated by `composer.tray-divider` and scrolling sideways when full. Items (`composer.tray-item-*`, 160 px, `surface.sidebar`): a 4:3 preview (the image, contained, or the apricot file glyph), the name middle-truncated, then "Uploading…" (preview at half opacity) or the size once uploaded. A video first says "Compressing… 42%" ("Compression… 42 %"; preview at half opacity, ADR-0046) with a "Send the original" link ("Envoyer l’original", the Retry link's style, labelled "Send the original of clip.mov") that stops compression and uploads the file as it is; Remove cancels it. A failed upload keeps its item with a 1 px `text.danger` outline, a warning icon, the reason and a "Retry" link (the message row's, labelled "Retry uploading photo.png"); it is not sent. An upload that outlives its deadline (one minute plus the time the file takes at 256 kbit/s) fails the same way, so a stalled link never blocks Send. Each item has a Remove button (trash, the hover-bar button) labelled "Remove photo.png"; removing stops its upload and returns focus to the field. Upload results are announced politely ("photo.png uploaded.", or the error).
  - At most 10 files per message; extra files are not added and "You can attach up to 10 files to one message." appears in the action error line.
  - Within 500 characters of the instance's limit (4 000 characters or 8 000 bytes), a counter shows the characters left at the end of the composer row, in the placeholder colour, then in `text.danger` and negative once over; screen readers hear it as "120 characters left" / "419 characters too many" through the field's description. Over the limit Enter does not send, the phone send button is dimmed, and the error line says "Messages are at most 4,000 characters. Split this one into several messages." until the text fits again.
  - Send works with text, files, or both. While a file is still uploading, Enter does not send and the error line says "Your files are still uploading. Send again once they're done."; the phone send button is dimmed. Sending clears the tray; failed items are dropped with it.
  - Each channel keeps its own tray, like its draft.
- Length: a counter appears at 90 % of the instance limit ("3,620 / 4,000"); beyond the limit it turns `text.danger`, sending is blocked and the field's accessible description says "Message is 120 characters too long."
- Typing indicator: in its 24 px row above the composer (above the reply bar when there is one), `type.typing`, `text.secondary`, with three dots: "Ana is typing…", "Ana and Léo are typing…", "Ana, Léo and 2 others are typing…", "Several people are typing…" (beyond 5); in French « Ana écrit… », « Ana et Léo écrivent… », « Ana, Léo et 2 autres écrivent… », « Plusieurs personnes écrivent… ». The row keeps its height when empty, so the composer never jumps. It is not announced by screen readers.
- Read-only channel (no "Send messages"): the field is replaced, as on Discord, by "You do not have permission to send messages in this channel." in `component.composer.locked-text` (`text.muted`, 4.80 dark / 5.51 light on `surface.input`) on the same `surface.input` field, same size and position, without the attach button. It is plain text for screen readers, never focused; nothing that would focus the composer (a reply starting, "Jump to present", "Try again", closing a dialog) moves focus there. The reply bar never shows, and `Up` to edit is unavailable since it lives in the composer. At narrow widths the sentence wraps and the field grows to fit it.
- Offline: the composer stays usable; sent messages are queued (5.4).
- Draft: unsent text and reply state are kept per channel across channel switches and app restarts.

### 5.6 Conversations (Messages)

- Home shows conversations in the channel-sidebar column, as on Discord: a "Find or start a conversation" button at the top (opens the quick switcher), then a "Direct messages" category header with a `+` button ("New message"), then conversations sorted by last activity, each a 42 px row with avatar and status dot (group: stacked avatars), name, and the instance label when ≥ 2 instances are connected. Unread conversations use `text.heading` and also appear as avatars at the top of the rail.
- New message: the people picker of 5.6.2 (web, ADR-0026). It lists your friends only (a group is made of friends of whoever adds them), up to 9 others for a group. Conversations cannot mix instances; once several instances are connected, the picker explains: "People from different instances can't be in the same conversation yet."
- Group conversation (web, 5.6.2): its own name, or its people's names until renamed; the group avatar and the member count in its row and the chat header; "Add friends to the group" and the member toggle in the header; "Add friends", "Rename group" and "Leave group" in the members side sheet.
- Empty (web, WP8 of the 2026-11 design pass): a short title "No conversations yet" (`type.channel-name`, `text.heading`), one sentence "Message a friend, or someone from a server's member list." (`type.body-sm`, `text.secondary`) and "New message" (secondary, never apricot: Home's key already is), which opens the same people picker as the header's `+`.
- Desktop, until "New message" and the quick switcher exist: the header reads "Direct messages" as plain text (no menu), the list starts with the "Direct messages" category header (no `+`), rows share the channel rows' colours, unread pill and selection, and the empty state has no button, since conversations start from a member's profile popout. In a conversation the chat header shows the `at` icon and the name, the hero shows the name as its title and "This is the beginning of your direct message history with @Ana.", errors read "Couldn't load messages with @Ana.", and the member list and its toggle are hidden.
- Someone you blocked (web, ADR-0025): the conversation stays readable and the composer is locked like a read-only channel's, saying "You blocked Ana. Unblock them to send messages." (« Tu as bloqué Ana. Débloque cette personne pour lui écrire. ») with a secondary "Unblock" button; once unblocked, the composer comes back with focus. When the other person blocked you, nothing changes on your side: sending fails with the usual refusal, so the block is never revealed.
- Error and offline: as in 5.4.

### 5.6.1 Friends (web, ADR-0025)

Home with no conversation open is the Friends space, in the sheet. It is reached from the Home button and from the **Friends** row at the top of the conversation list (`users` icon in the avatar column, `type.channel-name`, the red badge of 2.3 counting requests received; accessible name "Friends, 2 friend requests"). The tab chosen is kept while the tab of the browser lives.

```
wide (sheet)                                                      phone (full bleed)
┌───────────────────────────────────────────────────────────┐   ┌──────────────────────────┐
│ [u] Friends | [Online] All  Pending (2)  Blocked  {Add}   │   │ = [u] Amis               │
│                                                           │   │ [En ligne] Tous  Att.(2) │
│ Online                                                3   │   │ Bloqués {Ajouter un ami} │
│ (A*) Ana                                      (m)  (...)  │   │ En ligne              3  │
│      Online                                               │   │ (A*) Ana      (m) (...)  │
│ (B-) Bob                                      (m)  (...)  │   │      En ligne            │
│      In a meeting until 15:00                             │   └──────────────────────────┘
└───────────────────────────────────────────────────────────┘
[u] users icon   (2) red badge   {…} apricot Add friend tab   (m) Message   (...) More
```

- **Header**: `users` and "Friends" (`type.heading-md`) as the chat header's name, a divider, then the tabs (`role="tablist"`, arrows, Home and End move and choose). On phones the tabs wrap onto their own rows under the title instead of hiding off the edge. Tabs are 32 px pills (`component.friends.tab-*`, 44 px under a coarse pointer); the selected one takes `state.selected`. **Add friend** is filled apricot (`add-tab-*`) until it is open, then becomes apricot text, so the Send button below is the screen's only apricot fill (1.2). It is apricot text too while the empty Online or All tab shows its own "Add friend" button (WP8 of the 2026-11 design pass): two fills for one action was one too many.
- **Rows** (`component.friends.row-*`, 60 px): avatar 32 with the status shape for friends online (offline friends dimmed, as in 5.7), the name in `text.heading`, then a detail line in `text.muted`: the custom status or the status name for friends, "Incoming friend request", "Outgoing friend request" or "Blocked". Round 36 px actions on `surface.input` (44 px under a coarse pointer), each named with the person ("Message Ana", "Accept Ana's request"): Message and More for friends; Accept (turns green on hover) and Ignore (red) for requests received; Cancel for requests sent; a secondary "Unblock" button for blocks. Groups use the member list's headers: "Online 3", "All friends 4", "Received 2" then "Sent 1", "Blocked 1".
- **More** opens a menu under the button (6.33 keyboard): Remove friend (`user-minus`) and Block (`prohibit`), both danger. A right-click, a long press or `Shift+F10` on any row (web, v0.23) opens the person's whole menu (5.7): Message, the request's Accept and Ignore or Cancel request, or Unblock, Copy user ID, Remove friend, Block. Each opens the destructive dialog of 8: "Remove Ana from your friends?" / "Ana won't be in your friends anymore. To be friends again, one of you sends a new request." / "Remove friend"; "Block Ana?" / "Ana won't be told. You won't be able to message each other or send friend requests, their messages in servers will be hidden, and they'll leave your friends." / "Block Ana". Cancel has focus.
- **Results** are read out by a polite live region ("You're now friends with Emma.", "Request to Hugo cancelled.", "Gabin was unblocked."); when the focused row leaves, by your action, a confirmation or someone else's (a request cancelled, a friend going offline under Online), focus moves to the row now in its place, else the selected tab; focus you moved elsewhere stays. Rows wait for the instance independently. A removal the instance no longer finds (already done elsewhere) counts as done. The More menu and a Remove or Block confirmation close by themselves if that person stops being a friend meanwhile. Arrow keys move along the tabs without leaving them; only a click, Enter or Space on Add friend moves focus into its field. A refusal shows above the list in `text.danger` with `warning-circle`, in an alert: "Couldn't accept Emma's request: too many attempts. Wait a moment and try again."
- **Add friend**: "Add friend" (`type.heading-lg`), "You can add friends with their username on chat.example.org.", then one bordered field with "Send friend request" (primary) inside it, as on Discord; under `component.friends.username-min-width` the button wraps under the name and spans the field. The answer appears under the field with a check in `text.positive` or `warning-circle` in `text.danger`, in a polite live region: "Friend request sent to Ana.", "Ana had asked you too: you're now friends.", "You already asked Ana. The request is waiting for their answer.", "You're already friends with Ana.". A missing account, yourself and someone who blocked you (or whom you blocked) all read "Hm, that didn't work. Check the username and try again."; RATE_LIMITED reads "You've sent a lot of requests. Wait a moment, then try again."; LIMIT_REACHED "You have as many friends and sent requests as an account can. Cancel a request or remove a friend to add someone new."
- **Empty tabs**: Melli at `component.friends.empty-melli-size` above one sentence (`type.body-lg`, `text.secondary`). No friends at all (Online and All): idle Melli, "No friends yet. Add someone by their username and they'll show up here.", "Add friend" (primary) and, when you are in no server, "Add a server". Online with friends all offline: Melli `sleeping`, "None of your friends are around right now." Pending: "No pending requests. Requests you send or receive wait here." Blocked: "You haven't blocked anyone."
- **Motion**: changing tab gives the panel the channel switch's small rise (`mw-rise`, `motion.duration.base`); nothing else moves except Melli. Reduced motion: at once, and Melli still.
- **Loading and offline**: the space appears with the first `Ready`, so it is never half loaded; before it, the sheet says "Loading your servers and conversations…". While reconnecting, the lists keep the last known state and actions answer with the network reason.
- **Add by friend code** (ADR-0048): under the name form, a second form of the same shape, "Add by friend code" (`type.heading-lg`), "Their code finds them whatever their name, even after they change it.", a field with the placeholder "XXXX-XXXX" and the same Send button and answers (case, dashes and spaces are ignored; a missing code reads like a missing name). Under it, your own friend code (the block of 5.9).
- French: « Amis », « En ligne », « Tous », « En attente », « Bloqués », « Ajouter un ami », « Ajouter par code ami », « Envoyer la demande d’ami », « Retirer l’ami », « Bloquer », « Débloquer », « Hum, ça n’a pas marché. Vérifie le nom ou le code ami et réessaie. ».

### 5.6.2 Group conversations and the people picker (web, ADR-0026)

A group holds up to 10 people, you included. Anyone in it adds their own friends, renames it and leaves; only its owner removes others; when the owner leaves, the person with the lowest id owns it. Everyone writes, whatever their relationships: someone you blocked stays, and their messages fold as in servers (5.4).

```
navigator row                       chat header (wide)
┌──────────────────────────────┐    ┌────────────────────────────────────────────────────────────┐
│ (A(B) Week-end à Lyon        │    │ (A(B) Week-end à Lyon | 5 members   [Go to… Ctrl K] (p)(+u)(uu) │
│       5 members          (3) │    └────────────────────────────────────────────────────────────┘
└──────────────────────────────┘
(A(B) two faces, the front one cut out of the surface   (+u) Add friends to the group   (uu) members

people picker (dialog)                              members side sheet
┌──────────────────────────────────────┐            ┌──────────────────────────────┐
│ New message                          │            │ Members                    x │
│ Pick one friend to message them, or  │            │ Add friends            [+u]  │  apricot
│ several to start a group.            │            │ Rename group            [/]  │
│ Search your friends                  │            │ Leave group            [->]  │  red
│ ┌──────────────────────────────────┐ │            │ Members                    5 │
│ │ [(C) Chloé x] [(A) Ana x] A frie…│ │            │ (A*) Ana                [-u] │  owner only
│ └──────────────────────────────────┘ │            │ (P*) Paul                    │
│ You can add 7 more friends.          │            │      Owner                   │
│ (A) Ana   ana                   [x]  │            └──────────────────────────────┘
│ (B) Bob   bob                   [ ]  │
│ Group name (optional)                │
│ [ Chloé and Ana                    ] │
│                  Cancel [Create group]│
└──────────────────────────────────────┘
```

- **Entry points**: the `+` beside "Direct messages" in the navigator at Home ("New message", 44 px under a coarse pointer); in a group, "Add friends to the group" in the chat header (`user-plus`) and "Add friends" in its side sheet. Groups are also found by name, or by anyone in them, in the quick switcher (5.10), labelled "Group".
- **Picker**: one dialog (6.35) for both jobs. Title "New message" with "Pick one friend to message them, or several to start a group.", or "Add friends to Week-end à Lyon" with "They'll see the whole conversation, older messages included." (the newcomer reads the history, ADR-0026). A labelled search field ("Search your friends") holds the chips of the friends picked (`component.people-picker.chip-*`, each a button "Remove Ana"); it finds display names and usernames, ignoring case and accents; Enter after typing picks the first match and clears the search, Enter with nothing typed does the dialog's action, Backspace in an empty search takes back the last chip. Under it, in a polite live region: "You can add 9 more friends." (counting down; "That's as many people as a group can hold." at 0; checkboxes not picked are disabled then). The list (48 px rows, avatar, name, username, a native checkbox in `accent.indicator`) scrolls past 320 px. With 2 or more picked, "Group name (optional)" appears with the names it would show as its placeholder and "Leave it empty to show everyone's names." The action reads "Message" for one, "Create group" for several, "Add to group" in a group ("Opening…", "Creating…", "Adding…" while busy); it stays dimmed until someone is picked.
- **Picker states**: no friends at all: "You don't have friends to message yet. Add a friend by their username first." with "Add friend", which opens Friends on its Add friend tab; every friend already in the group: "All your friends are already in this group."; no match: "No friends match “zed”."; someone who stops being a friend meanwhile leaves the list and the chips by themselves.
- **Refusals**: creating answers NOT_FOUND when someone picked is no longer a friend or a block stands either way; the sentence never tells which: "Couldn't create the group: one of these people can't join it. Check your friends list and try again." Adding: "Couldn't add Ana to the group: they can't join this group. Check your friends list and try again.", or "…: the group is full." Adding several runs one request per person in the order picked; on a refusal the ones added are announced ("Ana and Bob joined the group.") and the rest stay picked.
- **Rows and header**: the group avatar (`component.group-avatar.*`): the first two other people at `face-scale` of the avatar, the second in front at the bottom trailing corner with a `ring-width` cut-out in the surface's colour; one face when one other is left; the `users` glyph on `neutral.fill` when you are alone. No presence on a group. Second line "4 members" (`member-count-text`, `type.body-sm`); accessible name "Week-end à Lyon, group, 5 members", then the unread state and mentions as for any conversation. Unnamed groups read "Ana and Bob", "Ana, Bob and Chloé", then "Ana, Bob and 2 others". The chat header shows the group avatar at 32 px, the name, and in the topic's place "5 members" (wide windows only). The hero uses the `users` glyph: "This is the beginning of your group conversation with Ana, Bob and 2 others."; the composer reads "Message Week-end à Lyon".
- **Side sheet**: the same card, place and behaviour as the member list (5.7: docked from 1064 px, an overlay below, `Ctrl+U`, Esc, remembered per group). Actions first, worded like the server menu: "Add friends" (`user-plus`, `text.accent`), "Rename group" (`pencil-simple`), "Leave group" (`sign-out`, `text.danger`). Then "Members 5" and everyone, you included, by name: presence on avatars as in 5.7, the owner's second line "Owner" (said in words, never by a mark alone), else the custom status. Accessible name "Ana, online, owner, custom status: …". For the owner, each other row ends with a round "Remove Ana from the group" (`user-minus`, turns red on hover).
- **Rename**: a dialog "Rename group", field "Group name" filled with the current name, the people's names as placeholder, "Leave it empty to show everyone's names.", "Save name". Result read out: "Group renamed to Board games." or "The group shows everyone's names again."
- **Leave and remove**: the destructive dialog of 8, Cancel focused. "Leave Week-end à Lyon?" / "You won't see this group or its messages anymore. Someone in it can add you back later."; for the owner "…, and Ana will own it. …"; for the last person "You're the last one here: the group and its messages will be deleted for good." / "Leave group". "Remove Bob from the group?" / "Bob won't see this group or its messages anymore. Someone in it can add them back later." / "Remove Bob"; "Bob was removed from the group." is read out and focus moves to the next row's Remove button.
- **Closing under you**: leaving, or being removed by the owner while the group is open, returns to Friends; the shell's polite live region says "You left the group “Week-end à Lyon”." or "You're no longer in the group “Week-end à Lyon”.", and focus that fell with the conversation goes to Friends' selected tab. Removed from a group that is not open: it leaves the list quietly.
- French: « Nouveau message », « Choisis un ami pour lui écrire, ou plusieurs pour créer un groupe. », « Chercher parmi tes amis », « Tu peux encore ajouter 7 amis. », « Nom du groupe (facultatif) », « Écrire », « Créer le groupe », « Ajouter au groupe », « Ana, Bob et 2 autres », « 5 membres », « Propriétaire », « Ajouter des amis », « Renommer le groupe », « Quitter le groupe », « Retirer Bob du groupe ? », « Tu ne fais plus partie du groupe « Week-end à Lyon ». ».

### 5.6.3 Private calls (web, ADR-0062)

A call is a conversation's voice session: anyone who may write in a one-to-one conversation or a group may call it, on the same engine as voice channels (cameras and screens included, no soundboard). Every phrase below is the French interface's; `en.ts` carries the English.

**Starting.** The header of a conversation gets a phone (`phone`, 24 px, the header's icon key), first of its keys and kept on phones: calling is what a conversation's header is for. Its name says whom: « Appeler Ada », « Appeler Atelier ». While a call goes on there it becomes `phone-call` in `call-banner.icon` (apricot) and says « Rejoindre l'appel », or « Afficher l'appel » once you are in it. The profile modal (5.7.1) gets the same phone as a square secondary key between « Envoyer un message » and More (« Appeler Ada »); it opens the one-to-one conversation and calls. Both hide when `Ready.calls_enabled` is false, and in a one-to-one conversation with someone you blocked.

**Incoming call card** (`IncomingCallCard.svelte`, `component.incoming-call.*`). Shown for the oldest call ringing you, wherever you are in the app:
- A floating card at the top centre (`width` 360, `margin` 8 from the top and the edges, under the safe area on phones, where it spans the width less the margins): `surface.popover`, `radius.lg`, a 1 px `border.divider` outline and `elevation.high`. It lands from 8 px above with the settle curve (`enter-duration`, `motion.duration.settle`, scale from `dialog.enter-scale`); reduced motion makes it appear in place.
- One row: the caller's avatar (56 px; a group's picture for a group), their name in `type.heading-md` and « t'appelle » (« dans Atelier » for a group) in `type.body`, `sentence-text`; at the trailing end **Melli** (48 px) in its `incoming-call` state, rocking like a ringing phone. Melli is the ringing: nothing else on the card moves. Under Do not disturb Melli shows its still pose.
- Two keys sharing the width: **Refuser** (`phone-disconnect`, `decline-background` dusk at rest, warming to `danger.fill` under the pointer, as Disconnect does: declining ends nothing, the call can still be joined) and **Décrocher** (`phone`, the primary apricot button). Apricot, not green: it is Dusk's lamp for "for you, now", and green stays presence's colour.
- A hint line in `type.body-sm` when it matters: « Décrocher te fera quitter Salon. » (`phone-call`) while you are in a voice channel or another call; « Ne pas déranger : sans sonnerie » (`bell-slash`) under Do not disturb.
- Not modal: a call interrupts but never locks the app. Over an open dialog or drawer it is shown as a stacked modal (anything else under a modal is inert) on a transparent backdrop.
- Focus goes to Décrocher, except when the reader is typing in a field (Enter would then answer by accident) and under Do not disturb: focus then stays where it was, or, over a modal (where the browser would focus Refuser), rests on the card itself (`tabindex="-1"`), so Space and Enter press nothing. It returns where it was when the card goes. A `CALL_UPDATE` (someone else answering in a group) never reopens or refocuses the card: one card per ringing and quiet state. **Ctrl+Entrée** (Cmd+Entrée) answers from anywhere, as on Discord; **Échap** in the card declines. The card is a dialog named « Appel entrant »; an assertive live region reads « Ada t'appelle. Ctrl+Entrée pour décrocher. » once per call.
- Answering opens the conversation and the call view; declining stops the ringing on all your devices, and here at once: a late update that still lists you never brings the card back. The card goes when the call stops ringing you (answered elsewhere, declined, ended), and after 30 s on this device's clock at the latest, even if the end event is lost.
- The Home button's Melli rocks too (`incoming-call`), after connection trouble and Do not disturb, before unread messages.

**Sounds** (`CallAlerts.svelte`, a chunk loaded only while a call rings you or holds you: `call-alerts.svelte.ts`, `call-alert-plan.ts`, `call-audio.ts`), through the chime's Web Audio context, so they reach the output chosen for voices and stay silent until a gesture on the page allowed audio (a call arriving before any click rings silently and shows; the first gesture starts the ring):
- The ringtone (`design/sounds/`, « Friendly Chime », « Jingle of the Handbells » from 1 to 31 December by the device's date), looped at the voice output volume, stopped by the call's own events and after `CALL_RING_TIMEOUT_MILLISECONDS` at the latest, measured on this device's clock (the time left before the server's deadline, never more than the whole timeout, and the whole timeout when a clock ahead makes the deadline look past). A browser that cannot read Ogg Opus rings with the call-waiting notes every 2 s.
- Already in a call or a voice channel: one call-waiting cue (E5 then C5, soft), no ring.
- Do not disturb: nothing, the card still shows.
- The caller: the waiting tone, a 425 Hz sine 1 s on and 4 s off, softer than the chime, until someone answers or ringing ends.
- One sound per ringing call, chosen when it starts: answering (which puts you in the call a moment before it stops ringing you) never plays the cue.
- The call's message never chimes: it rings with its call.

**Browser notification** while the window is hidden or unfocused, when desktop notifications are on (docs/design/web-notifications.md): « Ada t'appelle », « Appel entrant sur Mellow », kept until clicked or until it stops ringing; a click focuses the window on the conversation. Never under Do not disturb.

**Calling** (the caller's view). The call view (6.75) opens in the sheet's place, its header naming the conversation with `phone-call`; while the others are rung, the stage shows their face (80 px, a group's picture for a group) and « Ça sonne chez Bruno… » (`role="status"`) instead of your lone tile, and the layout toggles hide. The voice panel's second line says the same. The control band's last key is « Raccrocher ».

**In a call.** The voice channel's call view and voice panel (5.3), for a conversation: the header and the view are named « Appel avec Ada »; the panel's second line is « Appel avec Ada », a link back to the conversation; no soundboard; Disconnect reads « Raccrocher ». Others joining and leaving play the voice channels' soft cues and are read out (« Ada a rejoint l'appel. »). People you blocked start with their sound off for you (« muet pour toi »), as `is_muted_by_default_in_calls`; a stored choice wins.

**Join banner** (`CallBanner.svelte`, `component.call-banner.*`). Over the conversation under its header, like the unread bar (which moves under it), so the rows being read do not move: `mention.background` wash (for you, now), `radius.md`, 44 px, `phone-call` in `accent.indicator`, « **Appel en cours** · 2 personnes dedans » and a small primary key « Rejoindre » (`phone`). While you are in the call with the view closed, the key is « Afficher l'appel », a quiet text key. A call ringing you shows the card instead.

**The call's message** (`CallMessage.svelte`, `component.call-message.*`): the caller and the time as any message, then a 32 px disc and one line in `type.message`. « Appel en cours »: `phone-call` in `text.accent` on the mention wash, medium weight. « Appel · 12 min » (« moins d'une minute », « 1 h 05 »): `phone` in `text.secondary` on `surface.input`. « Appel manqué » (ended without you): `phone-x` in `text.danger` on `danger.wash`, red as phones say it, never by colour alone. « Appel sans réponse » (your own call that nobody answered: you were its only participant): `phone-x` in `text.secondary` on `surface.input`, quiet, since you missed nothing. No Edit, Forward or Copy text, as a poll; reactions, Reply and Delete stay. A reply's quote and a notification read « Appel ».

**Ends and errors** (in the voice panel's slot, the voice problem card's grammar; on phones also under the composer, where the reader pressed):
- The instance stopped (`server_stopping`): « Appel interrompu », « L'instance redémarre et a coupé l'appel. Rappelle dans un instant. », a notice, with « Rappeler ».
- No longer allowed (`missing_permissions` on joining, `permissions_changed` in the call): « Tu ne peux plus participer à cet appel. »
- Nobody answered (`VOICE_DISCONNECTED`, `call_ended`): « Personne n'a répondu », « L'appel s'est arrêté sans réponse : refusé, ou resté 30 secondes sans qu'on décroche. », `phone-x`, a notice rather than an error, and « Rappeler ».
- « Impossible d'appeler Ada » with: `409` « Un de tes appels sonne encore. Raccroche-le, ou attends qu'on te réponde. »; `429` « Trop d'appels d'un coup. Attends une minute, puis réessaie. » (with « Rappeler »); `404` « Tu ne peux plus appeler cette conversation. »; voice off « La voix est coupée sur cette instance. Son administrateur peut l'activer. »; anything else « L'instance n'a pas pu lancer l'appel. Vérifie ta connexion, puis réessaie. » (with « Rappeler »).
- The voice connection's own problems keep their sentences (5.3), naming the conversation.

**Desktop port** (GPUI): the same rules from `mellow_client_core::state::calls` (phase, sound, summary), the same tokens and copy; the card is a floating layer over the window content under the band (4.2), and the ringtone is played by the voice engine's output.

### 5.7 Member list and profile (the side sheet)

The member list lives in the **side sheet** (`component.side-sheet.*`): a card on `surface.navigator` with radius 16, opened by the member button in the chat header or `Ctrl+U`, closed by the same button, its own close button (« Fermer ») or `Esc` when focus is inside it. It is closed by default and remembered per server on each device, across visits. From 1064 px it docks beside the sheet and the sheet narrows; below, it slides over the sheet's trailing side with a scrim (focus moves into it and returns to the member button on close). Choosing a member opens their **profile modal** over the whole window (5.7.1); resting the pointer on them, or keyboard focus, first shows their **hover card** (5.7.2). The side sheet always stays the member list: it no longer turns into a profile with a back button (owner, 2026-11-14). Later, threads open in the side sheet too; pinned messages open in their own panel under the header's pin button (6.53), so the member list stays where it is. It slides in from the trailing edge over `motion.duration.slow` with the enter curve; reduced motion makes it appear at once.


- Groups: roles displayed separately ("hoisted"), highest first, each holding the online members whose highest such role it is; then "Online" for the other online members, then "Offline" for every offline member, as on Discord (web since v0.35, `memberListGroups`). Headings in `type.category` (sentence case), `text.muted`, 40 px headers, with the member count as a separate tabular number at the trailing end ("Moderators" … "2"), not joined with a dash. A role group's heading starts with the role's icon, picture or emoji, at the heading's text size (`component.role-icon.group-size`, `component.role-icon.gap` before the name: "[icon] Moderators"); a role without an icon shows nothing and keeps no space. The icon is decorative there, and plays like the role icons beside names (custom emoji's rule: the "Images animées" choice and reduced motion decide). Accessible name: "Moderators, 2 members".
- Row (42 px): avatar 32 with status dot, display name (`type.member-name`, the colour of the member's highest role that has one, adjusted to 4.5:1 on `component.member-row.background-hover`, the row's least contrasting background, in each theme (§2.3), which keeps it above 4.5:1 on the sheet too, otherwise `text.secondary`; `text.normal` on hover, a role colour stays), the member's role icon after it (`component.role-icon.member-size`), activity or custom status on a second line in `type.body-sm`, `text.muted`.
- Offline members: avatar at 50 % opacity, text at full contrast, role colour included (Discord dims the whole row, which fails AA for the name).
- Accessible name: "Ana, online, Moderator, custom status: Reviewing PRs". Web (v0.19): the custom status line is truncated with an ellipsis; offline rows show no shape (their dimmed avatar says it), online rows show online, idle or do not disturb.
- Large servers: offline members are not listed above 1,000 members ("Offline members are hidden in large servers.").
- Loading: row skeletons. Error: "Couldn't load members." with "Try again".
- Desktop (GPUI): follows 5.7.1 to 5.7.3 as written for the web, with `Esc`, focus return and the two layouts; the reduced popout of its first version is superseded. Where GPUI cannot blur what lies behind a window layer, the plain scrim is the design, not a degraded one.
- Avatars and banners (ADR-0021, web first): the profile card's strip (the modal's identity column, the settings preview) is the banner picture at `component.profile-popover.banner-image-height` (120 px, Discord's 5:2 banner across the 300 px card, cropped to fill), or the plain `banner-height` strip without one. Banner and avatar play animated here, as on Discord, except under reduced motion. The card follows `USER_UPDATE`, so a picture changed meanwhile shows at once. The card itself (`ProfileCard` on the web) is reused as the settings preview (5.9).
- Friends and blocks in the profile (web, ADR-0025): see the modal's actions (5.7.1). Block now waits in its More menu, with the confirmation of 5.6.1.
- Person context menu (web, v0.23): a right-click, a long press or `Shift+F10` on a member row, a friend row or a message's author: Profile (everywhere since the profile modal, 5.7.1), Message (not yourself or someone you blocked), then Add friend, or Accept friend request and Ignore request, or Cancel request, or Unblock; Copy user ID; then Remove friend (friends) and Block, danger, last. Requests, Unblock and Copy user ID wait in the menu and are read out; Remove friend and Block confirm in the dialog of 5.6.1.

- About me and links (web, ADR-0050): in the modal's details column (and the first two lines of About me in the hover card), two small-capital sections (`component.profile-popover.section-*`), read when the profile opens. "About me" shows inline Markdown only (bold, italics, strikethrough, spoilers, links) with its line breaks. "Links" lists up to five rows (28 px, 44 px on touch screens): the site's icon at 16 px on a 20 px white plate (`link-icon-plate`: many sites draw dark marks on transparency), fetched and stored by the instance, never by the browser, or the link glyph until then; the label with the host after it in brackets ("GitHub (github.com)"), or the host alone, in `text.link`, underlined on hover, opening in a new tab ("opens in a new tab" for screen readers). Nothing shows while it loads; a failure says "Couldn't load the About me and links." in muted small text.
- Role icon (web, ADR-0050): the member's highest role with an icon follows their name, 16 px in the member list (`component.role-icon.member-size`) and 18 px after a message author's name (`message-size`), a picture or an emoji, labelled and titled with the role's name (the row's accessible name ends with it).

#### 5.7.1 Profile modal (web, 2026-11-14)

Its one job: everything Mellow knows about one person, and the few things you can do with them. The primary action is "Envoyer un message". It is wider than tall on purpose: the person's own card stands on the left exactly as they framed it in Profile settings, and what you share with them reads on the right.

```
Window ≥ 752 px (720 + 2 × 16)
┌────────────── 300 ──────────────┬─────────────────── 420 ───────────────────┐
│ banner 300 × 120 (5:2, as framed)│                                       [×] │
│                                  │ À propos de moi                            │
│ ◖ avatar 80 ◗●                   │ Illustratrice à Lyon. Café, Svelte et      │
│ Chloé Martin ◆                   │ maquettes de l’Atelier.                    │
│ ● En ligne                       │                                            │
│ ┌──────────────────────────────┐ │ Liens                                      │
│ │ Relit les maquettes          │ │ ▣ Portfolio (chloe.example)                │
│ └──────────────────────────────┘ │                                            │
│                                  │ Rôles                                      │
│ [   Envoyer un message    ] [⋯]  │ [◆ Modération] [● Design]                  │
│ [       Ajouter en ami        ]  │                                            │
│                                  │ Membre depuis                              │
│                                  │ Mellow            Atelier                  │
│                                  │ 2 janvier 2026    14 novembre 2026         │
└──────────────────────────────────┴────────────────────────────────────────────┘
  identity: surface.popover          details: surface.chat (dark) / sidebar-footer (light)
```

- **Card** (`component.profile-modal.*`): 720 px wide, at least 440 px high, never more than the window less `margin` (16 px) on each side, radius `radius.lg`, `elevation.high`, a 1 px `border.divider` outline in the dark theme. The details column scrolls on its own when it is longer than the card; the identity column never scrolls on desktop.
- **Identity column** (300 px, `background`, padding 16): the profile card of 5.7 and 5.9 (`ProfileCard`): banner picture at 300 × 120 or the 60 px tint strip, avatar 80 with the presence shape (`status.size-large`, ring cut from the card), the name in `type.heading-lg` and `text.heading` (not the role colour: roles have their own section) followed by the highest role icon (`role-icon.message-size`), the presence word ("En ligne", `presence-text`, `type-body-sm`; hidden from screen readers, which hear it from the avatar), then the custom status in a bubble (`status-background`, `status-text`, radius `radius.md`, 8 × 12 padding, wraps, at most 128 characters by rule). No "@name" line (ADR-0048: one name per account).
- **Actions** under the status, `action-gap` (8 px) apart. Row one: the primary button, full width, then **More** (`dots-three`, 40 px secondary icon button, « Plus d’actions pour Chloé Martin »). Row two, when there is one, the friend button, full width secondary:
  - someone with no relationship: « Envoyer un message » · « Ajouter en ami »;
  - a request received: « Envoyer un message » · « Accepter la demande d’ami »;
  - a request sent: « Envoyer un message » · « Demande d’ami envoyée » (disabled, the reason is its label);
  - a friend: « Envoyer un message » alone on row one with More;
  - someone you blocked: « Débloquer » replaces « Envoyer un message » (no conversation while blocked);
  - yourself: « Modifier le profil » (secondary), which closes the modal and opens User settings on Profil.
  When the relationship changes, the button pressed is replaced; focus moves to the next control of row one or two, never to the page. Results are read out politely; refusals show in `text.danger` under the actions (`role="alert"`).
- **More menu**: the person menu of 6.33 without what the modal already shows as buttons: « Ignorer la demande » or « Annuler la demande », « Copier l’identifiant utilisateur », « Retirer l’ami » (friends), then « Bloquer » (danger, last). Remove friend and Block confirm in the dialog of 5.6.1, over the modal. No "Profil", no "Envoyer un message".
- **No call button**: Mellow has no calls in conversations yet (voice lives in voice channels, 5.3). The slot after the primary button is reserved for « Appeler » when conversation calls ship.
- **Details column** (`details-background`, padding 24, `section-gap` 24 between sections, `section-label-gap` 8 under each label in `type-category`, `profile-popover.section-label-text`), in this order, a section shown only when it has something:
  - « À propos de moi »: the whole text, inline Markdown (ADR-0050);
  - « Liens »: the rows of 5.7 (site icon on its plate, label and host, new tab);
  - « Rôles » (in a server only): chips highest first, « Propriétaire » with the crown first, each chip showing the role's icon (16 px) in place of its colour dot when it has one, on the role's tinted wash; @everyone never; nothing for a member without roles;
  - « Membre depuis »: two figures side by side, `dates-gap` apart, each a label (`date-label-text`, `type-body-sm`) over a long date (`date-text`, `type-body`): « Mellow » and the account's creation (read from its id, ADR-0004), then the server's name and the member's join date (`joined_at`); in a conversation, Mellow alone.
- **Loading and states**: everything but About me and links is known locally and shows at once. About me and links are read when the modal opens (`GET /users/{id}/profile`, shared with the hover card for 60 s) and appear without a skeleton (one small request; a skeleton would flash longer than it waits). Failure: « Impossible de charger le « À propos de moi » et les liens. » in muted text in their place. Your own profile with neither shows « Tu n’as pas encore de présentation ni de liens. » and « Modifier le profil » is the way there.
- **Not shown yet** (open question 42): servers and friends in common, and a personal note. When the protocol carries them, the details column gets tabs (6.45) at its top: « Profil », « Serveurs en commun », « Amis en commun », each count a separate tabular number; the card keeps its height when switching.
- **Opening**: see 5.7.3. It opens for yourself too. Opening another profile while one is open replaces it.
- **Behaviour**: a native modal `<dialog>`, named by the name alone (a `span` inside the `h2`, without the role icon after it). The page behind is inert, so focus stays inside; Tab cycles through the actions, links, More and the close button. Focus starts on the primary action (« Envoyer un message », « Débloquer » or « Modifier le profil »). `Esc`, the close button (« Fermer », `x`, `close-size` 32 px at `close-inset` from the top trailing corner) or a click on the scrim closes it, and focus goes back to what opened it: the member row, the name or the hover card's trigger (a name that cannot take focus, an author or a mention chip, hands it to its message, as menus do), with the keyboard's ring only when it was opened from the keyboard; that returning focus does not open the row's hover card again. « Envoyer un message » closes it, opens the conversation and focuses its composer; in the overlay layouts the side sheet, the navigator drawer and the search results drawer close too.
- **Live**: name, avatar and banner follow `USER_UPDATE`; presence, custom status, roles and relationship update in place. If the person leaves the server while it is open, roles and the server's date go; the modal stays.
- **Scrim**: `component.profile-modal.scrim` (the dialogs' scrim, 72 % dark, 55 % light) with `backdrop-filter: blur(scrim-blur)`, 4 px: enough to push the page back, not enough to turn it into frosted glass. Fallback (no blur, the same scrim): reduced motion, reduced transparency, or no `backdrop-filter`. Cost, measured on the web client (Chrome, 1440 × 900): see the note under this list.
- **Phones and narrow windows** (below `width` + 2 × `margin`, 752 px, computed in rem so text zoom moves it too): a **bottom sheet**: full width, from `sheet-top-gap` (48 px, the dimmed page shows above) to the bottom edge, top corners `sheet-radius` (24 px), rising from the bottom over `motion.duration.slow` with the enter curve (at once under reduced motion). One column in one scroll: the banner across the full width at 5:2, avatar, name, presence, status, actions, then the details sections; the bottom keeps clear of the home indicator (`safe-area-inset-bottom`). The close button grows to 44 px and sits on the banner's top trailing corner on a `close-on-picture-background` plate, `radius.sm` like every icon button (white on 72 % dusk reads over any picture). No drag handle: the sheet is not dragged, so it does not pretend to be.
- **Screen readers**: the dialog's name is the person's name; the presence and status are text; the role icons are labelled by their role; dates are `<time>` elements.

Cost of the blur (2026-11-14, Chrome with its software renderer SwiftShader, the worst case, 1440 × 900, #general with its pictures behind the modal, three openings each, frames counted with `requestAnimationFrame`): without throttling, 30 of 30 frames in the 500 ms opening and 89 to 90 of 90 over the next 1.5 s, with or without the blur (one 33 ms frame in one blurred run). With the CPU slowed four times, the opening drew 21 to 26 frames with the blur against 28 to 29 without; open and still, both hold 60 images per second, since the blur is recomputed only when what lies behind changes. A video or a call playing behind the modal makes it recompute every frame: the fallbacks above stay the way out, and the radius stays at 4 px because the cost grows with it.

#### 5.7.2 Profile hover card (web, 2026-11-14)

A glance, not a page: who this is and whether to look further. It never holds anything the modal does not, so it never needs to be reached by Tab.

```
┌──────────────────── 300 ────────────────────┐
│ ◖56◗●  Chloé Martin ◆                        │
│        En ligne                              │
│        Relit les maquettes                   │
│ Illustratrice à Lyon. Café, Svelte et        │
│ maquettes de l’Atelier, et beaucoup de…      │
│ [◆ Modération] [● Design] +1                 │
│ ──────────────────────────────────────────── │
│ Membre depuis le 14 nov. 2026  Voir le profil│
└──────────────────────────────────────────────┘
```

- **Card** (`component.profile-hover-card.*`): 300 px, `surface.popover`, padding 12, radius `radius.md`, 1 px `border`, `elevation.high`, `gap` 12 between its blocks.
- **Content**: avatar 56 with the presence shape (12 px, ring cut from the card) beside the name (`type.heading-md`, `name-text`) and its highest role icon, the presence word (`presence-text`, `type-body-sm`) and the custom status on one line with an ellipsis (`status-text`); then About me cut after `about-lines` (2) lines with an ellipsis, its links inert there (the modal holds them); then the `role-limit` (3) highest roles as the modal's chips and « +2 » for the rest (in a server only); then a divider and the footer: « Membre depuis le 14 nov. 2026 » (the server's join date in a server, Mellow's otherwise, `footer-text`, `type-body-sm`) and « Voir le profil » (`action-text`, underlined on hover), which opens the modal. Sections without content are left out; the card is never padded with placeholders.
- **About me** is read once the card has stayed open `details-delay` (300 ms), so sweeping a long member list reads nothing for the cards it only crossed (the instance limits profile reads per minute); it shares the modal's 60 s cache, kept per signed-in account. It appears when it arrives, and the card re-places itself if it grew. A name that leaves the page while its card waits (a member regrouped by a presence change) never gets its card.
- **Opening**: after `motion.delay.hover-card` (450 ms) of the pointer resting on a trigger (mouse or pen; a touch never opens it, and the card is never shown under a coarse-only pointer), or 450 ms after keyboard focus (`:focus-visible`) lands on a trigger. Crossing a list opens nothing.
- **Staying**: it stays open while the pointer is on the trigger or on the card; it closes `motion.delay.hover-card-close` (200 ms) after the pointer has left both, so the pointer can travel to it. Moving onto another trigger while a card is open switches after the same 200 ms: no close-and-reopen flash, and crossing another name on the way to the card does not switch.
- **Closing at once**: `Esc`, wherever focus is and however the card opened (a capturing listener on the window while a card shows, so the side sheet, a drawer or the channel never see that key; focus stays where it was), a press or click on the trigger (which opens the modal or the menu), any scroll, a window resize, the window losing focus, the modal opening, the trigger leaving the page (a member gone). Focus leaving the trigger closes it like the pointer leaving, after the grace.
- **Placement**: *beside* for rows in a column (member list, voice participants): on the side of the column with room, top-aligned with the row, `offset` (8 px) from the column's edge; *below* for names in the conversation (authors, mentions): under the name, start-aligned, or above when the window has no room below. Always inside the window by `margin` (8 px). It is a `popover="manual"` in the top layer, so no pane clips it.
- **Motion**: fades in and slides `enter-offset` (4 px) from the trigger's side over `motion.duration.fast` with the enter curve; it closes at once. Reduced motion: appears at once.
- **Accessibility**: the card repeats what the trigger's accessible name already says ("Chloé Martin, en ligne, statut personnalisé : Relit les maquettes, Modération") and what the modal gives in full, so it is hidden from screen readers (`aria-hidden`) and « Voir le profil » is out of the Tab order: keyboard users press `Enter` on the trigger. It meets WCAG 1.4.13: dismissible (`Esc`), hoverable, persistent until dismissed or left.

#### 5.7.3 What a name opens

| Where the name is | Pointer rests or keyboard focus | Click, `Enter`, `Space`, tap | Right-click, long press, `Shift+F10` |
|---|---|---|---|
| Member list row (the whole row) | Hover card, beside | Profile modal | Person menu, « Profil » first |
| Message author: name and avatar | Hover card, below (pointer only: the message list keeps one Tab stop, 7.2) | Profile modal; from the keyboard, « Voir le profil de Chloé Martin » in the message's menu (`at`, its own section before the danger one) | Person menu |
| Mention chip (`@Chloé Martin`) in a message | Hover card, below | Profile modal | The message's menu (unchanged) |
| Voice participant row (navigator) | Hover card, beside | Person menu, unchanged: user volume and local mute live there; its « Profil » opens the modal | Person menu |
| Hover card | — | « Voir le profil » opens the modal | — |
| Friends list, conversation list, group members sheet, people picker, reaction and poll voter lists | Nothing | Unchanged (opens the conversation, picks, or nothing) | Person menu where it exists; its « Profil » opens the modal |
| Reply previews, the typing line, call tiles, your own user card | Nothing | Unchanged | Unchanged |

What changes from before:

- The side sheet no longer shows a profile: « Retour aux membres », the « Profil » title and the in-sheet card are gone; choosing a member leaves the list where it was.
- « Envoyer un message », « Ajouter en ami », « Accepter la demande d’ami », « Débloquer » move from the side sheet to the modal; « Bloquer » moves from a button into the modal's More menu.
- Message authors' names and avatars, and mention chips, now open the modal on a click (they had only the person menu, or nothing).
- « Profil » is in the person menu wherever that menu opens, not only in the member list.
- The 300 px "profile popover" of earlier drafts (Mention, a Moderation menu) is not built: the hover card and the modal replace it. `component.profile-popover.*` stays for the profile card itself (the modal's identity column, the settings preview).

### 5.8 Server settings

Discord's full-screen settings layout: navigation on `surface.sidebar` (right-aligned column on wide windows), content on `surface.chat` capped at 740 px, a close button with the label "Esc" at the trailing top. Sections: Overview, Roles, Members, Channels, Invites, Bans, Moderation log, then "Delete server" (owner only, `text.danger`, last).

**One apricot fill per page** (1.2, WP8 of the 2026-11 design pass): the unsaved-changes bar's "Save changes" is the action that glows, so a page's occasional actions are secondary buttons: "Upload icon", "Change avatar" and "Change banner", "Change password", "Create role", "Add a role or member" (channel permissions). A list page with no unsaved state keeps its one primary ("Create invite", "Upload emoji", "Upload sound"). The server Overview shows the navigator header in miniature beside the name field (the live preview of 6.56, without channels), so a rename and a new icon are seen where they will live; it wraps under the field on a phone.

**Unsaved changes**: a bar slides up at the bottom of the content (`surface.floating`, `elevation.high`): "Careful — you have unsaved changes." with "Reset" and "Save changes". Leaving with unsaved changes shakes the bar (instant under reduced motion) and turns it red-bordered, as on Discord, and the bar's text becomes "Save or reset your changes before leaving." The dialog alternative is used on Android: "Leave without saving? Your changes to Roles will be lost." with "Keep editing" and "Leave without saving".

**Roles editor**:

- Left: role list in hierarchy order, each with colour dot and member count. Reorder by drag and drop, `Ctrl+Shift+Up/Down`, or "Move up"/"Move down". On the web the shortcut hint under the list shows only while two neighbouring roles may swap, and is always the list's accessible description. Roles above your highest role are shown but locked, with the reason in the tooltip and accessible description: "You can only edit roles below your highest role."
- Right: tabs "Display", "Permissions", "Members".
- Display: name, colour picker (with the readability preview on both themes), "Show separately in the member list", "Allow anyone to mention this role". On the web (v0.35) the switch row under the colour reads "Display members separately" / « Afficher les membres à part », with "Online members with this role are listed under its name, above everyone else."; `@everyone` has no Display tab, and the instance refuses the flag on it. Under it (v0.47, ADR-0040), "Allow anyone to @mention this role" / « Autoriser tout le monde à @mentionner ce rôle », with "Members with “Mention @everyone and all roles” can mention it anyway."; the moderation log reads "Tout le monde peut désormais mentionner ce rôle" or "Seuls les membres autorisés à mentionner tous les rôles peuvent désormais le mentionner".
- Role icon (web, ADR-0050), on Display after the switches: "Role icon" with its sentence, a 56 px tile (`component.role-icon.editor-*`, dashed and empty without an icon), then "Upload a picture" (PNG, JPEG, GIF or WebP up to 256 KB, centred square kept, GIFs animated), "Choose an emoji" (the composer's picker, Unicode only) and, with an icon, "Remove icon" (ghost). Saved at once, like moving a role, not through the unsaved-changes bar; the new icon arrives with the gateway's role list.
- Permissions: grouped (General, Membership, Text channels, Moderation, Advanced). Each permission is a switch row with a plain-language description, for example "Ban members — Remove people and stop them from rejoining." Sensitive permissions (Administrator, Ban members, Manage roles) carry a "Sensitive" tag after their name (web, v0.26: `shield-warning` and the word in `type.category`, `text.danger` on `color.danger.wash`, `component.permission-badge.*`). On the web, a member's role chips take an 18 % wash of the role's own colour (`component.server-settings.chip-role-tint`) beside its dot, and the Owner chip a crown.
- Channel overrides (in channel settings): each permission is a three-state control "Deny / Inherit / Allow" (Discord's order) with icons (cross, dash, check) and text labels, never colours alone: the chosen option is filled (`state.selected`, label in `text.heading`) and only its glyph takes its colour (`text.danger`, `text.heading`, `text.positive`, each at least 3:1 on the fill).

**Channel settings, web (2026-10-22)**: Discord's "Edit channel", in the server settings' sheet, for text channels: Overview (icon, name and topic; the name is kept as typed, capitals and spaces included, since v0.24) with `MANAGE_CHANNELS` in the channel, and Permissions with `MANAGE_ROLES` in the channel; "Delete channel" ends the navigation as a danger item with `MANAGE_CHANNELS` (v0.24). Permissions lists the roles with an overwrite (highest first), `@everyone` (always), then members; "Add a role or member" adds one at once, all Inherit; "Remove" deletes its overwrite at once; state changes wait for the unsaved-changes bar. Roles at or above the reader's highest are shown locked with the reason, and options the reader does not hold in the channel are locked with one sentence saying so. Opened from a gear on the channel row and in the chat header. Details: [design/web-channel-settings.md](docs/design/web-channel-settings.md).
- Empty (only @everyone): "Roles let you group people and give them permissions." with "Create a role".

**Desktop, first slice (2026-10-21)**: the server header turns into a menu button (chevron) only for members who can open settings; Roles is the only section. `@everyone` hides the colour picker and "Delete role", and its name field is read-only ("@everyone can't be renamed."). A locked role shows a lock and "You can only edit roles below your highest role." above the tabs. With only `@everyone`, the empty-state text and "Create a role" sit above the list, and `@everyone` stays editable below. Colours come from presets only, as radio buttons marked by a check and a ring.

**Web (2026-10-22)**: every section but Channels, with the user settings' layout (5.9). Lists are rows (avatar, name, a muted second line, one action) rather than tables, so they read the same on phones; roles are given from a member's "Manage" dialog as switches, not with chip × buttons (too small a target); the moderation log reads as sentences in the reader's language. Details: [design/web-server-settings.md](docs/design/web-server-settings.md).

**Invites**: table of active invites (code in mono, created by, uses / maximum, expires). "Create invite" dialog: "Expire after" (30 minutes, 1 hour, 1 day, 7 days, Never), "Maximum uses" (No limit, 1, 5, 10, 25, 100), result with the full link and "Copy" (confirmation "Copied"). Revoking asks for confirmation (section 8). Empty: "No active invites." with "Create invite". Web (v0.25): rows show the code in mono, "Created by Ana", then "23 / 100 uses · Expires in 3 days" ("4 uses" without a limit, "Never expires"), each part kept on one line and the exact date in the expiry's tooltip; the expiry is counted from when the list was read and rounded to the nearest minute, hour or day. "Create invite" opens "Create an invite" with the selects of 6.57 at the default (7 days, no limit) and "Create invite"; the new invite heads the list and is read out.

**Emoji (web, v0.27, ADR-0028)**: with `MANAGE_EXPRESSIONS` (named `MANAGE_EMOJIS` until v0.33), after Roles. A sentence on what they are, the accepted pictures and names, then "Upload emoji" (several files; dimmed, with the reason, once both kinds are full). Each picture uploads at once, one after another, named after its file (`_2` when taken): a row with its preview, "Adding…" or "Waiting for the others…", and on failure the reason, "Try again" (when trying again can help) and a dismiss button; after "too many pictures in a short time" the waiting ones stop too. Below, "Still emoji" and "Animated emoji", each heading with its count ("12 / 50", read "12 of 50 used"; "· Full" in `text.danger`), then rows: picture tile, name as an in-place field (edge on hover, refused names explained under it with `aria-invalid`; the rename shows once the gateway's list arrives), Delete (trash) with "Delete :party:?". Empty: "No emoji yet. Upload a picture and everyone here can use it as :name:."

**Soundboard (web, v0.33, ADR-0032)**: with `MANAGE_EXPRESSIONS`, after Emoji. The emoji page's grammar: a sentence, the accepted files, "Importer un son" (dimmed with the reason at 48), then "Sons" with its "n / 48" count and one row per sound (emoji tile, name, duration, Écouter, Modifier, Supprimer). Adding goes through a dialog with a waveform trimmer, a volume, a name and an optional emoji; editing changes the name and emoji only. Details: [design/web-soundboard.md](docs/design/web-soundboard.md).

**Bans**: searchable list (avatar, name, reason, banned by, date). Action "Revoke ban". Empty: "No one is banned from Rust Lyon."

**Kick and ban dialogs**: see section 8.

### 5.9 User settings

Same full-screen layout as server settings. Profile (web, ADR-0050) adds "About me and links" under the banner editor: a four-line text area with its helper and a characters-left count (`tabular-nums`, red past 190), then up to five link rows (address with the link glyph, optional name, a trash button), "Add a link" (ghost) and a "Save" secondary button enabled only with a valid change; the preview card shows the draft as typed, with the icons already stored for its hosts. Sections: My account (per instance), Profile, Appearance, Accessibility, Notifications, Instances, Keybinds (desktop), Language, About.

- My account: name, email, password, active sessions with "Sign out of this session", and "Delete account" in a separate danger zone. Web (ADR-0048): one Name form (no separate username); the field is capped at 32 characters, its helper gives the rule, and a polite line under it says "Checking…", then "This name is free." or, as the field's error, "Someone already has this name, whatever the capitals or accents." (checked 400 ms after typing stops; a late answer never replaces a newer one). Then the friend code block: "Your friend code" (`type.category`, a term and its value) over the code in `type.code` (selectable whole), a secondary "Copy" button that reads "Copied" for `component.dialog-copied-label-duration` (announced politely), and the hint "Share it so people can add you. It never changes, even when you change your name."
- Profile: avatar upload with crop (circle frame), banner upload with crop (the card's 5:2 band), about text with counter. Web since v0.36: below.
- Appearance: Theme (Match system, Dark, Light), Message display (Cozy, Compact), Chat font size (12–24 px), Space between message groups (0, 4, 8, 16, 24 px), Zoom level (50–200 %), "Show avatars in compact mode", with a live message preview, as on Discord.
- Accessibility: Reduce motion (Match system, Reduce motion, Allow motion), Play animated images (On hover or focus, Always; the web has these two, below), Always underline links, Show send button, "Announce new messages in the open channel" (screen readers), Role colours (Show on names, Show next to names, Don't show).
- Accessibility, web (v0.34, in App settings before Voix): the title, "Ce réglage reste dans ce navigateur.", then the fieldset "Images animées" (legend in `type.category`) with two 6.55 choice rows: "Animer au survol" (default; "Les avatars et les icônes de serveur s’animent quand tu les survoles ou les sélectionnes. Les emoji personnalisés, les bannières et Melli s’animent tout le temps.") and "Toujours animer" ("Avatars, icônes de serveur, emoji personnalisés, bannières et Melli s’animent tout le temps, même si ton appareil demande de réduire les animations."). While the system asks to reduce motion, one line in `text-field.helper-text` under the rows: "Ton appareil demande de réduire les animations : avec « Animer au survol », les images et Melli restent fixes." The choice applies at once everywhere and is stored as `mellow.picture-animation` (an unknown or unreadable value is the default; a refusing storage keeps the choice for the tab). No "Never": the system's reduced motion already gives it with the default choice.
- Notifications: per instance, defaults for new servers ("Only @mentions" by default), sounds, lock-screen previews (Android). Web (v0.28, in App settings before About): a sentence ("While your status is Do not disturb, nothing notifies you. These settings stay in this browser."), then three switch rows: "Desktop notifications" (its description says the browser's answer: will ask once, allowed, blocked with how to allow it, or unsupported; locked when blocked or unsupported), "Show message previews" and "Sound" (turning it on plays the chime once). Per-place choices live in the menus (6.60).
- Instances: list with status (Connected, Reconnecting, Signed out), "Sign out", "Connect another instance".
- About: version, open-source licences (including Twemoji attribution), link to the source code (AGPL-3.0 requires offering it), instance versions.

Desktop, first iteration (`UserSettingsScreen` in `user_settings.slint`, `component.settings.*`): the screen covers the whole window and hides the shell, so `Tab` stays inside it and screen readers do not reach the panes behind. The navigation column (218 px, 60 px top padding, 32 px items with a 2 px gap, `type.channel-name`) sits right-aligned in a `surface.sidebar` area that grows with the window; the content area grows too, and the page is capped at 740 px with 60 px top and 40 px side padding (16 px below 792 px). The close button (36 px circle, 2 px `text.secondary` border, 18 px `x` icon) with "Esc" under it sits 24 px after the page (8 px below 792 px). Navigation: section label "App settings" (`type.category`, sentence case), "About" (selected until My account arrived, below), a separator, then "Sign out" (danger, last), which signs out at once and closes the screen, as the old menu item did. "Sign out" fills `danger.fill` with `text.on-danger` on hover, like danger menu items, because `text.danger` on `state.hover` is 4.34:1 in the light theme; keyboard focus shows only the ring.

Keyboard and screen readers: focus moves to the selected section ("My account") when the screen opens; `Esc` closes it from anywhere inside (after closing an open My account form). The navigation is a navigation landmark labelled "User settings" holding one tab list per group ("User settings", "App settings"); the page is a tab panel labelled with the section name; the close button is labelled "Close settings" with the description "Esc". Update status changes are announced through a polite live region that exists from the start.

About page: the page title "About" (`type.heading-lg`), then "Mellow 0.1.0" (`type.heading-md`, just "Mellow" while the version is unknown), then the "Updates" section (label in `type.category`, sentence in `type.body-lg`, one Primary button 16 px under it):

| Update status | Sentence | Button |
|---|---|---|
| Unknown (no check yet) | — | "Check for updates" |
| Up to date | "Mellow is up to date." | "Check for updates" |
| Checking | "Checking for updates…" | "Check for updates", disabled |
| Available | "Mellow 0.2.0 is available." | "Update Mellow" |
| Downloading | "Downloading Mellow 0.2.0…" | "Update Mellow", disabled |
| Ready to restart | "Mellow 0.2.0 is ready. Restart to finish updating." | "Restart Mellow" |
| Failed | The error from the app, after a `warning-circle` icon in `text.danger`, for example "Couldn't reach the update server. Check your connection and try again." | "Try again" (checks again) |
| Unsupported | The reason from the app, for example "Mellow can't replace itself in this folder. Download the new version from github.com/Paul-Carouge/mellow/releases." | None |

The button stays in place while busy, so keyboard focus is not lost; when the status becomes unsupported and the button disappears, focus moves to the screen itself so `Esc` still works. Still to come on this page: licences and the source code link (both required above).

**My account, first iteration (2026-10-21, desktop and web)**: the default section, under the navigation label "User settings"; About moves under "App settings", with a separator between the groups and before "Sign out". The navigation is otherwise unchanged.

```
My account                                         (x)
┌──────────────────────────────────────────────┐   Esc
│ DISPLAY NAME                          [Edit] │
│ Paul Carouge                                 │
│ ✓ Display name saved.                        │
│ USERNAME                              [Edit] │
│ @paul                                        │
│ EMAIL                                        │
│ paul@example.org                             │
└──────────────────────────────────────────────┘
PASSWORD
[Change password]

Editing one field (the row turns into its form):
┌──────────────────────────────────────────────┐
│ USERNAME                                     │
│ [paul                                      ] │
│ 2 to 32 characters: lowercase letters, …     │
│ CURRENT PASSWORD                             │
│ [••••••••                               (o)] │
│ (!) Couldn't change the username: …          │
│                          [Cancel] [Save]     │
└──────────────────────────────────────────────┘
```

- The card is `component.settings.account-card-*`: `surface.sidebar` on the `surface.chat` page, `radius.md`, 16 px padding, 24 px between rows. Each row is a sentence-case label (`type.category`, `text.muted`) over its value (`type.body-lg`, `text.normal`), with a Secondary "Edit" button at the trailing end, as on Discord. The username shows as `@paul`. The email is read-only (no Edit button): changing it needs a verification flow that does not exist yet.
- "Edit" turns the row into its form in place, prefilled: Display name (one field, helper "Up to 32 characters. This is the name people see in chat.", Save); Username (the username, helper "2 to 32 characters: lowercase letters, digits, dots and underscores.", then "Current password", as Discord asks for it; Save). "Change password" (Primary) turns into a card with "Current password", "New password" (helper "At least 10 characters.") and "Confirm new password" (helper "Doesn't match the new password." while it differs), then Cancel and "Change password". Password fields have the show/hide toggle; on the web they use `autocomplete="current-password"` / `"new-password"`.
- One form is open at a time: opening another discards the first. Save stays disabled until the form can succeed by the client's checks (display name not empty and changed; username changed and a password typed; new password of at least 10 characters, confirmation equal); the helpers say why. `Enter` in a field saves when Save is enabled.
- Busy: fields turn read-only (dimmed on desktop), Cancel and every Edit button are disabled, and Save reads "Saving…" ("Changing password…"); disabled buttons stay focusable.
- Error: under the form that raised it, after a `warning-circle` icon, in `component.settings.error-text` (`text.danger`), announced assertively (desktop live region, web `role="alert"`). An error left from an earlier attempt never shows under another form.
- Success: the form closes and forgets its fields (passwords are never kept), focus returns to the row's Edit button (or "Change password"), and the result sentence appears under that row after a `check` icon in `component.settings.notice-text` (`text.positive`), announced politely: "Display name saved.", "Username saved.", "Password changed. Your other devices are signed out." (desktop shows the text Rust provides).
- `Esc` closes the open form (not while busy) and returns focus to its Edit button; with no form open it closes the settings. Switching sections discards an open form.
- Desktop: the page scrolls (an open password form is taller than short windows); the tab panel is labelled "My account". Contract: `account-display-name`, `account-username` (without `@`), `account-email`, `is-account-busy`, `account-error`, `account-notice`, `account-saved-count` (Rust increments it after each success) and the callbacks `save-display-name`, `save-username(username, current password)`, `change-password(current, new)`.
- Web: a full-screen native modal `<dialog>` labelled "User settings" over the shell, opened from the user panel's gear (`gear-six`) button; focus starts on the selected section and returns to the gear on close. Navigation items are buttons with `aria-current="page"`, 32 px (44 px under a coarse pointer); the close button is a 44 px target holding the 36 px circle. Below 792 px the navigation is its own page ("User settings" title, close button), and choosing a section opens it with a "Back to user settings" button; focus goes to the section, then back to its item. About on the web: "Mellow web client", then "Source code": "Mellow is free software under the AGPL-3.0 licence. You can read, change and share its code." and the link "Source code on GitHub" (new tab). Since v0.32 a second, smaller link, "Third-party licences" ("Licences des composants tiers"), opens `third-party-notices.txt`, served with the client: the notices of the bundled noise suppressor (MIT, Apache-2.0, BSD-3-Clause).

**Profile, first iteration (2026-10-21, web; ADR-0021)**: under "User settings", after My account. Since v0.36 a chosen picture opens the crop dialog of 6.54 ("Frame your avatar", a circle; "Frame your banner", the card's 5:2 band) and is sent with the chosen crop; the instance keeps the largest centred square or band without one.

```
Profile                                                  (x)
Pictures can be PNG, JPEG, GIF or WebP, up to 8 MB.      Esc
You frame them once they're open, and animated GIFs stay
animated.

AVATAR                               PREVIEW
[Change avatar] [Remove avatar]      ┌──────────────────────┐
✓ Avatar saved.                      │ banner picture 120   │
                                     │ (avatar 80)          │
PROFILE BANNER                       │ Paul Carouge         │
A plain strip shows until you add    │ @paul                │
a picture.                           └──────────────────────┘
[Change banner]
```

- Two columns that start at the card's width (`component.profile-popover.width`) with `component.settings.section-gap` between them, so the preview wraps under the editors on narrow pages. The preview is the profile card with the popover's 1 px border, the name as plain text (the page keeps its headings), always animated except under reduced motion.
- Each editor: label (`type.category`), the empty sentence when there is no picture ("Your initial shows until you add a picture.", "A plain strip shows until you add a picture."), then "Change avatar" (Primary, opens the file picker, accepting `image/png`, `image/jpeg`, `image/gif`, `image/webp`, described by the formats sentence under the title; once a picture is chosen, the crop dialog of 6.54) and "Remove avatar" (Secondary, only when there is one). Same for the banner.
- Checked before sending: over 8 MB, "Couldn't change the avatar: the picture is larger than 8 MB. Choose a smaller one."; another type, "…: choose a PNG, JPEG, GIF or WebP picture."
- Busy (one change at a time, as the instance rate-limits them): every button disables but stays focusable, and the pressed one reads "Uploading avatar…" or "Removing avatar…"; the instance compresses before answering (a second or two for a large GIF), so this is a labelled wait, not a percentage: the browser cannot measure the processing.
- Error: under its editor after `warning-circle`, `role="alert"`: an unreadable picture or one over the limits, "Couldn't change the avatar: the picture couldn't be read, or it's over 8192 pixels a side or 600 frames. Choose another one."; otherwise the shared reasons (busy instance, too many changes, network).
- Success: the preview, the user panel and every message and member row update from the answer (and other people's clients from `USER_UPDATE`); "Avatar saved." / "Avatar removed." / "Banner saved." / "Banner removed." after a `check` icon, announced politely. After a removal focus moves to "Change …", since "Remove …" is gone.

**Voice, web (v0.31, ROADMAP stage 16.3)**: under "App settings", before Notifications. Discord's Voice & Video settings are the reference for what is there, never for how it looks; no video yet, so the section is "Voix". Every change applies at once, during a call too (no renegotiation), and stays in this browser (`mellow.voice-settings`, `mellow.voice-person-settings`).

```
Voix
Ces réglages restent dans ce navigateur.

Micro                               Sortie audio
[Yeti Stereo Microphone       v]    [Casque WH-1000XM4          v]
Volume du micro            120 %    Volume de sortie          100 %
[==========o-----------------]      [=========o------------------]

Mode d'entrée
(o) Activité vocale        Ton micro s'ouvre quand tu parles.
( ) Appuyer pour parler    Ton micro s'ouvre tant que tu tiens une touche.

Sensibilité du micro                 (push-to-talk instead: the key cap
Réglage automatique         [ x]      [Ctrl droit] [Changer de touche]
                                      [Effacer la touche], the focus
Traitement de la voix                 note, Délai de relâchement 200 ms,
Suppression du bruit                  Sons d'appui)
(o) Avancée      Un petit réseau neuronal (RNNoise)…
( ) Navigateur   Le filtre de ton navigateur…
( ) Désactivée   Ta voix part telle que ton micro la capte…
Voix améliorée              [✓ ]
Style                          Personnalisé
[Naturel|Streamer|Chaleureux|Clair]
Graves +3 dB / Médiums −3 dB / Aigus +4 dB  (three sliders, tick at 0)

Test du micro
Parle : la barre suit ta voix.
Seuil                       −32 dB
[▓▓▓▓▓▓▓▓▓▓▓▓|████░░░░░░░░░]  [Tester le micro]
 quiet (muted) ^mark  heard (apricot)
S'écouter                   [ x]
```

- Devices: two native selects (the 6.57 look) side by side when both fit `settings.voice-column-min-width` (260 px), else stacked. The first option is "Par défaut (Micro MacBook Pro)", naming the system's default when the browser says it; Chrome's "default" and "communications" entries are not repeated. Before the microphone is allowed browsers give no names: the selects are replaced by "Ton navigateur ne donne le nom de tes appareils qu'une fois le micro autorisé." and a primary "Autoriser le micro" (it asks, then lets go of the microphone). Where a page cannot choose its output (Safari), "Sortie audio" is a sentence instead of a select. A remembered device that is unplugged stays selected as "Appareil débranché", with "Ce micro est débranché. Mellow utilise celui par défaut en attendant son retour." under it; it is used again as soon as it is back.
- Volumes: `RangeField` (6.7) 0 to 200 %, value at the end of the label line in tabular figures. Above 100 % the microphone goes through a gain before it is sent; playback above 100 % goes through Web Audio, at or below it stays on the media element as in 16.2.
- Input mode: two 6.55 choice rows in a fieldset. Push-to-talk shows the key cap (`component.key-chip.*`, "Aucune touche" when empty, with "Choisis une touche : sans elle, personne ne t'entend." in `settings.error-text`), "Choisir une touche" / "Changer de touche" (secondary; the next key pressed on it is the key, Esc cancels, Tab leaves, `key-chip.border-recording` while waiting) and "Effacer la touche" (ghost). Always under it: "Ton navigateur ne voit tes touches que lorsque l'onglet Mellow est au premier plan."; for a key that types, "En vocal, cette touche n'écrit plus dans les champs de texte." Then the release delay (0 to 2000 ms in 20 ms steps) and the "Sons d'appui" switch.
- Sensitivity (voice activity only): "Réglage automatique" on by default (no gate in the client: the browser's processing and Opus DTX handle silence). Off, the meter gains the threshold mark (6.67), −50 dB by default, and the description adds "Ta voix passe quand la barre dépasse le repère."
- Microphone test: the meter, and "Tester le micro" / "Arrêter le test" (secondary). The microphone opens only from that click and is freed when the page closes. During a call the meter reads the call's microphone ("Tu es en vocal : la barre suit ton micro.") and the button goes away. A refusal says why in `settings.error-text` with `role="alert"`.
- Voice processing (v0.32, ADR-0031), above the test so the test answers it: "Suppression du bruit" as three choice rows, Avancée (RNNoise in an AudioWorklet, default; the browser's `noiseSuppression` off meanwhile, since both together muffle), Navigateur, Désactivée. RNNoise unsupported or failing to start: the browser's filter is used and a `warning-circle` line in `text-field.helper-text` says so (`role="status"`); choosing again retries. "Voix améliorée" switch, off by default: high-pass 90 Hz, low shelf 120 Hz, peaking 350 Hz, high shelf 5 kHz, compressor 3:1 from −24 dBFS, limiter just under −1 dBFS, with the browser's automatic gain off; echo cancellation always stays on. "Style" is a segmented choice of native radios (`component.voice-enhancement.*`, 44 px parts, the chosen one washed `state.selected` and semibold, a sentence describing it under the track); Graves, Médiums and Aigus are `RangeField`s from −12 to +12 dB ("+3 dB", "−3 dB") with a datalist tick at 0 dB. A style fills the sliders; moving one shows "Personnalisé" at the end of the Style line. Sliders change the running chain; a mode or the switch reopens the microphone and replaces the sent track, without renegotiating. All off: the device's track is sent as it is, no Web Audio in the way.
- Vidéo (v0.41, ADR-0035), after the microphone test: "Caméra" (a native select, "Par défaut" and each camera named once one was allowed, "Appareil débranché" for a remembered one that is gone) and the preview on the call view's stage (`call-view.stage`, 16:9, mirrored), beside the select when both fit `settings.voice-column-min-width`, under it otherwise. The camera opens only from "Tester la caméra" / "Arrêter le test" and stops when the page closes; while your camera is on in a call the preview shows it and the button goes away. A refusal says why in `settings.error-text`.
- "S'écouter" (v0.32), a switch under the meter, off by default: plays what others would hear on the chosen output (in the test, the processed microphone at the input volume; in a call, the sent track itself, push-to-talk and the gate included); "Mets un casque : sur des haut-parleurs, le son repasse dans le micro et siffle." Outside a call it starts the test; stopping the test, hanging up or leaving the page turns it off.

### 5.10 Quick switcher

`Ctrl+K`, the "Aller à… Ctrl K" button in the web's chat header ("Go to… Ctrl K"; the desktop has no such button since 2026-11-15, its narrow header's "More options" lists "Go to"), or "Find or start a conversation" opens the quick switcher, Mellow's fastest way around (« Où veux-tu aller ? »): a 570 px dialog on `surface.popover`, `elevation.high`, with a large input ("Where would you like to go?", `type.heading-lg`) and results grouped by type (conversations, channels, servers), each with an icon, the server or instance name in `text.muted` and an unread or mention indicator. Prefixes filter as on Discord: `@` people, `#` text channels, `*` servers. Arrows move, `Enter` opens, `Esc` closes. Empty: "No results for 'anx'. Check the spelling or search another server." The result list is a listbox; the count is announced politely ("5 results").

**Web (v0.29)**: the trigger below stays, beside message search (5.12), at its content's width when the search field is there. Where the header lacks room (beside the search field, below the chat's minimum width plus the trigger and the field at rest, 896 px of header summed from the tokens since the 2026-11 design pass, so it gives way before the topic is cut; below `size.chat.min-width` beside search's magnifier) it becomes a compass button; on phones it is an item of the header's "More options" menu (4.5) with the same name (Phosphor `compass`, Fill), so two magnifier buttons never sit side by side. The switcher is also offered at the end of the empty search field's suggestions.

**Web (v0.26)**: the header's trigger reads as a search field and keeps its colours: a leading magnifier (`component.quick-switcher.trigger-icon*`), "Go to…" in the placeholder tone, `Ctrl K` at its trailing end, 208 px at rest (`trigger-width`), giving way to the topic down to its content. It stays a button named "Go to a channel, server or person". On phones a magnifier button with that name opens the same switcher. The switcher's field leads with the same magnifier at 24 px (`input-icon*`, `input-gap`); the focus ring surrounds both. Matching ignores case and accents. **Desktop, 2026-11-15 (owner):** the GPUI desktop's chat header no longer shows "Go to… Ctrl K" nor its compass: only message search stays there. `Ctrl+K` and the narrow header's "More options" item still open the quick switcher. The web keeps its trigger for now.

### 5.11 Admin web dashboard

- Overview: health card (status in words: "Healthy", "Degraded: database is slow", "Down: storage unavailable"), version and update notice, uptime, users (total, active in the last 7 days), servers, storage used and limit with a plain bar, push gateway status, active connections.
- Users: searchable table (username, display name, email if any, created, last seen, status). Actions: "Suspend", "Reset password link", "Delete account" (typed confirmation).
- Servers: table (name, owner, members, created). Actions: "View", "Transfer ownership", "Delete server".
- Invites and registration: registration mode, instance-wide invite codes.
- Storage and backups: usage by type, upload size limit, last backup time and result, "Run backup now".
- Updates: current and latest version, release notes link, update status.
- Settings: instance name, description, icon, rules text, email, push gateway.
- States: htmx swaps use static table-row skeletons; empty tables say what would appear and how ("No users yet. Share an invite to let people sign up."); errors render inline above the table with "Try again"; a lost connection shows a warning notice bar (`warning.fill`) "Can't reach the server. Data on this page may be out of date."

### 5.12 Message search (web, ADR-0029)

The chat header's field searches the open server's messages, or the conversations at Home (the Friends space has the same field). Details, flow and states: [docs/design/web-message-search.md](docs/design/web-message-search.md).

- **Beside "Go to… Ctrl K"** (5.10), which stays: the switcher's button first, then search's field; both carry their words and shortcut, and the switcher collapses to a compass where room is short. On the desktop since 2026-11-15, search stands alone: "Go to…" is reached by `Ctrl+K` and "More options" only (owner).
- **Field (6.61)**: a leading magnifier, "Search" (« Rechercher ») at rest in the header, then "Search Rust Lyon" (« Rechercher dans Rust Lyon ») or "Search conversations" once focus widens it and always in its name and in the results sheet's field (a scope cut mid-word read broken), `Ctrl F` at its end while empty and unfocused, a clear button once filled. 208 px at rest, 288 px focused or filled (`component.search.field-*`), giving way to the topic. `Ctrl+F` / `Cmd+F` focuses it. Where the results cannot dock (below 1 224 px) the header shows a magnifier button instead, which opens the results with their own field.
- **Suggestions**: under the field, in the context menu's family (`component.search.suggestions-*`): the seven filters with a one-line description in an empty field, then "Go to a channel, server or person · Ctrl K"; a filter from its first letters; then its values (people with avatar and username, channels with `#`, conversations, kinds, days with their date). Arrows, Enter, Esc; a value's first option is active by itself.
- **Searching**: after a 400 ms pause in typing, never while a filter's value is typed; Enter or a choice searches at once; one request at a time.
- **Results (6.62)**: a 400 px side sheet docked from 1 224 px (the reader can widen it to 560 px, 4.5), over the chat below, full window on phones. Title: the count. Then Relevance / Newest (words only), applied filters as chips with a remove button, up to five channel and five author facets ("Narrow to a channel", hidden once that filter is applied), and the results: slips (`component.search.result-*`) labelled by channel, author, time, the message rendered as in the chat with matches lit (6.63; a forward keeps its quote bar, "Forwarded" and its origin line, so the copied words are never read as the forwarder's), a Jump button (hover and focus; always under a coarse pointer). The next 25 load on scroll, up to 1 000.
- **Opening a result**: its channel opens at the message, older pages loading until it is there (at most 1 000 messages back); the message scrolls to the middle, takes focus and holds the match wash, then fades (`component.message.highlight-*`; still under reduced motion for `motion.delay.jump-highlight`). The sheet stays docked, or closes when it was over the chat.
- **States**: idle tips, skeleton slips, no results, too long or too many parts, searching too often, failed (each with its next step), the 1 000 limit, blocked authors folded.

---

## 6. Components inventory

All components use tokens only (component tier first), support light and dark themes, both message densities where relevant, zoom and text scaling to 200 %, keyboard focus and screen readers. Desktop components live in `crates/mellow-desktop`; Android components live in `:core:designsystem`; admin web components are HTML partials with CSS classes.

| # | Component | Variants | States | Notes |
|---|---|---|---|---|
| 6.1 | Button | Primary (`accent.fill`), Secondary (`neutral.fill`), Danger (`danger.fill`), Link (text only, `text.link`) · sizes 40 (default), 32 (small), 44 (large and web), 48 on Android | Default, hover, pressed, focus, disabled, loading (label kept, progress inline) | `radius.sm`, `type.button`. One primary button per view. Labels are verbs ("Save changes"). Disabled and busy filled buttons (primary, secondary, danger) take `button.disabled-background` (`state.selected`) and `button.disabled-text` (`text.muted`, readable because the label says what the form will do), never their fill at reduced opacity: a dimmed apricot read as a brown button still waiting for a click (v0.53, shipped by WP8 of the 2026-11 note). Ghost and link-style controls keep `button.disabled-opacity`. Both stay focusable (`aria-disabled`), so focus is not lost while an action runs, and a disabled button is always paired with what is missing. |
| 6.2 | IconButton | Standard, Toggle, Danger | Same as Button, plus selected | `text.secondary` icon, `state.hover` background; always a tooltip and an accessible label; target ≥ `size.hit.*`. |
| 6.3 | TextField | Single line, Multiline, Password (show/hide), Search (with clear) | Default, hover, focus, filled, error (message below, `text.danger` icon and text), disabled, read-only | `surface.field` with 1 px `border.strong`, `radius.sm`; sentence-case label above, never placeholder-only. |
| 6.4 | Select | Single select | Closed, open, focus, error, disabled | Options use the ContextMenu visuals. |
| 6.5 | Checkbox, Switch, Radio group | — | Off, on, mixed (checkbox), focus, disabled | The **ink switch** (owner decision, 2026-11-05): on, a `switch.track-on` track (`text.heading`, the ink of the page) with a `switch.knob-on` knob (`surface.chat`) holding a check in `switch.glyph-on`; off, the `switch.track-off` track (`neutral.fill`; in light `border.strong`, so off reads clearly lighter than the ink track, at least 3:1 apart in both themes) with a white `switch.knob-off` knob holding a cross. The knob's side and its glyph carry the state, so it never relies on colour; apricot stays for "you" and green for success. Discord's green switch with a check and a cross was one of the last Discord tells (section 10). |
| 6.6 | SegmentedControl | 2–4 options; tri-state permission (Deny / Inherit / Allow) | Selected, focus, disabled | Icon + text in each segment. Web: native radios in a `radiogroup` named by the permission, 32 px high (44 px under a coarse pointer), `component.channel-settings.override-*`; a chosen Deny sits on `color.danger.wash` in `text.danger`, a chosen Allow on `color.positive.wash` in `text.positive`, a chosen Inherit on `state.selected` (v0.26). |
| 6.7 | Slider | Continuous, Stepped (chat font size 12–24, zoom 50–200 %) | Focus, dragging, disabled | Arrow keys step; value announced. Web (v0.31, `RangeField.svelte`): the browser's range input, 44 px tall, `component.slider.accent` as its accent colour, the label in `type.category` and the value ("120 %", "200 ms") at the end of the line in `slider.value-text`, also its `aria-valuetext`. Inside a menu it carries `data-menu-control`, so arrows up and down reach it while left and right stay its own. |
| 6.8 | Avatar | Sizes 16, 24, 32, 40, 80 · image, initials fallback, group (stacked; web: `GroupAvatar.svelte`, 5.6.2) | Loading (tint block), with status, animated (play on hover/focus) | Always a circle. Web: the initial shows until the picture has loaded and again if it fails; an animated picture loads its still URL (`/profile-images/{id}/still`) and switches to the animated one while the enclosing row (message, member or conversation row; otherwise the avatar) is hovered or holds focus, and always in the profile card; never under `prefers-reduced-motion: reduce`. Decorative (`alt=""`): the name is always next to it. |
| 6.9 | StatusIndicator | Online, idle, dnd, offline, invisible (drawn as offline) | — | Shape + colour; cut-out ring of the surface below; inner shapes are holes (2.3). Sizes `component.status.size-small` (avatars), `size-large`, `size-menu` (status menu). Web: `StatusIndicator.svelte`, decorative, its host names the status. |
| 6.10 | Skeleton | Text line, avatar, message, row, server icon, table row | Static | `state.hover` fill in light, `state.selected` in dark (`state.hover` is nearly invisible on `surface.chat`); hidden from screen readers; container announces "Loading messages". |
| 6.11 | ServerIcon | Server, instance, Home, unread conversation, Add (`+`) | Rest (circle), hover/focus (squircle), unread pill, mention badge, selected, offline, dragging | `component.rail.*`; morph with `MaterialShapes` on Android. |
| 6.12 | RailPill | Unread (8), hover (20), selected (40) | — | `unread.pill`; height animates over `motion.duration.base`. |
| 6.13 | ChannelRow | Text channel (with `#` or its icon), category header | Read, hover, unread, mentions, selected, muted, locked, focus, dragging | `component.channel-row.*`, `component.category.*`. A channel icon replaces `#` as a 20 px rounded square; a read-only channel with an icon shows its lock after the name. Members who can edit the channel get a gear at the trailing end, shown on hover, on focus within the row and on the selected row ("Edit channel general"). |
| 6.14 | ConversationRow | 1:1, group | Read, unread, selected, offline instance | Instance label when ≥ 2 instances. |
| 6.15 | UserPanel (user card) | With or without voice controls | Default, status menu open, status saving, menu error, user ID copied, offline, microphone muted, deafened, update available | `size.dock.*`, `component.user-panel.*`; aligned with the composer's base row (4.2); voice toggles live on the web since v0.30, development builds only on desktop (5.3). Web: `UserCard.svelte` with the status menu and `CustomStatusDialog.svelte` (5.3). |
| 6.15a | Navigator | Card (wide), drawer (narrow) | Default, drawer open | `component.navigator.*`: server strip, channel list, user card. |
| 6.15b | SideSheet | Docked, overlay | Closed, members, profile | `component.side-sheet.*`; `Ctrl+U`; focus moves in and back when it overlays. |
| 6.16 | ChatHeader | Channel, conversation, group | Topic collapsed / expanded | `component.chat-header.*`. |
| 6.17 | MessageRow | Group start (cozy/compact), continuation, system message (joins, pins) | Default, hover, focus, mentioned, highlighted (jump target), selecting text, pending, queued, failed, editing | Accessible name includes the author even on continuations. |
| 6.18 | MessageBlock | Paragraph, heading, subtext, quote, code block (folded past 20 lines, web v0.48), list, spoiler | Code block: hover shows "Copy code"; the fold strip shows all or collapses | Rendered per block (5.4). |
| 6.19 | MessageActionBar | Own message, other's message | Button hover, focus | `component.action-bar.*`; mirrors the context menu. |
| 6.20 | ReplyReference | Normal, original deleted, original not loaded | Hover, focus | Jumps to the original. |
| 6.21 | MentionChip | User, role, channel, `@everyone` | Hover, focus | `component.mention.chip-*`. |
| 6.22 | AttachmentImage | Static, animated, spoiler ("Spoiler" overlay) | Loading, loaded, error, removed | Alt text as accessible name. Web: `MessageAttachments.svelte`, `component.attachment.image-*`. |
| 6.23 | AttachmentFile | Card (web), compact row (desktop, until it handles files) | Default, pending (no link), downloading (progress), downloaded, error | Middle-truncated file name. Web: `component.attachment.file-*`; desktop rows: `attachment.row-*`. |
| 6.24 | Divider | Day, unread ("New" pill) | — | `component.unread-divider.*`. |
| 6.25 | JumpBar | New messages (top), Older messages / Jump to present (bottom) | Hover, focus | `component.jump-bar.*`. |
| 6.26 | Composer | Channel, conversation, edit inline, read-only | Empty, typing, with attachments, uploading, too long, offline, disabled | Includes reply bar and attachment tray. |
| 6.27 | AttachmentTray item | Image, file | Compressing (video), uploading, uploaded, error, spoiler on | "Add a description" for alt text. Web: `AttachmentTray.svelte`, `component.composer.tray-*`; Remove uses the hover-bar button. |
| 6.27a | DropOverlay | Channel, conversation | Shown while files are dragged over the chat pane | `component.drop-overlay.*`; hidden from assistive technologies, never focused. |
| 6.28 | TypingIndicator | 1, 2, 3–5, many | Static under reduced motion | Above the composer; keeps its row when empty. Not announced to screen readers. |
| 6.29 | Autocomplete popover | Users, channels, emoji | Results, no results ("No one called anx in Rust Lyon"), loading | Listbox semantics. |
| 6.30 | QuickSwitcher | — | Results, no results, loading | 5.10. |
| 6.31 | MemberRow | With activity, without | Hover, focus, offline (avatar 50 %) | `component.member-row.*`. |
| 6.32 | ProfileModal (web) | Other, friend, request received or sent, blocked, yourself · modal (≥ 752 px) or bottom sheet | About me loading (nothing shown), loaded, failed (muted line), empty; action busy, refused (alert); live updates | 5.7.1. Native modal `<dialog>`, `component.profile-modal.*`, blurred scrim with fallback. `ProfileModal.svelte`, opened through `profile-surfaces.svelte.ts`. |
| 6.32a | ProfileHoverCard (web) | In a server (roles, server date) or not | Waiting (450 ms), open, About me arriving, switching (200 ms), closing (200 ms) | 5.7.2. `popover="manual"`, `aria-hidden`, never on touch. `ProfileHoverCard.svelte`, `hover-card-controller.ts` (timing), `hover-card-placement.ts`. |
| 6.33 | ContextMenu | With icons, with shortcut hints, with danger items (last, separated), submenus | Item hover (`state.selected` with `text.heading`; apricot is kept for 'you' and 'now'), danger hover (`danger.fill`); keyboard focus shows only the focus ring, because the first item takes focus when the menu opens and a menu opened with the mouse must not show a filled danger item; disabled with reason | `component.context-menu.*`; arrow keys, type-ahead, `Esc`. Slint has no shadow tokens, so the menu gets a 1 px `context-menu.border` outline instead of `elevation.high`; the keyboard focus ring is drawn `focus-ring.offset` outside the item so it stays visible on the danger fill (`ContextMenuItem` in `primitives.slint`). Web (v0.23, `ContextMenu.svelte`): one component for every menu, a light-dismiss popover with `role="menu"`; at the pointer (right-click, long press) it opens down and to the trailing side, turned back when there is no room and kept `context-menu.viewport-margin` inside the window, lifting in when above; from a button or the keyboard it sits under the element (start, end, or at least as wide as it and as wide as its longest item up to `context-menu.max-width`, so the server menu never wraps an item), above near the bottom. Opened by a pointer the menu itself takes focus (no item looks chosen); from a button or the keyboard, the checked item or the first. Type-ahead jumps to the next item starting with the letter typed, accents ignored. Items that wait for the instance or the clipboard dim (`aria-disabled`, `aria-busy`) until done, then the result is read out; a refusal stays at the foot. A long press opens it when the finger lifts after `motion.delay.long-press` within `context-menu.long-press-move-tolerance`. The browser's own menu is kept in text fields, on links, on selected text and with Shift. Items 44 px under a coarse pointer. The message menu becomes a bottom sheet on touch phones (5.4). |
| 6.34 | Tooltip | Default, rail (instant, trailing side) | Shown after `motion.delay.tooltip` hover or immediately on focus | `component.tooltip.*`; never the only copy of essential information. |
| 6.35 | Dialog | Standard, destructive, typed confirmation | Default, submitting, error inline | One `surface.popover` card, `radius.lg`, no separate footer band; opens with the dialog transition (2.8); focus trapped; `Esc` closes (except while submitting); focus returns to the trigger. Bottom sheet on Android compact. |
| 6.36 | Toast / Snackbar | Info, success, with action ("Undo") | Auto-dismiss after 5 s (paused on hover/focus), dismissible | Polite live region; never for errors that need action. |
| 6.37 | NoticeBar | Info (`accent.fill`), warning (`warning.fill`), danger (`danger.fill`), success (`positive.fill`) | With / without action, dismissible or persistent | Full-width strip at the top of the window, as Discord's notices. |
| 6.38 | ConnectionDock | Hidden, reconnecting, offline, back online, session expired | — | Future voice slot. |
| 6.39 | EmptyState | Channel-start hero, compact | With one primary action | One title, one sentence, one action. |
| 6.40 | Badge | Count (mention), "New" pill | — | `component.badge.*`; "99+" cap; accessible text "3 mentions". |
| 6.41 | RoleChip | With colour dot | Removable | Colour dot plus name, never colour alone. |
| 6.42 | PermissionRow | Switch (role), tri-state (channel override) | Sensitive tag, locked | Plain-language description. The Sensitive tag (web: `component.permission-badge.*`) follows the name and is part of the switch's accessible name. |
| 6.43 | SettingsNav | Desktop column, Android list, admin web, web client (column; list page on phones) | Selected, focus, danger item | Discord settings look; 44 px items on the admin web. Desktop and web client: `component.settings.nav-*`, 32 px items (44 px under a coarse pointer on the web); groups with a sentence-case label, separated by a divider; the danger item fills `danger.fill` on hover (see 5.9). Wide, the open item joins the page as a tab (owner, 2026-12-07): it takes `settings.nav-tab-background` (the page's colour), runs into the page with square ends and hollowed corners (`nav-tab-corner-radius`) above and below, carries the accent strip (`nav-tab-strip-*`) and its label springs aside by `nav-tab-label-shift`; the navigation's lines keep the gap to the page in their own margin, since the scrolling column clips sideways. Narrow, the open item is an accent-washed pill with the same strip. Choosing a section plays the navigate sound. |
| 6.44 | UnsavedChangesBar | — | Visible, attention (leave attempted), saving, error | `elevation.high`. |
| 6.45 | Tabs | Standard | Selected, focus | Arrow keys move between tabs. |
| 6.46 | PaneResizeHandle | Vertical | Hover, dragging, focus | Keyboard resize. |
| 6.47 | ChatPanels (Android) | Channel panel, chat, members | Settling, dragging | `anchoredDraggable`, `size.mobile.panel-peek`. |
| 6.48 | AdminTable (web) | With search, pagination, row actions | Loading rows, empty, error | `<table>` with `<caption>` and `scope` headers. |
| 6.49 | AdminStatCard (web) | Health, number, storage bar | Normal, degraded, down | Status in words plus icon. |
| 6.51 | ReactionChip | Others', yours, add (smiley) | Hover, focus, pressed (yours), disabled (no history) | `component.reaction.*`; tooltip names who reacted, loaded on hover or focus. Web: `MessageReactions.svelte`. |
| 6.52 | EmojiPicker | Popover beside its button; bottom sheet on phones | Categories, recently used, search results, no results | `component.emoji-picker.*`; search first, then a bar of category icons (Phosphor Fill, hidden while searching; one Tab stop, arrows between them; the current one follows the list's scroll; a click scrolls there), then the emoji: one Tab stop, arrows keep the column across categories, Home and End the row (Ctrl: all), Page Up and Page Down between categories, Enter picks, Esc closes and focus goes back. Under a coarse pointer 44 px cells with 28 px emoji, and the bar scrolls sideways. About 320 built-in emoji in 8 categories with English and French search words; recently used kept in the browser. Web: `EmojiPicker.svelte`, moves in `emoji-grid.ts`. In a server channel (v0.27), the server's own emoji follow Recently used under its name, its first emoji standing for them in the bar, and search finds them by name first. |
| 6.58 | CustomEmoji | Inline (22 px), jumbo (48 px), in a reaction chip, a picker cell, a suggestion, a settings row (40 px tile on `surface.field`); deleted (reaction only) | Still, animated (still frame under reduced motion), unknown (the text `:name:`), failed to load (the text `:name:`) | `component.custom-emoji.*` (ADR-0028). The text alternative and tooltip are `:name:` with the server's name for the emoji, never the name written in the markup (anyone can write `<:Click_here:id>`); inside a control that names it, the picture is decorative. A deleted emoji's reaction shows a dashed `missing-border` square named "a deleted emoji". Web: `CustomEmojiImage.svelte`, `ReactionEmoji.svelte`, `ComposerSuggestions.svelte`, `EmojiSettings.svelte`; rules in `custom-emoji.ts`. |
| 6.55 | ChoiceRow | With an icon (channel type), with a description (template, destination category), plain | Unchecked (a pill card on the `choice.background` well, its knob a hole ringed in `choice.knob-ring`), hover (`choice.background-hover`), checked (the accent wash `choice.background-checked`; the knob fills `choice.knob-checked` and its `choice.knob-dot` springs in on the icon spring, owner's Soft Anime references, 2026-12-07), focus (ring around the card), disabled (inside a busy fieldset) | `component.choice.*`; the native radio is unseen (`sr-only`), the whole card its label, at least 44 px, `radius.xl` so one line reads as a pill; choosing plays the press sound (2.11). Rows of one choice sit in a `fieldset` with a `legend`. Web: `ChoiceOption.svelte`; desktop: `components/choice.rs`. |
| 6.57 | InviteLimitsFields | Inside "Invite people" (behind a disclosure) and "Create an invite" | Default (7 days, no limit), changed, disabled while an invite is created | Two native `<select>`s with a label above, styled as text fields (`component.text-field.*`) with a caret in `component.invite.select-icon`; side by side from 2 × `component.invite.field-basis`, stacked on a phone. Choosing changes nothing on the instance: the dialog's button applies the limits. Web: `InviteLimitsFields.svelte`, presets and wording in `invites.ts`. |
| 6.56 | ServerPreview | — | Name typed or "Your server" placeholder, icon or initials, any template | `component.server-preview.*`: the navigator card in miniature on `surface.navigator` with a 1 px `border.divider`, the strip with the icon selected and its apricot pill, the header, categories and rows with the sidebar's own tokens and type at their real size, the first channel selected; cut at `server-preview.max-height`. Hidden from screen readers (it repeats the form). Web: `ServerPreview.svelte`. |
| 6.54 | IconPicker, PictureCrop | Server icon (circle at rest, animated allowed), channel icon (rounded square, always still); since v0.36 the crop dialog also frames avatars (a circle) and banners (the profile card's 5:2 band) | Empty (initials or `#`), with icon, uploading, removing, error; crop dialog: opening, unreadable, cropping, uploading, upload error | `component.icon-picker.*`. The Overview shows the current icon at 80 px with "Upload icon" and "Remove icon", saved at once. Choosing a file opens "Choose the square": the picture on a stage, the kept square framed in white with the rest under `color.scrim`, starting on the centred square (what the instance keeps without a crop); drag, wheel and pinch move and zoom around the pointer, the stage takes arrow keys (Shift for larger steps), + / − and Enter (saves, as the dialog's button does; Escape cancels), a zoom slider and "Centre it" do the same; the result shows at its real size where it lives (two strip tiles, or a read and a selected channel row). The file is sent untouched with `crop_x`, `crop_y`, `crop_size` in picture pixels, or none for the centred square; the instance compresses. Avatars (v0.36): "Frame your avatar", the frame and its dimmed outside a circle, samples at 80 and 40 px, round, `crop_size` too. Banners: "Frame your banner", a 5:2 frame (the stage is as wide as the dialog and as tall as the band needs), the sample is the profile card with the band in it, `crop_width` (the instance derives the height). Each opens on the largest centred part. Animated pictures show their first frame in the dialog under reduced motion, and channel ones always. Web: `IconEditor.svelte`, `PictureCropDialog.svelte`, `picture-crop.ts`. Desktop: `settings/icon_editor.rs`, `settings/user/profile.rs`, `settings/picture_crop_dialog.rs`, `settings/picture_crop.rs`; the stage shows an animated picture's first frame, and a WebP's EXIF orientation is ignored as the instance ignores it. |
| 6.53 | PinsPanel | Popover under the header's pin button; bottom sheet on phones | Loading, empty, error with Try again, list | `component.pins.*`; newest pin first; Jump for messages loaded in the list, Unpin for those who may. Web: `PinnedMessagesPanel.svelte`. |
| 6.59 | NotificationPermissionBar (web) | — | Shown once connected while the browser was never asked and the bar never answered; hidden for good after either button | `component.notice-bar.invite-*`: the mention wash and leading bar, bell icon, the sentence, "Turn on notifications" (Primary) and a close button "Not now"; wraps under 480 px; the result ("Notifications turned on.") is read out. `NotificationPermissionBar.svelte`. |
| 6.60 | NotificationSettingsDialog (web) | Server, channel (with "Same as the server"), conversation | Mute group first or level group first (the menu item that opened it); a running timed mute as its own checked row ("Until 18:40", "Now") | A 6.35 dialog with two 6.55 choice groups, Cancel and Save; the result is read out ("Notification settings saved for Rust Lyon."). `NotificationSettingsDialog.svelte`; rules in `notifications.ts`, storage in `lib/notification-settings.ts`. |
| 6.61 | SearchField (web) | Header (grows on focus), sheet (full width) | Empty (filters and the switcher's door), typing a filter's name, typing a value (its suggestions), filled (clear button), focused | `component.search.field-*` and `suggestions-*`: a `combobox` owning a `listbox`, focus kept in the field (`aria-activedescendant`); the suggestion count is said politely. `MessageSearchField.svelte`; rules in `search-query.ts` and `search-suggestions.ts`. |
| 6.62 | SearchResults (web) | Docked side sheet, overlay, full window | Idle, loading (skeleton slips), results, more loading, more failed, 1 000 reached, no results, too large, rate limited, failed; a result opening ("Opening…") | `component.search.*`; count announced once a search ends; sort as native radios; chips "Remove filter: From Ada"; facets "#dev, 2 results"; slips are `article`s named by their author, Jump a real button. `MessageSearchPanel.svelte`, state in `message-search.svelte.ts`. |
| 6.64 | VoicePanel (web) | Connecting, connected, reconnecting, problem, notice | Signal unknown, good, fair, poor; no microphone; Try again or not | `component.voice-panel.*`; above the user card (5.3). `VoicePanel.svelte`, words in `voice-panel.ts` |
| 6.65 | VoiceParticipant (web) | In a voice channel's list | Idle, speaking, muted, deafened, cannot speak | `component.voice-participant.*` (5.3), inside `ChannelSidebar.svelte` |
| 6.66 | UserLimitField (web) | Create channel, channel Overview | Unlimited, 1 to 25 | A native select like 6.57. `UserLimitField.svelte` |
| 6.67 | VoiceLevelMeter (web) | Without threshold (automatic sensitivity, push-to-talk), with threshold (manual sensitivity) | Silent (nothing listening), quiet, heard | `component.voice-meter.*`: an 8 px pill on `surface.field`; the level under the threshold in `text.muted`, past it in `accent.indicator` (without a threshold, all of it); the threshold is a native range input drawn as a 4 × 20 px `text.heading` mark. `role="meter"` named "Niveau du micro" in dB; redrawn every frame without transitions, so reduced motion changes nothing. `VoiceLevelMeter.svelte` |
| 6.68 | PushToTalkKeyRecorder (web) | — | No key, recording, recorded (letter or named key) | `component.key-chip.*` key cap, a secondary record button and a ghost clear button; results read out ("Appuyer pour parler : V.", "Touche pour parler effacée."). `PushToTalkKeyRecorder.svelte` |
| 6.69 | SoundboardPopover (web) | Popover above the voice panel's button; bottom sheet on narrow windows | Sounds, empty (with "Ajouter des sons" or who can add), blocked (not connected, no permission, cannot speak, deafened), cooling down; tile hover, focus, your join sound (outline and header line) | `emoji-picker.*` surface, `surface.field` tiles, `voice-meter.*` cooldown bar; one Tab stop, arrows, tile menu by right-click, long press, Shift+F10. `SoundboardPopover.svelte` |
| 6.70 | SoundTrimmer (web) | Inside "Ajouter un son" | Reading, unreadable, too large, ready, previewing, adding | Waveform (`voice-meter.*`, kept bars apricot), Start, End and Volume `RangeField`s, Écouter/Arrêter. `AddSoundDialog.svelte` |
| 6.71 | SoundEmoji (web) | Tile, settings row, by a participant | Unicode, server emoji, none or deleted (speaker glyph) | Decorative; size from a token. `SoundEmoji.svelte` |
| 6.72 | StreamView (web) | In the conversation sheet's place while you watch a shared screen | Connecting (avatar and "Connexion à l'écran…"), not coming after 10 s (what to do), paused by the instance (connection too slow), live, ended (one sentence, then it closes), fullscreen, phone (navigation button); sound band: mute, volume 0–200 % per sharer, "Avec son" / "Sans son" / "Sourdine activée" | `stream-view.*` on `color.media.*`; 44 px sound controls; Esc closes, focus returns to the chip; "Sans son" read out once; loaded lazily. `StreamView.svelte` |
| 6.73 | ScreenSoundHelpDialog (web) | From the share's options or the "no sound" notice, on Linux only | Copy, copied (2 s, kept under reduced motion), copy failed | ModalDialog with numbered steps; each `pactl` command in a `screen-sound-help.*` well with its own Copy button, named "Copier la commande de l'étape {n}"; loaded lazily. `ScreenSoundHelpDialog.svelte` |
| 6.74 | CallView (web) | In the conversation sheet's place while you look at your call | Grid (default), speaker view (picked or last speaker large, strip of 8), more than nine people (avatars under the tiles), alone, phone (navigation button, one column); control band: microphone, camera (off, starting, on), share, disconnect | `call-view.*` on `color.media.*`; layout toggles `aria-pressed`; Esc goes back to the chat, focus returns to the opener; asks for the pictures it shows (`watchCameras`) and none once closed or under the stream view; loaded lazily. `CallView.svelte`, `call-view.ts` |
| 6.75 | CallTile (web) | One person in the call view | Camera (cropped), screen (letterboxed, live chip), your camera (mirrored), no picture (avatar 80 or 40 px), connecting (avatar until the first frame), paused ("Connexion trop lente", a mark in the chip in the strip), your camera starting, speaking (2 px `media.speaking` ring inside the edge), muted (crossed microphone in the name chip) | One toggle over the tile, "Mettre {nom} en avant" (`aria-pressed`) described by the person's states, or "Regarder l'écran de {nom}"; muted, autoplay, inline video with explicit size. `CallTile.svelte` |
| 6.76 | PictureViewer (web) | A message's pictures, over the whole app | Opening (the preview at the fitted size), loading (notice after 340 ms), loaded, full size failed (preview kept, "Réessayer"), nothing loaded, fit or actual size (only when larger than the room), link copied, copy refused; one picture or several ("2 / 4", wrapping) | Native modal `<dialog>` labelled by the file name, described by the sender line and the position; focus starts on "Fermer" and returns to the picture; Left / Right change pictures, Esc closes; 44 px controls; `component.picture-viewer.*`. Docs: [web-picture-viewer.md](docs/design/web-picture-viewer.md) |
| 6.77 | AttachmentPlayer (web) | A video (stage box and band) or a sound (file card with a player) under a message | Ready (nothing loaded), playing (pauses any other), cannot play (download card and note, focus moved to its link), pending (card without link) | Native `controls`, named "Vidéo clip.mp4" / "Audio memo.mp3"; focus in `media.focus` on the stage. `MessageAttachments.svelte`, `attachment-preview.ts`, `component.attachment.video-*`. |
| 6.77 | AttachmentPlayer, video (desktop) | A video in a message's card and in the media viewer | Idle (play glyph, controls shown), loading, playing (controls hidden 2.5 s after the pointer rests), paused, ended, cannot play (the file card) | Controls over the bottom edge on `video-player.controls-scrim-*`, the dark theme's colours in both themes; 32 px in the card, 44 px in the viewer; the screen is a focus stop with Space/K, J/L, arrows, M, F. `messages/video_player.rs` |
| 6.78 | ForwardMessageDialog (web) | "Forward" on a message | Places listed, searching, no match, nowhere to send, 1 to 5 picked (others disabled at 5), sending, some refused (reason on each row, success line, alert), all sent (closes, chat status line) | ModalDialog; search with the people picker's field and 48 px rows (`people-picker.*`), places as square `#` tiles, people as avatars; native checkboxes; counter as the field's description and a polite live region; the forward's preview; one nonce pair per place for retries; rows keep their opening order; loaded lazily. `ForwardMessageDialog.svelte`, `forward-messages.ts` |
| 6.79 | Forward block (web) | A forward in the message list | Origin known (footer button), origin unknown (date only) | 4 px `message.quote-bar-*`; "Forwarded" mark and footer in `type.message-timestamp`, `text.muted` (footer `text.secondary` and underlined on hover, 24 px, 44 px under a coarse pointer); never the mention tint. `MessageItem.svelte` |
| 6.80 | GifPicker (web) | The composer's GIF button, when the instance has GIFs | Loading (still row-shaped blocks), Favoris, Tendances, search results, next page loading or failed, no result, no favourite, offline (retries on `online`), rate-limited, key refused, failed, favourites not loaded; a tile hovered or focused (star shown), starred, star refused (200 at most, too many changes); an ad tile | Popover `role="dialog"` "Sélecteur de GIF" in the emoji picker's shell (432 × 480, sheet on phones); "Search KLIPY" placeholder and "Powered by KLIPY" (Klipy's terms); tabs as a `tablist`; justified 96 px rows in Klipy's order; one roving Tab stop for tiles then the active tile's star; arrows by order and by row, Up from the first row to the search; titles as names; stars `media.stage` chips, apricot when on; 44 px under a coarse pointer; still JPEG tiles while animations are kept still; loaded lazily. `GifPicker.svelte`, `gif-picker.ts`, `lib/klipy.ts`, `component.gif.*` |
| 6.81 | MessageGif (web) | A message that is only a Klipy media address | Loading (placeholder box), playing, kept still (canvas frame and "GIF ▶" key), played on demand, failed (the link comes back) | 224 px high, width from its shape; `loading="lazy"`, `referrerpolicy="no-referrer"`; named "GIF de KLIPY". `MessageGif.svelte`, `component.gif.message-*`, `play-button-*` |
| 6.82 | CreatePollDialog (web) | "Sondage" in the "/" menu | Empty, typing (counters), repeated or too long answer (said live), missing question or answers (said on send, focus moved), 2 answers (no Remove), 10 answers (no Add) | ModalDialog with the text field tokens; the question counter always shown, answers' from 45 of 55; Enter moves to the next answer and adds one after the last, never sends; Switch for several answers; native select for the duration. Lazy chunk. `CreatePollDialog.svelte` |
| 6.83 | PollCard (web) | A poll message, single or multiple choice | Open (results hidden), voted or "Voir les résultats" (results), ended (results, crown on the leaders), pending, read-only (cannot vote: marks inert) | `role=radiogroup` of `role=radio` buttons (one Tab stop, arrows move without voting) or a `group` of `role=checkbox` buttons; each answer described by "2 votes, 67 %"; the count is a button "2 votes, 67 %, voir qui a voté pour « Pizza »". `component.poll.*`. `PollCard.svelte`, rules in `poll-view.ts`, clock in `poll-clock.svelte.ts` |
| 6.84 | PollVotersDialog (web) | A poll answer's count | Loading, none, list, more to load, more failed | ModalDialog with the member rows of "who reacted"; 100 per page, "Afficher plus" while pages come full. Lazy chunk. `PollVotersDialog.svelte` |
| 6.85 | CreateChecklistDialog (web) | "Checklist" in the "/" menu | Empty, typing (counters), too long item (said live), missing title or items (said on send, focus moved), 1 item (no Remove), 25 items (no Add) | ModalDialog with "Créer un sondage"'s fields; three rows to start; Enter goes to the next row. Lazy chunk. `CreateChecklistDialog.svelte` |
| 6.86 | ChecklistCard (web) | A checklist message | Nothing ticked, some ticked (who and when), all ticked, editing (fields, trash, add; 25 items: add disabled; 1 item: no trash), pending, read-only (marks inert) | `component.poll.*`; `role=checkbox` rows ≥ 44 px; a `progressbar` level with a live region. `ChecklistCard.svelte`, `ProgressMeter.svelte` |
| 6.87 | ProgressBarDialog (web) | "Progression" in the "/" menu, or "Mettre à jour" on a card | Create (0 sur 100), update (filled in), invalid label, value or maximum (said on send, focus moved) | ModalDialog: Libellé, then Valeur and Sur side by side with a numeric keyboard. Lazy chunk. `ProgressBarDialog.svelte` |
| 6.88 | ProgressBarCard (web) | A progress bar message | Percentage (out of 100), n/m, full, empty, pending, updatable (author or moderator) | `component.poll.*`; `progressbar` level eased over `motion.duration.slow`. `ProgressBarCard.svelte`, `ProgressMeter.svelte` |
| 6.89 | PageCard and SiteLabel (web) | A link to a page, and the first line of every provider card | Hero, thumbnail, text only; picture loading (sized box), picture failed (dropped); seal in the page's colour or dusk; hovered (lit ground), focused (ring around the card) | Whole card one link, one Tab stop; `component.link-preview.*` (`seal-*`, `card-background-hover`, `page-title-text`, `external-icon`). `PageCard.svelte`, `SiteLabel.svelte` |
| 6.90 | Video screen card (web) | A YouTube video or Short link | Poster loading or failed (stage and key), lit key (hover, focus), pressed, playing (player, close key), offline line; desktop: playing in the Mellow player | Poster button named with title, channel, length, start and playlist; YouTube's mark as a pointer-only link; `screen-*`, `play-button-*`, `brand-mark-*`, `now-playing-*` (desktop). `VideoEmbed.svelte`, `YouTubeMark.svelte`, `design/brands/` |
| 6.91 | AudioPlayer (web) | A sound attachment | Ready (flat or known shape), loading (notice after 340 ms), playing (apricot key), paused, ended, connection lost, offline, unreadable (download card), sending (file card) | Group "Audio {nom}"; play key 44 px; waveform slider with `aria-valuetext`, Space and arrows; speed, mute, volume (fine pointers); `component.audio-player.*`. `AudioPlayer.svelte`, `audio-player.ts`, `audio-waveforms.svelte.ts` |
| 6.92 | IncomingCallCard (web) | A call ringing the reader, anywhere in the app (5.6.3) | One-to-one, group, already in a call (hint), Do not disturb (silent, still Melli, no focus), over a dialog (stacked modal), answering | Floating card, Melli `incoming-call`, Refuser and Décrocher, Ctrl+Entrée, Échap |
| 6.93 | CallBanner (web) | A conversation whose call goes on (5.6.3) | Joinable (« Rejoindre »), in it with the view closed (« Afficher l'appel ») | Over the list under the header; the unread bar moves under it |
| 6.94 | CallMessage (web) | A call's message (5.6.3) | Ongoing, ended with its length, missed | Disc and one line |
| 6.63 | SearchMatch | Inside any message block a search result renders (not code blocks) | — | `<mark>`: `color.match.background`, `text.heading`, semibold, `radius.xs`; never apricot. Ranges from the server in UTF-16 units, never cutting a surrogate pair (`search-highlights.ts`). |
| 6.50 | Melli | The character alone; a host on apricot switches its marks to ink | The states of 2.10, each animated or still, and the web's one-shot chime | Decorative (`aria-hidden`; `accessible-role: none` on the desktop): the host names what it stands for. Web: `Melli.svelte`, size from a length token. Desktop: `components/melli.rs`, size from a length token. |

Before adding a component, check this list. A new component is added here first, with variants and states.

---

## 7. Accessibility

Target: WCAG 2.2 level AA on all three surfaces, verified with real assistive technologies. Every colour pair is checked by the token generator (2.3); where a convention borrowed from Discord conflicts with AA, AA wins.

### 7.1 Contrast and colour

- Text pairs and non-text pairs in section 2.3 meet AA in both themes and are enforced by the token generator.
- Information is never carried by colour alone: status shapes, unread pills and heading colour, the mention bar, the "New" pill text, icons and words in permission and switch states, words in status messages.
- Role colours are adjusted for readability (2.3).

### 7.2 Keyboard (desktop)

`Ctrl` means `Cmd` on macOS. Shortcuts follow Discord's wherever Discord has one. They are listed in Settings → Keybinds and in a cheat sheet (`Ctrl+/`).

| Area | Keys | Action |
|---|---|---|
| Global | `Ctrl+K` | Quick switcher |
| Global | `Alt+Up` / `Alt+Down` | Previous / next channel or conversation |
| Global | `Alt+Shift+Up` / `Alt+Shift+Down` | Previous / next unread channel |
| Global | `Ctrl+Shift+Alt+Up` / `Down` | Previous / next channel with unread mentions |
| Global | `Ctrl+Alt+Up` / `Ctrl+Alt+Down` | Previous / next server |
| Global | `Esc` | Close the topmost popover, menu or dialog (the profile hover card first, then the profile modal); otherwise mark the channel as read |
| Global | `Shift+Esc` | Mark the whole server as read |
| Global | `Shift+PageUp` | Jump to the oldest unread message |
| Global | `Ctrl+U` | Open or close the side sheet (members) |
| Global | `Ctrl+Shift+M` / `Ctrl+Shift+D` | Mute microphone / deafen (web since v0.30, connected or not) |
| Global | The push-to-talk key (none by default) | Hold to talk in push-to-talk mode, while connected (web since v0.31). Works while typing, without typing its character; released when the tab loses focus, since browsers only see keys in a focused tab |
| Global | `Ctrl+Shift+T` | New message (conversation) |
| Global | `Ctrl+Shift+U` | Upload a file |
| Global | `Ctrl+E` | Emoji picker (reserved until it ships) |
| Global | `Ctrl+F` | Search (reserved, section 9) |
| Global | `Ctrl+,` | User settings |
| Global | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| Global | `Ctrl+/` | Keyboard shortcut cheat sheet |
| Global | `F6` / `Shift+F6` | Move focus between regions: rail → channel sidebar → message list → composer → member list (and header); in narrow windows, entering the rail or sidebar opens the drawer |
| Rail, sidebar, member list | `Up` / `Down`, `Home` / `End` | Move focus (roving focus, one tab stop per list) |
| Rail, sidebar | `Enter` / `Space` | Open |
| Sidebar | `Left` / `Right` | Collapse / expand category |
| Rail, roles, channels (settings) | `Ctrl+Shift+Up` / `Down` | Move the focused item up or down |
| Any focusable item | `Shift+F10` or Menu key | Context menu |
| Message list | `Up` / `Down`, `PageUp` / `PageDown`, `End` | Previous / next message, scroll, jump to present |
| Focused message | `R` reply, `E` edit (own), `Ctrl+C` copy text, `F2` select text, `Alt+Enter` mark unread, `Backspace`/`Delete` delete (with confirmation), `Shift+Delete` delete own without confirmation, `Enter` open the actions menu | Message actions (Discord's message keybinds plus `F2`) |
| Focused message | `Tab` | Move into the message's links, chips, attachments, "Copy code" buttons and code folds ("Show all (42 lines)") |
| Composer | `Enter` / `Shift+Enter` | Send / new line |
| Composer | `Up` (empty) | Edit last message |
| Composer | `Ctrl+B` / `Ctrl+I` | Bold / italic |
| Composer | `Ctrl+U` (with a selection) / `Ctrl+Shift+X` | Underline / strikethrough (web since v0.50; without a selection `Ctrl+U` stays the member list's) |
| Composer | `/` at the start of a line | The "/" menu: formatting and commands (web since v0.50) |
| Dialogs | `Tab` cycle, `Esc` cancel, `Enter` primary action when focus is in a field | — |

Focus visibility: a 2 px `color.focus` ring with a 2 px gap, following the element's radius (including the squircle morph), shown on keyboard focus only, never removed. A text field matches `:focus-visible` on a click too, so on the web (WP1 of the 2026-11 note) the composer, focused almost all the time, shows its ring only when focus came from the keyboard: the shell records the last input modality on `<html>` (`data-input-modality`: Tab and F6 set `keyboard` when they move focus, so Tab accepting a composer suggestion keeps a pointer session; arrow keys outside text fields set `keyboard`; a pointer down sets `pointer`) and the composer's ring follows it. Other text fields keep their ring on any focus: they are entered on purpose and have no other boundary. After a touch closes the phone drawer, focus returns to its button without a ring (design pass target, WP2 of the 2026-11 note, not shipped yet). Focused elements are never obscured by sticky bars (WCAG 2.4.11): the message list scrolls the focused message clear of the composer and both jump bars.

### 7.3 Screen readers

Desktop (Slint with AccessKit: VoiceOver, NVDA/Narrator, Orca):

- Every interactive element sets `accessible-role`, `accessible-label` and, where useful, `accessible-description`, `accessible-checked` or `accessible-value`.
- Regions have names: "Servers", "Channels in Rust Lyon", "Messages in #general", "Message composer", "Members of Rust Lyon".
- Message accessible name pattern: "[Mentions you.] Ana, Moderator, today at 14:32: Has anyone tried Slint on Wayland? Edited. 2 attachments. Replying to Léo." In French: « [Te mentionne.] Ana, Modération, aujourd’hui à 14:32 : Quelqu’un a testé Slint sous Wayland ? Modifié. 2 pièces jointes. En réponse à Léo. » Continuation messages repeat the author.
- Every accessible name, description and announcement exists in English and French in the same catalogue as the visible copy (ADR-0022); region names in French: « Serveurs », « Salons de Rust Lyon », « Messages dans #général », « Zone de saisie », « Membres de Rust Lyon »; badges: « Rust Lyon, 3 mentions, non lu ».
- Text that cannot be selected with the pointer is still fully exposed as the message's accessible text; "Select text" mode exposes an editable-text role so screen-reader users can review it character by character.
- Labels are sentence case on screen and in the accessibility tree, so screen readers never spell out capitals.
- Badges are text: "Rust Lyon, 3 mentions, unread".
- New messages in the open channel are announced politely when the user is at the bottom, if the accessibility setting is on (the spike exposes a live region; real-AT verification pending, section 9).
- Decorative elements (skeleton bars, dividers, quote bars, reply spines, status cut-outs) are hidden from the tree.

Android (TalkBack, Switch Access, keyboards):

- Message rows merge descendants; custom accessibility actions expose Reply, Edit, Copy text, Mark unread, Delete.
- The chat pane exposes "Show channels" and "Show members" as custom actions; the top app bar buttons do the same, so the panels never require a swipe.
- `contentDescription` on meaningful icons and images, `null` on decorative ones; status is in the row's description ("online").
- Heading semantics on the channel name and settings section titles; pane titles for the three panels.
- Typing indicators are excluded from announcements; send results use polite live regions ("Message sent" only when sending was slow or failed before).

Admin web: semantic HTML first (`<nav>`, `<main>`, `<table>`, `<label>`), `aria-live="polite"` on htmx-swapped status regions, focus moved to the new content heading after a page-level htmx swap, skip link "Skip to content".

### 7.4 Targets

| Surface | Minimum target | Notes |
|---|---|---|
| Android | 48 × 48 dp (`minimumInteractiveComponentSize`, `size.mobile.row-height`) | The 40 dp highlight sits inside a 48 dp row. |
| Admin web | 44 × 44 CSS px | Includes navigation items and table row actions. |
| Web client | The desktop sizes with a mouse; 44 × 44 CSS px (`size.hit.web-min`) under a coarse pointer | Rows, tabs, header, hover-bar and menu buttons, emoji cells and inline links all grow; short tabs ("All") widen to 44 px too. |
| Desktop | 24 × 24 px absolute minimum (WCAG 2.5.8); Discord's own sizes give 32 px for rows, hover bar buttons and header icons, 48 px for rail icons, 24 px for category headers | Pointer-first. Touchscreen laptops are an open question (section 9). |

Drag-and-drop actions (reordering servers, roles, channels) and the Android panel swipes always have a non-drag alternative (WCAG 2.5.7).

### 7.5 Text scaling and reflow

- Desktop: Zoom level 50–200 % scales the whole UI; Chat font size 12–24 px scales messages. At 200 % zoom, panes keep their proportions and the breakpoints of 4.2 apply to the zoomed width, so the layout collapses to the drawer rather than clipping. Channel names truncate with a tooltip in the sidebar; the sidebar can be widened to 360 px.
- Android: system font scale up to 200 % (non-linear on Android 14+); layouts tested at `fontScale = 2f` in previews.
- Admin web: works at 400 % zoom (reflow at 320 px width, WCAG 1.4.10).
- Web client: every size token is in `rem`, so browser zoom and the browser's text size both scale the interface; at 200 % the breakpoints of 4.5 apply to the zoomed width, and every screen reflows at 320 px without scrolling sideways (long words, URLs and code blocks wrap or scroll inside their block).

### 7.6 Motion, time and media

- Reduced motion as in 2.8.
- No time limits on reading; toasts with actions stay while hovered or focused, and their actions remain available elsewhere (for example "Undo delete" is also in the message's menu for 10 s).
- Spoilers and animated media require a user action to reveal or play by default.

---

## 8. UX copy: voice and tone

Mellow speaks like a calm friend who also happens to run the server: plain, direct, never blaming. Every string exists in English and French (ADR-0022); neither is a word-for-word translation of the other. Where Discord has a well-known phrase for the same action ("Mark as read", "Jump to present", "You're viewing older messages", "Copy text", "Mark unread", "Server settings"), Mellow uses the same words so the interface feels familiar; it never copies Discord's marketing or jokes.

Rules:

- Sentence case everywhere, on screen as in source strings: buttons, titles, category headers, member groups, form labels and the "New" pill. Nothing is rendered in capitals.
- Active voice, second person ("You can't send messages here"), first person plural for the app only when it acts ("We couldn't reach…").
- Buttons name the action: "Save changes", "Ban Ana", "Create invite". Never "OK", "Submit", "Yes".
- Results echo the action: "Changes saved", "Copied", "Ana was banned".
- Errors say what happened, why if we know, and what to do. No "Oops", no "Something went wrong" without a next step, no error codes in the main sentence (codes go in a "Details" disclosure for admins).
- Empty states invite the next action in one sentence.
- No exclamation marks, including in places where Discord uses them ("Welcome to #general", not "Welcome to #general!"). No emoji in system copy.
- Use the user's words: "server", "channel", "Messages", "instance". Never "guild", "payload", "websocket", "token".
- Name the instance whenever it matters (errors, sign-in, multi-instance contexts), because self-hosted means different places with different rules.
- Numbers and dates use the user's locale; relative dates only for "Today" and "Yesterday".

French (Français):

- **Tutoiement** everywhere (« Tu ne peux pas envoyer de messages ici »), the register of a friend who runs the server and of the French Discord interface; the app says « on » or the passive voice when it acts, never « nous » for a single action that failed (« Impossible de joindre chat.example.org »).
- Sentence case, as in English. Buttons are infinitive verbs (« Enregistrer les modifications », « Bannir Ana », « Créer une invitation »); results are past participles (« Modifications enregistrées », « Copié »).
- French typography: a narrow no-break space (U+202F) before « ? », « ! » and « ; », a no-break space (U+00A0) before « : » and inside « guillemets », typographic apostrophes (’), the ellipsis character (…), « e-mail » not « email », thousands with a narrow no-break space (« 1 204 »), sizes in Ko, Mo, Go.
- Words users already know from Discord in French: « serveur », « salon », « Messages privés », « Marquer comme lu », « Revenir au présent », « Répondre », « Copier le texte », « Paramètres utilisateur ». « Instance » stays « instance ».
- No anglicisms where French has a common word: « diapos » not « slides », « relire » not « reviewer », « notes de version » not « changelog »; product names stay as they are.
- Avoid gendered agreement on the person addressed or named (« Ana ne fera plus partie du serveur » rather than « Ana sera retiré(e) »), without inclusive punctuation.

Examples:

| Situation | English | Français |
|---|---|---|
| Message failed | "Not sent. Retry · Delete" | « Non envoyé. Réessayer · Supprimer » |
| Upload too large | "photo.heic is 48 MB. chat.example.org accepts files up to 25 MB." Until the instance tells its limit, the web client says "photo.heic is 48 MB, more than chat.example.org accepts." | « photo.heic fait 48 Mo. chat.example.org accepte les fichiers jusqu’à 25 Mo. » |
| Too many files | "You can attach up to 10 files to one message." | « Tu peux joindre jusqu’à 10 fichiers par message. » |
| Long code block (v0.48) | "Show all (42 lines)" · "Collapse" · "Copy code" → "Copied" ("Code copied" read out); refused: "Couldn't copy", "Couldn't copy the code. Select it and copy it by hand." | « Afficher tout (42 lignes) » · « Réduire » · « Copier le code » → « Copié » (« Code copié » annoncé) ; refusé : « Copie impossible », « Impossible de copier le code. Sélectionne-le et copie-le à la main. » |
| Message too long | "Messages are at most 4,000 characters. Split this one into several messages." | « Un message fait au plus 4 000 caractères. Coupe celui-ci en plusieurs messages. » |
| Sending while uploading | "Your files are still uploading. Send again once they're done." | « Tes fichiers sont encore en cours d’envoi. Renvoie le message quand ils sont prêts. » |
| Drop overlay | "Drop to attach to #general" · "You can add a message before sending." | « Dépose pour joindre à #général » · « Tu pourras ajouter un message avant l’envoi. » |
| Connection lost | "Reconnecting to chat.example.org… Messages you send will wait until you're back." | « Reconnexion à chat.example.org… Les messages que tu envoies partiront dès ton retour. » |
| Permission missing | "You can't send messages in #announcements." | « Tu ne peux pas envoyer de messages dans #annonces. » |
| Instance unreachable | "We couldn't reach chat.example.org. Check the address, or try again if your connection is down." | « Impossible de joindre chat.example.org. Vérifie l’adresse, ou réessaie si ta connexion est coupée. » |
| Selecting text | "Selecting text · Esc to finish" | « Sélection du texte · Échap pour terminer » |
| Empty server | "No channels yet. Create the first one to get the conversation going." · "Create a channel" | « Aucun salon pour l’instant. Crée le premier pour lancer la conversation. » · « Créer un salon » |
| Empty conversations | Title "No conversations yet" · "Message a friend, or someone from a server's member list." · "New message" | Titre « Pas encore de conversation » · « Écris à un ami, ou à quelqu’un de la liste des membres d’un serveur. » · « Nouveau message » |
| Empty bans | "No one is banned from Rust Lyon." | « Personne n’est banni de Rust Lyon. » |
| Kick confirmation | Title "Kick Ana from Rust Lyon?" · Body "Ana will be removed from the server. They can rejoin with a new invite." · Buttons "Cancel" / "Kick Ana" | Titre « Expulser Ana de Rust Lyon ? » · Texte « Ana ne fera plus partie du serveur. Une nouvelle invitation lui permettra de revenir. » · Boutons « Annuler » / « Expulser Ana » |
| Ban confirmation | Title "Ban Ana from Rust Lyon?" · Body "Ana will be removed and won't be able to rejoin, even with an invite." · Field "Reason (optional, visible to moderators)" · Select "Delete their recent messages" (Don't delete, Last hour, Last 24 hours, Last 7 days) · Buttons "Cancel" / "Ban Ana" | Titre « Bannir Ana de Rust Lyon ? » · Texte « Ana ne fera plus partie du serveur et ne pourra pas revenir, même avec une invitation. » · Champ « Raison (facultatif, visible par la modération) » · Liste « Supprimer ses messages récents » (Ne rien supprimer, Dernière heure, Dernières 24 heures, 7 derniers jours) · Boutons « Annuler » / « Bannir Ana » |
| Delete channel | Title "Delete #old-announcements?" · Body "All 1,204 messages in this channel will be deleted for everyone. This can't be undone." · Field "Type old-announcements to confirm" · Buttons "Cancel" / "Delete channel" (enabled when the name matches). Web (v0.24) says "All messages in this channel…" until the instance tells the count | Titre « Supprimer #anciennes-annonces ? » · Texte « Les 1 204 messages de ce salon seront supprimés pour tout le monde. C’est irréversible. » · Champ « Saisis anciennes-annonces pour confirmer » · Boutons « Annuler » / « Supprimer le salon » |
| Delete category | Title "Delete the category Games?" · Body "Its channels stay, without a category. This can't be undone." · Buttons "Cancel" / "Delete category" | Titre « Supprimer la catégorie Jeux ? » · Texte « Ses salons restent, sans catégorie. C’est irréversible. » · Boutons « Annuler » / « Supprimer la catégorie » |
| Move a channel | Menu "Move up", "Move down", "Move to category…" · Dialog "Move #general", "It goes to the end of the category you choose.", "No category", "Here now" · Button "Move channel" · Read out "Moved #general to Games." · Refused "Couldn't move the channel: someone else changed it at the same time. Try again." | Menu « Monter », « Descendre », « Déplacer vers une catégorie… » · Dialogue « Déplacer #général », « Il ira à la fin de la catégorie choisie. », « Aucune catégorie », « Ici actuellement » · Bouton « Déplacer le salon » · Annonce « #général déplacé dans Jeux. » · Refus « Impossible de déplacer le salon : quelqu’un d’autre l’a modifié au même moment. Réessaie. » |
| Delete own message | Title "Delete this message?" · Body "It will be removed for everyone." · Buttons "Cancel" / "Delete message" · Hint "Tip: hold Shift while deleting to skip this next time." | Titre « Supprimer ce message ? » · Texte « Il sera supprimé pour tout le monde. » · Boutons « Annuler » / « Supprimer le message » · Astuce « Maintiens Maj en supprimant pour passer cette étape la prochaine fois. » |
| Add a server | Title "Create a server" · Body "Give it a picture, a name and a start. You can change all of it later." · "Upload icon", hint "Optional: the initials show until you add one." · Field "Server name" · "Start with": Friends, Community, Study group, Gaming, Blank, each described by its channels ("general, photos, plans") · "Preview" · Link "Have an invite already? Join a server" · Buttons "Cancel" / "Create" ("Creating…" while busy) | Titre « Créer un serveur » · Texte « Donne-lui une image, un nom et un point de départ. Tu pourras tout changer ensuite. » · « Envoyer une icône », aide « Facultatif : les initiales s’affichent tant qu’il n’y en a pas. » · Champ « Nom du serveur » · « Commencer avec » : Amis, Communauté, Groupe d’étude, Jeux vidéo, Vierge, chacun décrit par ses salons (« général, photos, sorties ») · « Aperçu » · Lien « Tu as déjà une invitation ? Rejoindre un serveur » · Boutons « Annuler » / « Créer » (« Création… ») |
| Join a server | Title "Join a server" · Body "Enter an invite to join a server someone already runs." · Field "Invite code", placeholder `AE8C-78A9-K2QF`, helper "Paste or type the code someone gave you. Capitals and dashes are optional." · Link "Don't have an invite? Create a server" · Buttons "Cancel" / "Join" ("Joining…") | Titre « Rejoindre un serveur » · Texte « Saisis une invitation pour rejoindre un serveur qui existe déjà. » · Champ « Code d’invitation », exemple `AE8C-78A9-K2QF`, aide « Colle ou tape le code qu’on t’a donné. Majuscules et tirets facultatifs. » · Lien « Pas d’invitation ? Créer un serveur » · Boutons « Annuler » / « Rejoindre » (« Ajout du serveur… ») |
| Invite people | Title "Invite friends to Rust Lyon" · Body "Send this code to a friend. They enter it under Add a server, then Join a server." · The code ("Creating an invite…" while empty), read out as "Invite code: A E 8 C, 7 8 A 9, K 2 Q F" · Button "Copy code" ("Copied" for 2 s; "Invite code copied" read out) · "This invite expires in 7 days and has no use limit." ("never expires", "can be used once", "can be used 10 times") · Disclosure "Change expiry and uses": "Expire after", "Maximum uses" ("No limit", "1 use", "5 uses"), "The current code keeps working until it expires.", button "Create a new code" ("Creating…"; "New invite code: …" read out) · Button "Close" | Titre « Inviter des gens sur Rust Lyon » · Texte « Envoie ce code à quelqu’un. La personne le saisit dans Ajouter un serveur, puis Rejoindre un serveur. » · Le code (« Création de l’invitation… » tant qu’il est vide), lu « Code d’invitation : A E 8 C, 7 8 A 9, K 2 Q F » · Bouton « Copier le code » (« Copié » pendant 2 s ; « Code d’invitation copié » annoncé) · « Cette invitation expire dans 7 jours et n’a pas de limite d’utilisations. » (« n’expire jamais », « ne peut servir qu’une fois », « peut servir 10 fois ») · Volet « Modifier la durée et les utilisations » : « Expire après », « Utilisations maximum » (« Sans limite », « 1 utilisation », « 5 utilisations »), « Le code actuel reste valable jusqu’à son expiration. », bouton « Créer un nouveau code » (« Création… » ; « Nouveau code d’invitation : … » annoncé) · Bouton « Fermer » |
| Create an invite (server settings) | Title "Create an invite" · "Expire after", "Maximum uses" · Buttons "Cancel" / "Create invite" ("Creating…") · Rows "23 / 100 uses · Expires in 3 days", "4 uses · Never expires", "Expired" | Titre « Créer une invitation » · « Expire après », « Utilisations maximum » · Boutons « Annuler » / « Créer l’invitation » (« Création… ») · Lignes « 23 / 100 utilisations · Expire dans 3 jours », « 4 utilisations · N’expire jamais », « Expirée » |
| Create channel | Title "Create channel" (or "Create category") · "Channel type": "Text channel" ("Messages, pictures and links.") or "Category" ("A heading that groups channels in the list."), not from a category's `+`, whose subtitle says "in Games" · Field "Channel name" with a `#` prefix (or "Category name"), names kept as typed, no placeholder · Field "Topic (optional)", helper "Shown at the top of the channel." · Buttons "Cancel" / "Create channel" (or "Create category") | Titre « Créer un salon » (ou « Créer une catégorie ») · « Type de salon » : « Salon textuel » (« Messages, images et liens. ») ou « Catégorie » (« Un titre qui regroupe des salons dans la liste. »), pas depuis le `+` d’une catégorie, dont le sous-titre dit « dans Jeux » · Champ « Nom du salon » avec le préfixe `#` (ou « Nom de la catégorie »), noms gardés tels quels, sans exemple · Champ « Sujet (facultatif) », aide « Affiché en haut du salon. » · Boutons « Annuler » / « Créer le salon » (ou « Créer la catégorie ») |
| Leave server | Title "Leave 'Rust Lyon'" · Body "Are you sure you want to leave Rust Lyon? You won't be able to rejoin unless you are re-invited." · Buttons "Cancel" / "Leave server" (Danger; Cancel has focus) | Titre « Quitter « Rust Lyon » » · Texte « Tu veux vraiment quitter Rust Lyon ? Tu ne pourras revenir qu’avec une nouvelle invitation. » · Boutons « Annuler » / « Quitter le serveur » (« Départ du serveur… ») |
| Revoke invite | Title "Revoke this invite?" · Body "The link will stop working. People who already joined stay in the server." · Buttons "Cancel" / "Revoke invite" | Titre « Révoquer cette invitation ? » · Texte « Le lien ne fonctionnera plus. Les personnes déjà arrivées restent sur le serveur. » · Boutons « Annuler » / « Révoquer l’invitation » |
| Leaving a masked link | Title "Leaving Mellow" · Body "This link goes to example.com/page. Only open links you trust." · Buttons "Cancel" / "Open link" | Titre « Tu quittes Mellow » · Texte « Ce lien mène à example.com/page. N’ouvre que les liens de confiance. » · Boutons « Annuler » / « Ouvrir le lien » |
| Session expired | "Your session on chat.example.org has ended. Sign in again to keep chatting." · "Sign in" | « Ta session sur chat.example.org a pris fin. Reconnecte-toi pour continuer à discuter. » · « Se connecter » |
| Server emoji (settings) | "Pictures everyone here can put in messages and reactions by typing :name:." · "Upload emoji" · "Still emoji" / "Animated emoji" with "12 / 50" ("· Full") · Empty "No emoji yet. Upload a picture and everyone here can use it as :name:." · Rows "Adding…", "Waiting for the others…" · Errors "Couldn't add parrot.gif: it weighs 300 KB, and emoji are at most 256 KB." / "…: this server has no room left for this kind of emoji. Delete one first." / "…: the instance couldn't use this picture. Try another file, or a shorter animation." / "…: you added many pictures in a short time. Wait a few minutes, then try again." · Names "Use 2 to 32 letters, digits or _." / "Another emoji here already has this name." | « Des images que tout le monde ici peut mettre dans ses messages et ses réactions en tapant :nom:. » · « Importer des emoji » · « Emoji fixes » / « Emoji animés » avec « 12 / 50 » (« · Complet ») · Vide « Pas encore d’emoji. Importe une image et tout le monde ici pourra l’utiliser avec :nom:. » · « Ajout… », « En attente des autres… » · Erreurs « Impossible d’ajouter parrot.gif : elle pèse 300 Ko, et un emoji fait au plus 256 Ko. » / « … : ce serveur n’a plus de place pour ce type d’emoji. Supprimes-en un d’abord. » / « … : l’instance n’a pas pu utiliser cette image. Essaie un autre fichier, ou une animation plus courte. » / « … : tu as ajouté beaucoup d’images en peu de temps. Patiente quelques minutes, puis réessaie. » · Noms « Utilise 2 à 32 lettres, chiffres ou _. » / « Un autre emoji d’ici porte déjà ce nom. » |
| Delete emoji | Title "Delete :party:?" · Body "Messages that use it will show its name instead. Its reactions stay, and people can still take theirs back." · Buttons "Cancel" / "Delete emoji" | Titre « Supprimer :party: ? » · Texte « Les messages qui l’utilisent afficheront son nom à la place. Ses réactions restent, et chacun peut encore retirer la sienne. » · Boutons « Annuler » / « Supprimer l’emoji » |
| Emoji in the composer and reactions | Button "Choose an emoji" · Suggestions "Emoji matching :pa", read "3 emoji. Up and Down to choose, Enter or Tab to insert." · Deleted reaction "a deleted emoji" ("You reacted with a deleted emoji") | « Choisir un emoji » · « Emoji correspondant à :pa », lu « 3 emoji. Haut et Bas pour choisir, Entrée ou Tab pour insérer. » · « un emoji supprimé » (« Tu as réagi avec un emoji supprimé ») |
| Emoji picker | Search "Find the perfect emoji" · Bar "Categories" · Help (screen readers) "Arrows to move, Page Up and Page Down to change category, Enter to choose, Esc to close." | Recherche « Trouve l’emoji parfait » · Barre « Catégories » · Aide « Flèches pour te déplacer, Page précédente et Page suivante pour changer de catégorie, Entrée pour choisir, Échap pour fermer. » |
| Permission bar (web) | "Get a notification when someone mentions you or writes to you." · "Turn on notifications" · close "Not now" · read out "Notifications turned on." or "Your browser blocked notifications. You can allow them later in the site settings." | « Reçois une notification quand quelqu’un te mentionne ou t’écrit. » · « Activer les notifications » · fermer « Plus tard » · « Notifications activées. » ou « Ton navigateur a bloqué les notifications. Tu pourras les autoriser plus tard dans les paramètres du site. » |
| Browser notification (web) | Title "#general · Rust Lyon", "Ana" or "Weekend crew", with ", 3 new messages" after a burst · body "Ana: see you at 7?", or "New message from Ana" without previews · "Sent a file" · spoilers read "spoiler" | « #général · Rust Lyon », « , 3 nouveaux messages » · « Ana : on se voit à 7 h ? », ou « Ana t’a écrit » · « A envoyé un fichier » · « spoiler » |
| Notification settings (web) | Menu "Mute…" / "Unmute" (read out "Rust Lyon unmuted.") · "Notification settings…" · dialog "Notifications for Rust Lyon" · "Mute": "Don't mute", "For 15 minutes", "For 1 hour", "For 8 hours", "For 24 hours", "Until I turn it back on", "Until 18:40" ("Now") · "Notify me about": "All messages", "Only mentions", "Nothing", "Same as the server" ("Now: Only mentions.") · "Save" | « Rendre muet… » / « Réactiver » (« Son réactivé pour Rust Lyon. ») · « Paramètres de notification… » · « Notifications pour Rust Lyon » · « Rendre muet » : « Ne pas rendre muet », « Pendant 15 minutes », …, « Jusqu’à ce que je le réactive », « Jusqu’à 18:40 » (« En cours ») · « Me notifier pour » : « Tous les messages », « Seulement les mentions », « Rien », « Comme le serveur » · « Enregistrer » |
| Notifications settings page (web) | "While your status is Do not disturb, nothing notifies you. These settings stay in this browser." · "Desktop notifications": "Your browser will ask you once." / "Mentions and direct messages show on your desktop while Mellow is in the background." / "Your browser blocks notifications from this site. Allow them in the site settings next to the address, then come back." / "This browser can't show notifications from Mellow." | « Quand ton statut est Ne pas déranger, rien ne te notifie. Ces réglages restent dans ce navigateur. » · « Notifications sur le bureau » : « Ton navigateur te demandera une seule fois. » / « Les mentions et les messages privés s’affichent sur ton bureau quand Mellow est en arrière-plan. » / « Ton navigateur bloque les notifications de ce site. Autorise-les dans les paramètres du site, à côté de l’adresse, puis reviens ici. » / « Ce navigateur ne peut pas afficher les notifications de Mellow. » |
| Message search (web) | Field "Search Rust Lyon" / "Search conversations" · "Clear search" · groups "Filters", "People", "Channels", "Contains", "Days" · "from: Messages a person wrote", "in: Messages in a channel", "has: Messages with a link, file, picture or pin", "before: Messages before a day" · "Go to a channel, server or person · Ctrl K" · read "7 suggestions. Up and Down to choose, Enter to add." | Champ « Rechercher dans Rust Lyon » / « Rechercher dans les conversations » · « Effacer la recherche » · « Filtres », « Personnes », « Salons », « Contient », « Jours » · « from: Messages écrits par une personne », « in: Messages d’un salon », « has: Messages avec lien, fichier, image ou épinglés », « before: Messages d’avant un jour » · « Aller à un salon, un serveur ou une personne · Ctrl K » |
| Search results (web) | Title "11 results", "1,000+ results" · read "11 results for pizza." · "Relevance" / "Newest" · chips "From Ada", "In #general", "Has a link", "Before 30 Oct 2026", remove "Remove filter: From Ada" · "Narrow to a channel", "Narrow to a person" · "Jump" ("Jump to Ada's message"), "Opening…" · end "These are the first 1,000 results. Add words or filters to reach the others." | Titre « 11 résultats », « 1 000+ résultats » · lu « 11 résultats pour pizza. » · « Pertinence » / « Plus récents » · « De Ada », « Dans #général », « Avec un lien », « Avant le 30 oct. 2026 », « Retirer le filtre : De Ada » · « Limiter à un salon », « Limiter à une personne » · « Voir » (« Voir le message de Ada »), « Ouverture… » · « Voici les 1 000 premiers résultats. Ajoute des mots ou des filtres pour atteindre les autres. » |
| Search states (web) | Idle "Search messages in Rust Lyon" · "Messages must hold every word you type, in any order. Accents and capitals don't matter." · None "No messages match" · "Check the spelling, use fewer words or remove a filter." · Too fast "Searching too often" · "You searched many times in a row. Wait a few seconds, then try again." · Too long "Searches are at most 256 characters. Shorten this one." · Failed "Couldn't search messages: the instance could not be reached. Try again." | « Rechercher des messages dans Rust Lyon » · « Les messages trouvés contiennent tous les mots que tu tapes, dans n’importe quel ordre. Accents et majuscules ne comptent pas. » · « Aucun message ne correspond » · « Vérifie l’orthographe, mets moins de mots ou retire un filtre. » · « Trop de recherches d’affilée » · « Tu as lancé beaucoup de recherches à la suite. Attends quelques secondes, puis réessaie. » · « Une recherche fait au plus 256 caractères. Raccourcis celle-ci. » |
| Opening a search result (web) | "This message is more than 1,000 messages back in #archive. Scroll up to reach it." · "This message was deleted, or you can no longer read it." · "This conversation is no longer in your list." | « Ce message est à plus de 1 000 messages en arrière dans #archive. Remonte pour l’atteindre. » · « Ce message a été supprimé, ou tu ne peux plus le lire. » · « Cette conversation n’est plus dans ta liste. » |
| Notifications denied | "Notifications are off for Mellow. You won't hear about mentions or messages." · "Open Android settings" | « Les notifications de Mellow sont désactivées. Tu ne recevras aucune alerte pour les mentions ni les messages. » · « Ouvrir les réglages Android » |

Destructive confirmation pattern:

- The title is a question naming the object.
- The body states the consequence and whether it can be undone.
- The destructive button repeats the verb and the object, uses the Danger variant, and is never the default focus. Default focus goes to "Cancel".
- Typed confirmation only for irreversible actions affecting many people (deleting a channel, a server, an account, an instance user).

---

## 9. Open questions and items to validate

Brand and legal:

1. **Mellow logo**: chosen (Melli, 2.10), on the web and the desktop, with macOS and Linux app icons. Still to do: the Windows `.ico` (with a Windows installer), the Android adaptive icon and the admin header.
2. **Trade-dress review** before any public release: check accent hue, logo, fonts, default avatars and marketing screenshots against the brand rules of ADR-0022 (inherited from ADR-0012).
3. **Emoji set**: Twemoji (familiar to Discord users, CC-BY 4.0 with attribution) is preferred over Noto Color Emoji. Confirm that a maintained COLR font build of Twemoji renders in Slint on all three desktop platforms and on Android, and measure its size; otherwise fall back to Noto Color Emoji or the system emoji font.

Fidelity:

4. **Dimension check against Discord**: overlay screenshots of Mellow and the current Discord desktop client at 100 % zoom and verify every row of the table in 4.2 (especially the hover bar, compact mode, typing band and member rows, whose values were taken from Discord's CSS as publicly known in 2023–2024). Since ADR-0022 only the pane order, pane widths and interaction targets are kept; colours, radii and line heights are Mellow's own.
5. **Muted channels**: AA leaves only a small step between read (7.40:1) and muted (6.00:1) channels in dark. Test with Discord users whether muted channels are still recognisable; if not, add a muted icon after the name.
6. **Mention highlight in apricot instead of Discord's gold**: confirm with users that it still reads as "this mentions you" at a glance.

Product scope:

7. **"Server" vs "instance"**: validate with five users that "instance" is understood after the one-line explanation on the welcome screen; alternatives are "host" and "community".
8. **Message search**: post-MVP according to ARCHITECTURE.md (SQLite FTS5). The header reserves the slot and `Ctrl+F` is kept free; users expect it early.
9. **Link previews** are not in the MVP; reactions, the emoji picker and pins shipped on the web (v0.17), without the `Ctrl+E` shortcut yet, custom emoji with ADR-0028 and forwarding with ADR-0039 (v0.46). Still to decide for forwards: whether the pins panel and the search results should show a forward's bar and origin (today they show its words only), and whether Discord users miss the forwarded message's original author, which ADR-0039's snapshot does not carry. Confirm scope and order of the rest.
10. **Group conversation size**: "Up to 9 people" (10 including you) is assumed; confirm the server limit.
11. **Cross-instance conversations**: excluded (no federation). Confirm the copy and that the picker hides people from other instances rather than disabling them.
12. **Default notification level** for new servers ("Only @mentions"): confirm with the product owner; Discord defaults to "All messages" for small servers.
13. **Self-signed certificates**: the MVP refuses invalid certificates without a bypass. Decide whether to add trust-on-first-use pinning later (needs a security review).

Platform and technical:

14. **Cross-message selection**: impossible with Slint's `StyledText` (ADR-0010). Mellow ships Copy text, Select text (`F2`), Copy code and Copy link instead. Revisit if Slint gains selectable styled text; consider "Copy messages" for a focused range if users ask.
15. **Inline spoilers and underline**: `StyledText` cannot hide a span inside a sentence or render `__underline__`. Decide whether to render spoiler paragraphs as whole hidden blocks (current spec) or to extend the block splitter.
16. **Composer formatting preview**: Slint's text input does not render inline styles, so the composer shows raw Markdown, as Discord did before its rich composer. Check later Slint versions. Web (v0.50): the composer is a `textarea`, so the "/" menu writes visible Markdown; live formatting while typing (the ROADMAP's "Notion style") needs a rich editor in its place and is a later slice.
17. **Slint live regions and screen readers**: no one has listened to the spike with VoiceOver, NVDA or Orca yet; this is required before the message list is considered done. If live regions do not work on a platform, "Announce new messages" is unavailable there.
18. **Variable fonts in Slint**: confirm that Figtree's `wght` axis renders in Slint; otherwise bundle static instances (400, 500, 600, 700, 800). Re-check the clipped accented capital ("É") seen in the spike once the real font is bundled.
19. **Zoom implementation in Slint**: confirm that multiplying length tokens by `zoom` covers every element (including std-widgets used for scrolling), or use the window scale factor if Slint exposes it.
20. **Jump to message with estimated row heights**: `ListView` estimates variable heights; landing exactly on a target message must be prototyped.
21. **Reduced-motion detection on Linux desktops** beyond GNOME: find reliable signals or rely on the in-app setting.
22. **Script coverage**: decide which Noto subsets to bundle versus relying on system fallback, and validate right-to-left message rendering.
23. **Android panel gestures**: validate the three-panel drag against the system back gesture and with Switch Access; verify `anchoredDraggable`, `MaterialShapes` morphing and `LoadingIndicator` in the pinned Compose Material 3 version, falling back to stable APIs if needed.
24. **Android dynamic colour**: off for brand identity. Consider an opt-in "Use wallpaper colours" setting after the MVP if users ask.
25. **Touchscreen desktops**: consider a "Touch" density that raises desktop targets to 44 px.

Dusk direction (ADR-0022, proposed), decisions for the owner:

30. **Plum-tinted neutrals**: the dusk family (hue 322) is the core of the new identity. Confirm it reads "warm evening" and not "purple" on real screens, especially low-quality laptop panels; the fallback is the same family at lower chroma.
31. **Apricot unread divider**: Discord users read a red line as "new". Validate that the apricot divider with its "New" pill is noticed as quickly.
32. **Hovered servers stay neutral**: Discord fills hovered servers without artwork with blurple; Mellow uses the selected tone so apricot means "you" and "now". Confirm the owner wants this restraint.
33. **Sentence-case labels**: dropping Discord's uppercase category and group labels is the most visible typographic change; it needs a Rust change on desktop (`live_rows.rs`, `shell_rows.rs`).
34. **Inset sheet**: costs 8 px around the chat on wide windows; confirm on 1280 × 800 and on 13-inch laptops.
35. **24 px message line**: about 9 % fewer messages per screen than Discord's 22 px; Compact density stays available for people who want more.
36. **Desktop reduced-motion setting**: shipped as a stored choice (2.8); "Match system" waits for Slint to expose the OS preference.
37. **Navigator and side sheet** (v0.16): test with Discord users that servers and channels in one card, and members on demand, are found without help; check that the side sheet closed by default does not hide who is online for people who rely on it (the setting is remembered per server).
38. **Typing indicator above the composer**: a change from Discord, made so the composer and the user card share a bottom edge; validate that it is still noticed.
39. **Microphone and headset hidden until voice**: resolved in v0.30: they ship with voice on the web, stored per browser.
40. **Icon tile**: confirm the gradient tile at 16 and 32 px on Windows, GNOME and KDE taskbars and on light and dark browser tabs; the textured variant stays for marketing only.
41. **French copy review** by a native speaker before release, and the language setting's place (User settings → Language).
42. **Profile modal data the protocol lacks** (5.7.1): servers in common, friends in common and a personal note need the server; the web cannot compute them honestly (it knows only the member lists it has loaded, and nobody's friends but yours). Proposal: `GET /users/{id}/profile` gains `mutual_guild_ids` (the reader's guilds the person is in, from `guild_members`, one indexed query) and `mutual_friend_ids` (bounded, never for a blocked or blocking pair), and a private note per reader (`user_notes(owner_id, target_id, text ≤ 256)`, `PUT /users/@me/notes/{id}`) shown under the dates. Conversation calls would bring the « Appeler » button.
43. **Hover card on touch**: none by design (5.7.2); confirm that phone users find the modal by tapping, and that 450 ms feels neither sluggish nor jumpy with a mouse.

Link cards and the sound player (2026-11-14), what the instance would need to send (none of it is built; each is an optional protocol field, a `mellow-protocol` change made with the server):

42. **Fields for richer cards and players.** (a) A YouTube video's **length** (`youtube_video.duration_seconds` exists but oEmbed does not give it; YouTube's Data API needs a key, the watch page's `lengthSeconds` costs a 1.4 MB page): decide whether an instance may read it from the page or a configured API key. (b) The **channel's avatar** for the band (oEmbed gives `author_url` only; it would be a second picture per preview through the same pipeline, which ADR-0044 kept to one). (c) A page's **favicon** for the seal (`<link rel=icon>`, a second small picture per preview). (d) A page's **kind and byline** (`og:type`, `article:author`, `article:published_time`, `profile:username`) for the article and profile layouts. (e) A sound's **waveform and length** computed when it is uploaded (`Attachment.audio = { duration_milliseconds, waveform: 48 levels }`; the server already decodes most audio uploads with Symphonia to transcode them to Opus, ADR-0045, so the levels cost one pass over samples it reads anyway; Ogg uploads would need that pass too), which would show the shape before the first play and spare the second download. Recommended order: (e), then (a), then (c); (b) and (d) after a look at what members actually post.
43. **YouTube's mark** follows YouTube's API branding guidelines as read on 2026-11-14 (unaltered white monochrome icon on a dark ground, linking to the video, smaller than the content). Check the brand site's minimum size for the icon (20 px high is assumed) and whether the full-colour icon is preferred on dark grounds before a public release.

Visual validation still to do:

26. Render both themes on real screens (OLED phone, low-quality laptop IPS, sunlight) and check that the dusk layers stay distinguishable, especially the ground versus the sheet and the user card (`#150F16` versus `#221B23`).
27. Check apricot versus amber and red distinguishability under protanopia, deuteranopia and tritanopia simulation, even though none carries meaning alone.
28. Usability test the multi-instance rail with users who have two or more instances.
29. Test with real assistive technologies: VoiceOver (macOS), NVDA and Narrator (Windows), Orca (Linux), TalkBack and Switch Access (Android).

---

## 10. Defaults we rejected

For each, the reason it was rejected for Mellow:

| Default | Why we rejected it | What we do instead |
|---|---|---|
| Pixel-perfect Discord clone including blurple and gg sans | Uses Discord's brand identity (trade-dress risk), and gg sans cannot be licensed | Discord's concepts and behaviour with Mellow's own layout and look (ADR-0022) |
| Faithful Discord look with only the accent changed (ADR-0012) | A clone is judged against the original and loses; the owner wants Mellow to compete | Dusk: Mellow's colour, type, shape and motion in the Navigator layout |
| Discord's embed: a coloured bar on the card's edge, a blue title, the video under the text | Every link looks like a message quote, a video like a document; the coloured side stripe is the most common template tell | Pages headed by the site's seal and lit as one link; videos as screens on the media stage with the poster first (5.4, Link cards) |
| No provider marks at all (the 2026-11-05 provider embeds) | YouTube's guidelines ask apps showing its content to attribute it with its mark, and the owner wants YouTube recognisable at a glance | YouTube's unaltered white icon on the screen card's band, small and linking to the video; other providers keep words |
| A made-up waveform before the sound is known (a seeded random shape, as some chat apps draw) | It would show a shape that is not the sound's | A flat line until the real shape is read, or sent by the instance later |
| The browser's own `<audio>` controls | Grey, different in every browser, a 300 px seek bar that says nothing about the sound | Mellow's player: the waveform is the seek bar (5.4, Sound player) |
| A new layout (single column, threads first) | Discord users would have to relearn where things are | Same panes in the same order and sizes |
| Discord's cool greys | They are Discord's identity, and several fail AA for text roles | Plum-tinted dusk neutrals, checked at AA by the generator |
| Poll results as thin progress bars under each answer, in the accent | A strip of colour per row reads as a chart to decode, and apricot on every bar would claim everyone's votes as yours | The answer row itself fills like a level, dusk for others and apricot only for your own choice, with the share written beside it |
| Warm charcoal neutrals with apricot | Looks like several current AI and productivity products | Plum dusk, the evening sky Melli floats in |
| Navy neutrals | Too close to Discord's blue-grey family | Plum dusk, opposite apricot on the wheel |
| Masonry columns in the GIF picker, as Tenor, Giphy and Discord do | Columns read top to bottom, so the visual order is not Klipy's, which its terms require | Justified rows of one height, in reading order (v0.51) |
| Any blue or violet accent | Too close to blurple; a screenshot would look like Discord | Apricot, the complement of blurple |
| Four flush panes separated by lines and shadows | Busy, and the conversation does not stand out | One ground, one lit sheet, separation by tone and space |
| Apricot on every interactive state (hovered servers, focused menu items) | The accent stops meaning anything | Apricot only for "you" and "now"; neutral selected tone elsewhere |
| Uppercase, tracked-out labels | They shout, read worse and are a template tell | Sentence-case labels at 13 px semibold |
| "Moderators — 2" group headers | A dash joining label and number is noise | Label and a separate tabular count |
| Inter, the system UI font, or a second display face | Generic, or more weight to ship in both clients | Figtree only, tighter tracking at display sizes |
| One radius on everything | Flattens hierarchy | Concentric scale 4/8/12/16/24 by role |
| Square server icons (v0.1) | The circle-to-squircle morph is the most recognisable rail interaction | Circle at rest, settling into a squircle |
| Fake drag-selection across messages | Slint cannot do it; a half-working imitation loses text | Copy text, Select text (`F2`), Copy code, Copy link |
| Material baseline purple, standard Material navigation and dynamic colour on Android | Template look, and not how Discord mobile navigates | Three-panel model with Material 3 Expressive components and Mellow tokens |
| Expressive motion everywhere on Android | Restless, and costly | `MotionScheme.standard()`, springs only for the settle moments |
| Shimmering skeletons, per-item entrance animations on load, decorative loops | Restless and costly; nothing should draw while idle | Static skeletons; motion only for state transitions (2.8) |
| Glassmorphism, gradients, glow | Decoration without function, costly in Slint, hard to keep at AA | Flat tone steps; shadows only on floating layers |
| Hover-only message actions | Inaccessible to keyboard and touch users | Hover bar, context menu, message keybinds and accessibility actions |
| Silent connection problems | Users lose messages and trust | Connection dock, labelled pending, queued and failed messages |
| Text smaller than 12 px | Discord's 10 px "(edited)" and "NEW" are hard to read | 12 px floor |
| Discord's exact silhouette (72 px rail of circles, flat channel list, permanent member column) | The owner found that Dusk on that layout still reads as Discord | The navigator card, the sheet and the side sheet (4.2) |
| Palette-first navigation without a channel list | Two actions to switch channel, unread channels out of sight | The quick switcher stays one key or one click away ("Aller à… Ctrl K") |
| User panel shorter than the composer, misaligned | Two bars side by side at different heights look careless | `size.dock.*` shared by both |
| Melli on a transparent or white background as the app icon | Disappears on light tabs and docks; the owner disliked it | Melli on a dusk gradient tile |
| English-only interface | The owner and much of the first audience are French | English and French catalogues, tutoiement, French typography |
| A service worker with an offline shell for the installed web app | Chrome installs without one; a cached client can outlive the server it talks to, and caching risks keeping personal data on shared devices | No service worker: the installed window loads the client the server serves |
| An "Install the app" banner | Nags on every visit, and the browsers already offer installation | Nothing in the interface; the browser's own install entry |
| An invite code in an input with a Copy button beside it, created again on every change of a limit | The code looks like a form to fill, and every hover over a preset would leave a live invite behind | The code as the dialog's hero in a well, limits applied only by "Create a new code" (5.3) |
| Tailwind's screen breakpoints (`sm`, `md`, `lg`) | Arbitrary widths unrelated to the panes | Breakpoints summed from the pane tokens (4.2) |
| Discord's green add-server `+` and green switch with a check and a cross | Pixel for pixel Discord's controls, the last tells left on the rail and in settings | A neutral `+` like a server without artwork; the ink switch (6.5) |
| A disabled button as its own fill at half opacity | A dimmed apricot reads as a brown button that still invites a click | A quiet `state.selected` wash with a readable `text.muted` label |
| The platform monospace for code | Courier on macOS: thin slabs next to Figtree, poor `0O` and `1lI` | Source Code Pro, bundled and loaded only when code shows |
| Discord's yellow-to-green sensitivity bar | Its green is Discord's speaking colour; Mellow's "now" is apricot, and colour would be the only sign of which part is heard | The level past the threshold mark lights apricot like the speaking ring; the mark itself is a tall `text.heading` handle |
| A default push-to-talk key (many apps use a letter or Space) | A letter or Space would stop typing while in voice, on every keyboard layout | No default: the panel and the settings say a key is missing until one is recorded |
| Voices always routed through Web Audio for per-person volume | Chrome's echo cancellation hears what plays through media elements; routing every voice through Web Audio risks echo for people on speakers | Media elements up to 100 %, a `GainNode` only above it |
