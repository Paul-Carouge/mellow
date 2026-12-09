//! The chat's composer (`Composer.svelte`, DESIGN.md Â§5.5, ADR-0022 Â§4): the field whose base row
//! is as tall as the user card, the reply or edit bar above it, the attachment tray, the ":na" and
//! "@na" suggestions, the characters-left counter near the limit and the errors above the box.
//!
//! It owns its drafts and uploads and says what the person did through [`ComposerEvent`]; the
//! chat pane places it under the message list and turns the events into requests.

mod bubble;
mod drafts;
mod editor;
mod emoji_button;
mod gif_button;
mod pasted_picture;
mod saved_drafts;
mod slash_menu;
mod suggestions;
mod tray;
mod video_compression;

use std::cell::Cell;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, ClipboardEntry, ContentMask,
    Context, Entity, EventEmitter, ExternalPaths, Focusable as _, InteractiveElement as _,
    IntoElement, KeyBinding, ParentElement as _, PathPromptOptions, Pixels, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window,
    actions, canvas, deferred, div, fill, point, prelude::FluentBuilder as _, px, relative, size,
};
use gpui_base::motion::{Spring, spring};
use gpui_component::input::{
    InlineToken, InlineTokenContext, InputContent, InputEvent, Textarea, TextareaState,
};
use gpui_component::{Sizable as _, Size};
use mellow_client_core::interface_sounds::InterfaceSound;
use mellow_client_core::shared_logic::custom_emoji::with_emoji_names_as_markup;
use mellow_client_core::shared_logic::emoji_suggestions::replace_in_draft;
use mellow_client_core::shared_logic::format::{
    FileSize, FileSizeUnit, Locale, display_name, human_file_size,
};
use mellow_client_core::shared_logic::mentions::{composer_mention_chips, mentionable_people};
use mellow_client_core::shared_logic::message_length::{
    MAXIMUM_MESSAGE_LENGTH, MESSAGE_LENGTH_COUNTER_THRESHOLD, message_characters_left,
};
use mellow_client_core::shared_logic::role_mentions::with_role_names_as_markup;
use mellow_client_core::shared_logic::slash_commands::SlashCommandId;
use mellow_client_core::{ClientError, RestClient};
use mellow_protocol::{
    ApiErrorCode, Attachment, CustomEmoji, PublicUser, Role as ServerRole, Snowflake,
};

use crate::components::{
    Avatar, AvatarPerson, Button, ButtonVariant, IconButton, IconButtonColours, LiveRegion as _,
    bounds_recorder, icon, with_type,
};
use crate::i18n::catalogue::KbOrMbOrGb;
use crate::i18n::{Language, Strings, strings};
use crate::interface_sounds::play_interface_sound;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_BUTTON_LIP_HEIGHT, COMPONENT_COMPOSER_BUBBLE_SPRING_DAMPING,
    COMPONENT_COMPOSER_BUBBLE_SPRING_RESPONSE, COMPONENT_COMPOSER_BUTTON_SIZE,
    COMPONENT_COMPOSER_ERROR_PADDING_BLOCK, COMPONENT_COMPOSER_FOCUS_HALO_WIDTH,
    COMPONENT_COMPOSER_FOCUS_RING_WIDTH, COMPONENT_COMPOSER_ICON_SIZE,
    COMPONENT_COMPOSER_LIP_HEIGHT, COMPONENT_COMPOSER_MARGIN_INLINE,
    COMPONENT_COMPOSER_REPLY_BAR_BUTTON_SIZE, COMPONENT_COMPOSER_REPLY_BAR_ICON_SIZE,
    COMPONENT_COMPOSER_REPLY_BAR_MIN_HEIGHT, COMPONENT_COMPOSER_REPLY_BAR_PADDING_INLINE,
    COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_HEIGHT, COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_MARGIN,
    COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_SPACING, COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_WIDTH,
    COMPONENT_COMPOSER_TYPING_HEIGHT, COMPONENT_ICON_BUTTON_ICON_SPRING_DAMPING,
    COMPONENT_ICON_BUTTON_ICON_SPRING_RESPONSE, COMPONENT_MENTION_CHIP_FACE_GAP_SHARE,
    COMPONENT_MENTION_CHIP_FACE_INSET_SHARE, COMPONENT_MENTION_CHIP_FACE_SHARE,
    COMPONENT_MENTION_CHIP_HEIGHT_SHARE, COMPONENT_MENTION_CHIP_PADDING_END_SHARE,
    COMPONENT_MESSAGE_EDITOR_HINT_GAP, FONT_WEIGHT_BOLD, SIZE_DOCK_HEIGHT, SIZE_DOCK_MARGIN,
    SPACE_2XS, SPACE_SM, SPACE_XS, TYPE_BODY, TYPE_MESSAGE, TYPE_MESSAGE_SUBTEXT, ThemeTokens,
};
use crate::theme::{animation_duration, color, delay, length, theme, token_pixel_scale};
use crate::tokio_bridge::spawn_on_network_runtime;

use bubble::Tool;
use drafts::ComposerDrafts;
pub use drafts::{MAXIMUM_ATTACHMENTS_PER_MESSAGE, TrayItem, TrayItemStatus};
use editor::MessageEditor;
use saved_drafts::{SavedDraft, WriteRequest};
pub use saved_drafts::{SavedDraftsFile, forget_saved_drafts, forget_saved_drafts_now};
use slash_menu::{SlashMenuList, SlashMenuState, is_dialog_command};
use suggestions::{
    MentionSources, Suggestion, SuggestionList, SuggestionQuery, SuggestionState, lip,
};

/// Drafts are written this long after typing pauses, never on every keystroke.
const DRAFT_WRITE_DELAY: Duration = Duration::from_secs(1);

/// Typing notices go out at most this often, as the web client sends them.
const TYPING_SEND_INTERVAL: Duration = Duration::from_secs(5);

/// The most read from a file when the instance states no limit (older servers): their default.
const UNSTATED_MAXIMUM_ATTACHMENT_BYTES: u64 = 25 * 1024 * 1024;

/// The key context of the composer's root; its keys bind inside it.
const COMPOSER_KEY_CONTEXT: &str = "Composer";

actions!(
    composer,
    [
        /// Enter: inserts the suggestion, saves the edit or sends; Shift+Enter keeps the field's
        /// new line.
        EnterInComposer,
        /// Up: the previous suggestion, or the last own message to edit from an empty field.
        UpInComposer,
        /// Down: the next suggestion.
        DownInComposer,
        /// Tab: inserts the suggestion, or moves on as Tab does elsewhere.
        TabInComposer,
        /// Shift+Tab: moves back, as elsewhere.
        ShiftTabInComposer,
        /// Esc: hides the suggestions, cancels the edit or the reply.
        EscapeInComposer
    ]
);

/// Binds the composer's keys over the text field's own; call once at start, after
/// `gpui_component::init`, so these win over the field's bindings for the same keys.
pub fn bind_composer_keys(cx: &mut App) {
    let context = Some("Composer > Input");
    cx.bind_keys([
        KeyBinding::new("enter", EnterInComposer, context),
        KeyBinding::new("up", UpInComposer, context),
        KeyBinding::new("down", DownInComposer, context),
        KeyBinding::new("tab", TabInComposer, context),
        KeyBinding::new("shift-tab", ShiftTabInComposer, context),
        KeyBinding::new("escape", EscapeInComposer, context),
    ]);
    emoji_button::bind_emoji_button_keys(cx, context);
}

/// The message a reply answers, as the bar names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyTarget {
    pub message_id: Snowflake,
    pub author_name: SharedString,
}

/// A message to send, its files uploaded already (ADR-0020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedMessage {
    pub channel_id: Snowflake,
    /// Trimmed; may be empty when files go alone.
    pub text: String,
    pub reply_to: Option<Snowflake>,
    pub attachments: Vec<Attachment>,
}

/// What Esc gave up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cancelled {
    /// The edit of this message, or a save of unchanged text.
    Editing {
        message_id: Snowflake,
    },
    Reply,
    /// Nothing was open: the chat may mark the channel as read (its unread bar).
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposerEvent {
    Send(ComposedMessage),
    /// Save `text` as the message's new content; an empty text asks to delete it, which the
    /// chat confirms. A refusal comes back through [`Composer::give_back_refused_edit`].
    Edit {
        message_id: Snowflake,
        text: String,
    },
    /// Someone typed in this channel; throttled already.
    Typing {
        channel_id: Snowflake,
    },
    /// Up in an empty field: edit the last own message of the open channel.
    EditLast,
    Cancel(Cancelled),
    /// "Unblock" on the notice of a conversation locked by a block; the answer comes back through
    /// [`Composer::finish_unblocking`].
    Unblock(BlockedRecipient),
    /// "/poll", "/checklist" or "/progress" chose a dialog; the "/query" is gone already.
    OpenCardDialog(SlashCommandId),
    /// The GIF button: open the GIF picker beside it, or close it.
    ToggleGifPicker,
    /// The emoji button or Ctrl+E: the chat opens the picker beside the button, drawn at
    /// `anchor`, and gives the pick back through [`Composer::insert_at_caret`].
    OpenEmojiPicker {
        anchor: gpui::Bounds<gpui::Pixels>,
    },
}

/// The other person of a one-to-one conversation the user blocked (ADR-0025): the field gives way
/// to a notice with "Unblock".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedRecipient {
    pub user_id: Snowflake,
    pub name: SharedString,
}

/// A failure said above the box until the next send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ComposerNotice {
    TooManyAttachments,
    UploadsRunning,
}

/// Whether a typing notice may go out now, given when the last one went.
fn is_typing_notice_due(last_sent_at: Option<Instant>, now: Instant) -> bool {
    last_sent_at
        .is_none_or(|sent_at| now.saturating_duration_since(sent_at) >= TYPING_SEND_INTERVAL)
}

/// The drafts kept across launches (`saved_drafts`): where, and what the file holds.
#[derive(Debug)]
struct KeptDrafts {
    file: Option<SavedDraftsFile>,
    /// The kept drafts are still being read: nothing is written until they are merged in.
    is_reading: bool,
    /// What the file holds, so an unchanged set is not written again.
    written: Vec<SavedDraft>,
    /// Writes once typing pauses; replaced (so cancelled) by every keystroke.
    pending_write: Option<Task<()>>,
    /// The window of the field the open channel's kept text goes back to.
    window: AnyWindowHandle,
}

/// The draft put aside while a message is edited in the same field, and the edit's original.
#[derive(Debug)]
struct EditSession {
    draft_aside: String,
    /// `None` after a refused save reopened: whatever is there then is saved.
    original_text: Option<String>,
}

#[allow(clippy::struct_excessive_bools)] // Independent flags of one view, each read on its own.
pub struct Composer {
    input: Entity<TextareaState>,
    /// The field's length after the last change, so a shorter text sounds as a deletion.
    text_length: usize,
    drafts: ComposerDrafts,
    editor: MessageEditor,
    edit_session: Option<EditSession>,
    reply_target: Option<ReplyTarget>,
    channel_label: SharedString,
    mention_candidates: Vec<PublicUser>,
    /// `mention_candidates`' usernames in lowercase, kept so each render does not rebuild them.
    mention_candidate_names: std::collections::HashSet<String>,
    current_user_id: Option<Snowflake>,
    /// The roles "@na" offers after people, highest first; empty outside a server channel.
    mentionable_roles: Vec<ServerRole>,
    /// The writer holds `MENTION_EVERYONE` in the open channel (ADR-0040).
    can_mention_everyone: bool,
    /// The open server's emoji, whose typed or picked `:name:` is sent as markup; empty outside a
    /// server channel.
    server_emojis: Vec<CustomEmoji>,
    can_send_messages: bool,
    can_attach_files: bool,
    blocked_recipient: Option<BlockedRecipient>,
    is_unblocking: bool,
    /// The field takes focus at the next render, once it is drawn again (after an unblock).
    is_field_focus_pending: bool,
    rest: Option<RestClient>,
    maximum_attachment_bytes: Option<u64>,
    /// Videos are compressed before upload where the system can (ADR-0046).
    video_compressor: Option<video_compression::VideoCompressor>,
    suggestions: SuggestionState,
    slash_menu: SlashMenuState,
    /// The caret and text the suggestions were last read from.
    suggestions_read_at: Option<(usize, usize)>,
    has_tried_sending_too_long: bool,
    notice: Option<ComposerNotice>,
    /// The latest upload result, for screen readers.
    announcement: SharedString,
    last_typing_sent_at: Option<Instant>,
    maximum_rows: usize,
    kept_drafts: KeptDrafts,
    gif_button: gif_button::GifButton,
    emoji_button_bounds: emoji_button::EmojiButtonBounds,
    is_emoji_picker_open: bool,
    /// Where the composer's card was drawn: the pickers open above its top edge.
    card_bounds: Entity<Option<Bounds<Pixels>>>,
    /// The message spans two lines or more: the buttons sit in the bubble over the bar.
    is_multiline: bool,
    /// The buttons hop between the row and the bubble since this switch.
    line_switch: Option<LineSwitch>,
    /// Where the base row was drawn: the buttons hop from and to it.
    row_bounds: Entity<Option<Bounds<Pixels>>>,
    /// How far the bubble reaches from the composer's end, for the typing line to leave it room.
    bubble_room: f32,
    /// The field took focus from the keyboard (Tab, F6) and no pointer was pressed since: only
    /// then does its ring show, as the web's input modality does (DESIGN.md Â§7.2). Typing in a
    /// clicked field draws no ring.
    _subscriptions: Vec<Subscription>,
}

/// Room above and below the field's text: one line of `type.message` sits centred in a row as
/// tall as the user card (`size.dock.height`), as the web textarea's block padding.
const FIELD_PADDING_BLOCK: f32 =
    (SIZE_DOCK_HEIGHT - TYPE_MESSAGE.font_size * TYPE_MESSAGE.line_height) / 2.0;

impl EventEmitter<ComposerEvent> for Composer {}

/// The sound of an edit that took the field from `previous_length` to `length` bytes.
fn typing_sound(previous_length: usize, length: usize) -> InterfaceSound {
    if length < previous_length {
        InterfaceSound::Delete
    } else {
        InterfaceSound::Type
    }
}

impl Composer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 1));
        let input_focus = input.read(cx).focus_handle(cx);
        let subscriptions = vec![
            // The ring and halo follow the field's focus.
            cx.on_focus_in(&input_focus, window, |_, _, cx| cx.notify()),
            cx.on_blur(&input_focus, window, |_, _, cx| cx.notify()),
            cx.subscribe_in(&input, window, Self::on_input_event),
            // Caret moves (arrows, clicks) change the word the suggestions read.
            cx.observe(&input, |composer, _, cx| composer.refresh_suggestions(cx)),
            // Typing within the last second is written before the app goes: at quit while the
            // window is open (Cmd+Q), or as the composer goes with its closed window, where quit
            // observers come too late. The file is small: one blocking write at teardown.
            cx.on_app_quit(|composer, cx| {
                let write = composer.write_kept_drafts(cx);
                async move {
                    if let Some(write) = write {
                        write.await;
                    }
                }
            }),
            cx.on_release(|composer, cx| {
                if let Some((file, drafts, request)) = composer.kept_drafts_to_write(cx) {
                    file.write(&drafts, request);
                }
            }),
        ];
        Self {
            input,
            text_length: 0,
            drafts: ComposerDrafts::default(),
            editor: MessageEditor::default(),
            edit_session: None,
            reply_target: None,
            channel_label: SharedString::default(),
            mention_candidates: Vec::new(),
            mention_candidate_names: std::collections::HashSet::new(),
            current_user_id: None,
            mentionable_roles: Vec::new(),
            server_emojis: Vec::new(),
            can_mention_everyone: false,
            can_send_messages: true,
            can_attach_files: true,
            blocked_recipient: None,
            is_unblocking: false,
            is_field_focus_pending: false,
            rest: None,
            maximum_attachment_bytes: None,
            video_compressor: video_compression::VideoCompressor::system(),
            suggestions: SuggestionState::default(),
            slash_menu: SlashMenuState::default(),
            suggestions_read_at: None,
            has_tried_sending_too_long: false,
            notice: None,
            announcement: SharedString::default(),
            last_typing_sent_at: None,
            maximum_rows: 1,
            kept_drafts: KeptDrafts {
                file: None,
                is_reading: false,
                written: Vec::new(),
                pending_write: None,
                window: window.window_handle(),
            },
            gif_button: gif_button::GifButton::new(cx),
            emoji_button_bounds: cx.new(|_| None),
            is_emoji_picker_open: false,
            card_bounds: cx.new(|_| None),
            is_multiline: false,
            line_switch: None,
            row_bounds: cx.new(|_| None),
            bubble_room: 0.0,
            _subscriptions: subscriptions,
        }
    }

    // --- Setters the chat pane calls -------------------------------------------------------

    /// Opens `channel_id`'s draft, putting the current one aside; `label` is the field's name and
    /// placeholder ("Message #general"). An edit or reply in progress ends with the switch.
    pub fn set_channel(
        &mut self,
        channel_id: Option<Snowflake>,
        label: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if channel_id != self.drafts.open_channel_id() {
            self.leave_edit_session(window, cx);
            let open_text = self.text(cx);
            if let Some(text) = self.drafts.open(channel_id, open_text) {
                self.set_text(text, window, cx);
            }
            self.reply_target = None;
            self.notice = None;
            self.has_tried_sending_too_long = false;
            self.suggestions.close();
        }
        let placeholder = label.clone();
        self.channel_label = label;
        self.input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
        });
        cx.notify();
    }

    /// Starts or ends a reply; starting one gives the field focus (DESIGN.md Â§5.5).
    pub fn set_reply_target(
        &mut self,
        reply_target: Option<ReplyTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_starting = reply_target.is_some();
        self.reply_target = reply_target;
        if is_starting && self.can_send_messages {
            self.focus(window, cx);
        }
        cx.notify();
    }

    /// Who "@na" suggests in the open channel, and the writer, who is left out.
    pub fn set_mention_candidates(
        &mut self,
        people: Vec<PublicUser>,
        current_user_id: Option<Snowflake>,
        cx: &mut Context<Self>,
    ) {
        self.mention_candidate_names = people
            .iter()
            .map(|person| person.username.to_lowercase())
            .collect();
        self.mention_candidates = people;
        self.current_user_id = current_user_id;
        self.suggestions_read_at = None;
        self.refresh_suggestions(cx);
    }

    /// The roles the writer may mention in the open channel (`roles_writer_may_mention`), and
    /// whether they may mention `@everyone`; "@na" offers them after people.
    pub fn set_role_mentions(
        &mut self,
        mentionable_roles: Vec<ServerRole>,
        can_mention_everyone: bool,
        cx: &mut Context<Self>,
    ) {
        if self.mentionable_roles == mentionable_roles
            && self.can_mention_everyone == can_mention_everyone
        {
            return;
        }
        self.mentionable_roles = mentionable_roles;
        self.can_mention_everyone = can_mention_everyone;
        self.suggestions_read_at = None;
        self.refresh_suggestions(cx);
    }

    /// The open server's emoji (`set_role_mentions`' neighbour): their `:name:` is sent as
    /// markup.
    pub fn set_server_emojis(&mut self, server_emojis: Vec<CustomEmoji>) {
        self.server_emojis = server_emojis;
    }

    /// The text as sent (`editTextAsSent`): a typed or picked `:name:` of the open server's emoji
    /// becomes its markup (ADR-0028), and a role's "@Name" becomes `<@&id>` (ADR-0040), never a
    /// name that is someone's username, so picking a person keeps naming that person.
    fn text_as_sent(&self, text: &str) -> String {
        let text = with_emoji_names_as_markup(text, &self.server_emojis);
        if self.mentionable_roles.is_empty() || !text.contains('@') {
            return text;
        }
        let roles: Vec<&ServerRole> = self.mentionable_roles.iter().collect();
        with_role_names_as_markup(&text, &roles, &self.mention_candidate_names)
    }

    /// "Send messages" and "Attach files" in the open channel; without the first the field is
    /// replaced by the sentence that says so.
    pub fn set_permissions(
        &mut self,
        can_send_messages: bool,
        can_attach_files: bool,
        cx: &mut Context<Self>,
    ) {
        self.can_send_messages = can_send_messages;
        self.can_attach_files = can_attach_files;
        cx.notify();
    }

    /// "Send polls", "Send checklists" and "Manage messages" (ADR-0068) in the open channel: the
    /// "/" menu offers their commands.
    pub fn set_card_permissions(
        &mut self,
        can_create_polls: bool,
        can_create_checklists: bool,
        can_purge_messages: bool,
        cx: &mut Context<Self>,
    ) {
        self.slash_menu.set_card_permissions(
            can_create_polls,
            can_create_checklists,
            can_purge_messages,
        );
        self.suggestions_read_at = None;
        self.refresh_suggestions(cx);
    }

    /// The person whose block locks the open conversation, if any; `set_permissions` says the
    /// reader cannot send there too.
    pub fn set_blocked_recipient(
        &mut self,
        blocked_recipient: Option<BlockedRecipient>,
        cx: &mut Context<Self>,
    ) {
        if self.blocked_recipient != blocked_recipient {
            self.blocked_recipient = blocked_recipient;
            cx.notify();
        }
    }

    /// The instance answered "Unblock": on success the field, back once the conversation unlocks,
    /// takes focus, as on the web.
    pub fn finish_unblocking(&mut self, is_unblocked: bool, cx: &mut Context<Self>) {
        self.is_unblocking = false;
        self.is_field_focus_pending = is_unblocked;
        cx.notify();
    }

    /// Where the drafts are kept across launches (`None`: in memory only). A new file is read
    /// first: its drafts come back where nothing was typed since, the open channel's in its field.
    pub fn keep_drafts_in(&mut self, file: Option<SavedDraftsFile>, cx: &mut Context<Self>) {
        if self.kept_drafts.file == file {
            return;
        }
        self.kept_drafts.file.clone_from(&file);
        self.kept_drafts.is_reading = file.is_some();
        self.kept_drafts.written.clear();
        self.kept_drafts.pending_write = None;
        let Some(file) = file else {
            return;
        };
        let reading = file.clone();
        let read = cx.background_spawn(async move { reading.read() });
        let window = self.kept_drafts.window;
        cx.spawn(async move |composer, cx| {
            let kept = read.await;
            let _ = cx.update_window(window, |_, window, cx| {
                composer.update(cx, |composer, cx| {
                    composer.restore_kept_drafts(&file, kept, window, cx);
                })
            });
        })
        .detach();
    }

    fn restore_kept_drafts(
        &mut self,
        file: &SavedDraftsFile,
        kept: Vec<SavedDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.kept_drafts.file.as_ref() != Some(file) || !self.kept_drafts.is_reading {
            return;
        }
        self.kept_drafts.is_reading = false;
        self.kept_drafts.written.clone_from(&kept);
        let open_text = self.drafts.restore_texts(kept);
        if let Some(text) = open_text
            && self.edit_session.is_none()
            && self.text(cx).is_empty()
        {
            self.set_text(text, window, cx);
        }
        // Something typed while the file was read is written now.
        self.schedule_kept_drafts_write(cx);
        cx.notify();
    }

    /// Writes the drafts once typing pauses.
    fn schedule_kept_drafts_write(&mut self, cx: &mut Context<Self>) {
        if self.kept_drafts.file.is_none() || self.kept_drafts.is_reading {
            return;
        }
        self.kept_drafts.pending_write = Some(cx.spawn(async move |composer, cx| {
            cx.background_executor().timer(DRAFT_WRITE_DELAY).await;
            let write = composer.update(cx, Self::write_kept_drafts).ok().flatten();
            if let Some(write) = write {
                write.await;
            }
        }));
    }

    /// Writes the drafts off the UI thread when they changed; the write, to wait for at quit.
    fn write_kept_drafts(&mut self, cx: &mut Context<Self>) -> Option<Task<()>> {
        let (file, drafts, request) = self.kept_drafts_to_write(cx)?;
        Some(cx.background_spawn(async move { file.write(&drafts, request) }))
    }

    /// The write the drafts need when they changed since the last one, counted as written.
    fn kept_drafts_to_write(
        &mut self,
        cx: &App,
    ) -> Option<(SavedDraftsFile, Vec<SavedDraft>, WriteRequest)> {
        let file = self
            .kept_drafts
            .file
            .clone()
            .filter(|_| !self.kept_drafts.is_reading)?;
        // During an edit the field holds the message; the draft waits aside.
        let open_text = match &self.edit_session {
            Some(session) => session.draft_aside.clone(),
            None => self.text(cx),
        };
        let drafts = self.drafts.texts_to_keep(&open_text);
        if drafts == self.kept_drafts.written {
            return None;
        }
        self.kept_drafts.written.clone_from(&drafts);
        let request = file.next_write();
        Some((file, drafts, request))
    }

    /// Where files upload, and the instance's size limit from `Ready` (checked before upload).
    pub fn set_uploads(
        &mut self,
        rest: Option<RestClient>,
        maximum_attachment_bytes: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        self.rest = rest;
        self.maximum_attachment_bytes = maximum_attachment_bytes;
        cx.notify();
    }

    /// The message being edited in the field.
    #[cfg(test)]
    #[must_use]
    pub fn editing_message_id(&self) -> Option<Snowflake> {
        self.editor.message_id()
    }

    /// Edits `message_id` in the field: the draft waits aside and comes back when the edit ends.
    pub fn start_editing(
        &mut self,
        message_id: Snowflake,
        content: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_send_messages {
            return;
        }
        let text = self.editor.open(message_id, content);
        self.begin_edit_session(Some(content.to_owned()), text, window, cx);
    }

    /// A refused save: the editor reopens with `text` when it is free and the message is still in
    /// the open chat (`can_reopen`); otherwise the text waits for the message's next edit.
    pub fn give_back_refused_edit(
        &mut self,
        message_id: Snowflake,
        text: String,
        can_reopen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Never over a message being written: the text waits for the message's next edit instead.
        let can_reopen = can_reopen && self.edit_session.is_none() && self.text(cx).is_empty();
        if let Some(text) = self.editor.give_back(message_id, text, can_reopen) {
            self.begin_edit_session(None, text, window, cx);
        }
    }

    /// A send the instance refused for good: its text comes back to the field when the field is
    /// empty and still open on `channel_id`, and false leaves it with the caller (the outbox keeps
    /// it as failed), so a message being written is never replaced.
    pub fn give_back_refused_send(
        &mut self,
        channel_id: Snowflake,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_free = self.drafts.open_channel_id() == Some(channel_id)
            && self.edit_session.is_none()
            && self.text(cx).is_empty()
            && self.can_send_messages;
        if is_free {
            self.set_text(text, window, cx);
            self.focus(window, cx);
            cx.notify();
        }
        is_free
    }

    /// A printable key pressed in the message list: the field takes focus and the text, as the
    /// web lets typing anywhere in the chat go to the composer.
    /// Types `text` into the field and focuses it; false where the reader cannot send.
    pub fn type_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.can_send_messages {
            return false;
        }
        self.input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.insert(text.to_owned(), window, cx);
        });
        self.note_typing(cx);
        self.suggestions_read_at = None;
        self.refresh_suggestions(cx);
        cx.notify();
        true
    }

    /// Who locks the open conversation, for the conversation view's tests.
    #[cfg(test)]
    pub(crate) fn locking_recipient(&self) -> Option<&BlockedRecipient> {
        self.blocked_recipient
            .as_ref()
            .filter(|_| !self.can_send_messages)
    }

    /// The field's text, for the conversation view's tests.
    #[cfg(test)]
    pub(crate) fn text_in_field(&self, cx: &App) -> String {
        self.text(cx)
    }

    /// The field's focus, for the shell's `F6`.
    #[must_use]
    pub fn field_focus(&self, cx: &App) -> gpui::FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }

    /// Whether the field is drawn: the reader may send in the open channel.
    #[must_use]
    pub fn has_field(&self) -> bool {
        self.can_send_messages
    }

    /// The files waiting in the tray, for the conversation view's tests.
    #[cfg(test)]
    pub(crate) fn tray_len(&self) -> usize {
        self.drafts.tray().len()
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Files dropped or chosen for the open channel: each uploads at once and waits in the tray.
    pub fn attach_files(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let channel_id = self.drafts.open_channel_id();
        self.attach_files_to(channel_id, paths, window, cx);
    }

    /// Files meant for `channel_id`, the channel open when they were chosen; dropped if another
    /// one is open by the time they arrive, so a file never lands in a channel it was not meant for.
    fn attach_files_to(
        &mut self,
        channel_id: Option<Snowflake>,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_send_messages
            || !self.can_attach_files
            || paths.is_empty()
            || channel_id.is_none()
            || channel_id != self.drafts.open_channel_id()
        {
            return;
        }
        let room = self.drafts.tray_room();
        if paths.len() > room {
            self.notice = Some(ComposerNotice::TooManyAttachments);
        }
        let picked: Vec<PathBuf> = paths.into_iter().take(room).collect();
        // Sizes are read off the UI thread: a network folder can be slow to answer.
        let sizes = cx.background_spawn(async move {
            picked
                .into_iter()
                .filter_map(|path| {
                    let metadata = std::fs::metadata(&path).ok()?;
                    // Only files the person picked, never a folder's contents.
                    metadata.is_file().then_some((path, metadata.len()))
                })
                .collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |composer, cx| {
            let files = sizes.await;
            composer
                .update(cx, |composer, cx| {
                    if composer.drafts.open_channel_id() != channel_id {
                        return;
                    }
                    for (path, size_bytes) in files {
                        composer.add_to_tray(path, size_bytes, cx);
                    }
                })
                .ok();
        })
        .detach();
        cx.notify();
    }

    // --- Text and caret ---------------------------------------------------------------------

    fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// Writes `text` without an input event: no typing notice, suggestions closed. The people it
    /// mentions show as chips, each one editing unit that Backspace takes whole; the text keeps
    /// "@name" as sent.
    fn set_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let end = text.len();
        self.text_length = end;
        let content = mention_chip_content(text, &self.mention_candidates);
        self.input.update(cx, |input, cx| {
            input.set_value(content, window, cx);
            input.set_selected_range(end..end, cx);
        });
        self.suggestions.close();
        self.slash_menu.close();
        self.suggestions_read_at = None;
    }

    fn on_input_event(
        &mut self,
        _: &Entity<TextareaState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                // Only the person's own edits change the text with an event (`set_text` sends none).
                let text_length = self.input.read(cx).value().len();
                play_interface_sound(typing_sound(self.text_length, text_length), cx);
                self.text_length = text_length;
                self.schedule_kept_drafts_write(cx);
                self.note_typing(cx);
                self.suggestions_read_at = None;
                self.refresh_suggestions(cx);
                cx.notify();
            }
            InputEvent::Blur => {
                self.suggestions.close();
                self.slash_menu.close();
                cx.notify();
            }
            InputEvent::PressEnter { .. } | InputEvent::Focus => {}
        }
    }

    fn note_typing(&mut self, cx: &mut Context<Self>) {
        let Some(channel_id) = self.drafts.open_channel_id() else {
            return;
        };
        if self.edit_session.is_some() {
            return;
        }
        let now = Instant::now();
        if is_typing_notice_due(self.last_typing_sent_at, now) {
            self.last_typing_sent_at = Some(now);
            cx.emit(ComposerEvent::Typing { channel_id });
        }
    }

    /// Reads the word before the caret again when the caret or the text moved.
    fn refresh_suggestions(&mut self, cx: &mut Context<Self>) {
        let input = self.input.read(cx);
        let selection = input.selected_range();
        let read_at = (selection.start, selection.end);
        if self.suggestions_read_at == Some(read_at) {
            return;
        }
        self.suggestions_read_at = Some(read_at);
        let caret = (selection.start == selection.end).then_some(selection.end);
        let text = input.value();
        self.suggestions.refresh(
            &text,
            caret,
            MentionSources {
                people: &self.mention_candidates,
                writer_id: self.current_user_id,
                mentionable_roles: &self.mentionable_roles,
                can_mention_everyone: self.can_mention_everyone,
            },
        );
        // One list at a time: ":" and "@" have the word first; editing has no "/" menu.
        let command_caret =
            caret.filter(|_| self.suggestions.query().is_none() && self.edit_session.is_none());
        self.slash_menu.refresh(&text, command_caret, strings(cx));
        cx.notify();
    }

    /// Writes the chosen command's Markdown, or removes the "/query" and opens its dialog.
    fn choose_slash_command(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((edit, command_id)) = self.slash_menu.apply(index, &self.text(cx), strings(cx))
        else {
            return;
        };
        self.set_text(edit.text, window, cx);
        self.input.update(cx, |input, cx| {
            input.set_selected_range(edit.selection_start..edit.selection_end, cx);
            input.focus(window, cx);
        });
        self.schedule_kept_drafts_write(cx);
        if is_dialog_command(command_id) {
            cx.emit(ComposerEvent::OpenCardDialog(command_id));
        }
        cx.notify();
    }

    fn choose_suggestion(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((suggestion, range)) = self.suggestions.choice(index) else {
            return;
        };
        if let Suggestion::Emoji(emoji) = &suggestion {
            crate::emoji_picker::note_emoji_used(self.current_user_id, emoji.emoji, cx);
        }
        let (text, caret) = replace_in_draft(
            &self.text(cx),
            range.start,
            range.end,
            &suggestion.written_text(),
        );
        self.set_text(text, window, cx);
        self.input.update(cx, |input, cx| {
            input.set_selected_range(caret..caret, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    // --- Keys ---------------------------------------------------------------------------------

    fn enter(&mut self, _: &EnterInComposer, window: &mut Window, cx: &mut Context<Self>) {
        if !self.slash_menu.visible().is_empty() {
            self.choose_slash_command(self.slash_menu.active_index(), window, cx);
        } else if !self.suggestions.visible().is_empty() {
            self.choose_suggestion(self.suggestions.active_index(), window, cx);
        } else if self.edit_session.is_some() {
            self.save_edit(window, cx);
        } else {
            self.send(window, cx);
        }
    }

    /// Moves the "/" menu's or the suggestions' highlight with `key` (`"up"` or `"down"`), with a
    /// soft tick when it lands on another row; false when neither list shows.
    fn move_highlight(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let before = (
            self.slash_menu.active_index(),
            self.suggestions.active_index(),
        );
        let has_moved = self.slash_menu.move_active(key) || self.suggestions.move_active(key);
        if has_moved
            && before
                != (
                    self.slash_menu.active_index(),
                    self.suggestions.active_index(),
                )
        {
            play_interface_sound(InterfaceSound::Navigate, cx);
        }
        has_moved
    }

    fn up(&mut self, _: &UpInComposer, _: &mut Window, cx: &mut Context<Self>) {
        if self.move_highlight("up", cx) {
            cx.notify();
        } else if self.edit_session.is_none() && self.text(cx).is_empty() {
            cx.emit(ComposerEvent::EditLast);
        } else {
            cx.propagate();
        }
    }

    fn down(&mut self, _: &DownInComposer, _: &mut Window, cx: &mut Context<Self>) {
        if self.move_highlight("down", cx) {
            cx.notify();
        } else {
            cx.propagate();
        }
    }

    fn tab(&mut self, _: &TabInComposer, window: &mut Window, cx: &mut Context<Self>) {
        if !self.slash_menu.visible().is_empty() {
            self.choose_slash_command(self.slash_menu.active_index(), window, cx);
        } else if self.suggestions.visible().is_empty() {
            window.focus_next(cx);
        } else {
            self.choose_suggestion(self.suggestions.active_index(), window, cx);
        }
    }

    fn escape(&mut self, _: &EscapeInComposer, window: &mut Window, cx: &mut Context<Self>) {
        if !self.slash_menu.visible().is_empty() {
            self.slash_menu.dismiss();
        } else if !self.suggestions.visible().is_empty() {
            self.suggestions.dismiss();
        } else if let Some(message_id) = self.editor.message_id() {
            self.editor.close();
            self.leave_edit_session(window, cx);
            cx.emit(ComposerEvent::Cancel(Cancelled::Editing { message_id }));
        } else if self.reply_target.take().is_some() {
            cx.emit(ComposerEvent::Cancel(Cancelled::Reply));
        } else {
            cx.emit(ComposerEvent::Cancel(Cancelled::Nothing));
        }
        cx.notify();
    }

    // --- Sending and editing --------------------------------------------------------------------

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drafts.is_uploading() {
            self.notice = Some(ComposerNotice::UploadsRunning);
            cx.notify();
            return;
        }
        // Counted as sent: a role's "@Name" goes out as its longer markup.
        let text = self.text_as_sent(&self.text(cx));
        if message_characters_left(&text) < 0 {
            self.has_tried_sending_too_long = true;
            cx.notify();
            return;
        }
        let attachments = self.drafts.uploaded_attachments();
        let trimmed = text.trim();
        let Some(channel_id) = self.drafts.open_channel_id() else {
            return;
        };
        if trimmed.is_empty() && attachments.is_empty() {
            return;
        }
        let message = ComposedMessage {
            channel_id,
            text: trimmed.to_owned(),
            reply_to: self
                .reply_target
                .take()
                .map(|reply_target| reply_target.message_id),
            attachments,
        };
        self.has_tried_sending_too_long = false;
        self.notice = None;
        for preview in self
            .drafts
            .clear_tray()
            .into_iter()
            .filter_map(|item| item.preview)
        {
            let _ = window.drop_image(preview);
        }
        self.set_text(String::new(), window, cx);
        self.schedule_kept_drafts_write(cx);
        play_interface_sound(InterfaceSound::Send, cx);
        cx.emit(ComposerEvent::Send(message));
        cx.notify();
    }

    fn begin_edit_session(
        &mut self,
        original_text: Option<String>,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let draft_aside = match self.edit_session.take() {
            Some(session) => session.draft_aside,
            None => self.text(cx),
        };
        self.edit_session = Some(EditSession {
            draft_aside,
            original_text,
        });
        self.set_text(text, window, cx);
        self.focus(window, cx);
        cx.notify();
    }

    /// Gives the draft back to the field after an edit.
    fn leave_edit_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(session) = self.edit_session.take() {
            self.editor.close();
            self.set_text(session.draft_aside, window, cx);
        }
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Compared as sent: `:party:` typed over `<:party:500>` is no change.
        let text = self.text_as_sent(&self.text(cx));
        let is_unchanged = self
            .edit_session
            .as_ref()
            .and_then(|session| session.original_text.as_deref())
            .is_some_and(|original_text| original_text.trim() == text.trim());
        let is_too_long = message_characters_left(&text) < 0;
        let Some((message_id, text)) = self.editor.take_text_to_save(text, is_too_long) else {
            cx.notify();
            return;
        };
        self.leave_edit_session(window, cx);
        cx.emit(if is_unchanged {
            ComposerEvent::Cancel(Cancelled::Editing { message_id })
        } else {
            ComposerEvent::Edit {
                message_id,
                text: text.trim().to_owned(),
            }
        });
        cx.notify();
    }

    // --- Attachments ------------------------------------------------------------------------------

    fn open_file_picker(&self, window: &mut Window, cx: &mut Context<Self>) {
        // The picker is not modal on macOS: the person may switch channels while it is open.
        let channel_id = self.drafts.open_channel_id();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |composer, cx| match picked.await {
            Ok(Ok(Some(paths))) => {
                composer
                    .update_in(cx, |composer, window, cx| {
                        composer.attach_files_to(channel_id, paths, window, cx);
                        composer.focus(window, cx);
                    })
                    .ok();
            }
            Ok(Ok(None)) | Err(_) => {}
            Ok(Err(error)) => tracing::warn!(%error, "the file picker failed"),
        })
        .detach();
    }

    fn add_to_tray(&mut self, path: PathBuf, size_bytes: u64, cx: &mut Context<Self>) {
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Checked again here: two drops close together both saw the room left before either landed.
        if self.drafts.tray_room() == 0 {
            self.notice = Some(ComposerNotice::TooManyAttachments);
            return;
        }
        let compressor = self
            .video_compressor
            .clone()
            .filter(|_| mellow_media::is_compressible_video_file_name(&file_name));
        let Some(key) = self.drafts.attach(path, file_name, size_bytes) else {
            return;
        };
        play_interface_sound(InterfaceSound::Attach, cx);
        match compressor {
            Some(compressor) => self.start_compression(key, &compressor, cx),
            None => self.start_upload(key, cx),
        }
        cx.notify();
    }

    /// Reads the file (never more than the limit), previews it and uploads it; Retry comes here
    /// too, so a file refused for its size is refused again without being read.
    fn start_upload(&mut self, key: u64, cx: &mut Context<Self>) {
        let maximum_bytes = self
            .maximum_attachment_bytes
            .unwrap_or(UNSTATED_MAXIMUM_ATTACHMENT_BYTES);
        let Some(item) = self.drafts.tray_item_mut(key) else {
            return;
        };
        if item.size_bytes > maximum_bytes {
            self.fail_upload(key, &ClientError::FileTooLarge, cx);
            return;
        }
        let wants_preview = item.preview.is_none();
        let (path, file_name, channel_id) =
            (item.path.clone(), item.file_name.clone(), item.channel_id);
        let compressed_bytes = item.compressed_bytes.clone();
        let Some(rest) = self.rest.clone() else {
            self.fail_upload(key, &ClientError::NotSignedIn, cx);
            return;
        };
        let task = cx.spawn(async move |composer, cx| {
            let read = cx
                .background_spawn(async move {
                    // A compressed video uploads in its file's place (ADR-0046).
                    let bytes = match compressed_bytes {
                        Some(compressed) => Some(Vec::clone(&compressed)),
                        None => read_file_within(&path, maximum_bytes)?,
                    };
                    let preview = bytes
                        .as_deref()
                        .filter(|_| wants_preview)
                        .and_then(tray::decode_preview);
                    Ok::<_, std::io::Error>((bytes, preview))
                })
                .await;
            let answer = match read {
                Ok((Some(bytes), preview)) => {
                    let upload = composer.update(cx, |composer, cx| {
                        if let Some(item) = composer.drafts.tray_item_mut(key) {
                            item.preview = item.preview.take().or(preview);
                            cx.notify();
                        }
                        spawn_on_network_runtime(cx, async move {
                            rest.upload_attachment(channel_id, &file_name, bytes).await
                        })
                    });
                    match upload {
                        Ok(upload) => upload.await.unwrap_or(Err(ClientError::UnexpectedResponse(
                            "the upload task stopped".to_owned(),
                        ))),
                        // The composer is gone: nothing to show.
                        Err(_) => return,
                    }
                }
                // The file grew past the limit after its size was read.
                Ok((None, _)) => Err(ClientError::FileTooLarge),
                Err(error) => {
                    tracing::warn!(%error, "cannot read a file picked for upload");
                    Err(ClientError::UnexpectedResponse(
                        "unreadable file".to_owned(),
                    ))
                }
            };
            composer
                .update(cx, |composer, cx| composer.finish_upload(key, answer, cx))
                .ok();
        });
        if let Some(item) = self.drafts.tray_item_mut(key) {
            item.upload = Some(task);
        }
    }

    fn finish_upload(
        &mut self,
        key: u64,
        answer: Result<Attachment, ClientError>,
        cx: &mut Context<Self>,
    ) {
        match answer {
            Ok(attachment) => {
                let Some(item) = self.drafts.tray_item_mut(key) else {
                    return;
                };
                let sentence = strings(cx).chat().uploaded(&item.file_name);
                item.status = TrayItemStatus::Uploaded(attachment);
                item.upload = None;
                self.announce_upload(key, sentence);
            }
            Err(error) => self.fail_upload(key, &error, cx),
        }
        cx.notify();
    }

    fn fail_upload(&mut self, key: u64, error: &ClientError, cx: &mut Context<Self>) {
        let catalogue = strings(cx);
        let host = self
            .rest
            .as_ref()
            .map(|rest| rest.instance().host().to_owned())
            .unwrap_or_default();
        let Some(item) = self.drafts.tray_item_mut(key) else {
            return;
        };
        let sentence =
            upload_error_sentence(error, &item.file_name, item.size_bytes, &host, catalogue);
        item.status = TrayItemStatus::Failed(sentence.clone());
        item.upload = None;
        self.announce_upload(key, sentence);
    }

    /// Only for files still in the open channel's tray: other channels' stay quiet.
    fn announce_upload(&mut self, key: u64, sentence: String) {
        if self.drafts.is_in_open_tray(key) {
            self.announcement = sentence.into();
        }
    }

    fn retry_upload(&mut self, key: u64, cx: &mut Context<Self>) {
        if self.drafts.restart_upload(key).is_some() {
            self.start_upload(key, cx);
            cx.notify();
        }
    }

    fn remove_tray_item(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(preview) = self
            .drafts
            .remove_tray_item(key)
            .and_then(|item| item.preview)
        {
            // Only fails for a window without an atlas, which holds nothing to free.
            let _ = window.drop_image(preview);
        }
        // The Remove button is gone with its item.
        self.focus(window, cx);
        cx.notify();
    }

    /// Copied files or a copied picture (a screenshot) pasted into the field attach, as the web
    /// client's pasted files; anything else is pasted as text.
    fn paste_files(
        &mut self,
        item: &gpui::ClipboardItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.can_attach_files {
            return false;
        }
        let image = match paste_action(item.entries()) {
            PasteAction::Text => return false,
            PasteAction::Files(paths) => {
                self.attach_files(paths, window, cx);
                return true;
            }
            PasteAction::Picture(image) => image,
        };
        let channel_id = self.drafts.open_channel_id();
        // Encoding a large screenshot and writing it stays off the UI thread.
        let written = cx.background_spawn(async move { pasted_picture::write_to_file(&image) });
        cx.spawn_in(window, async move |composer, cx| {
            let path = match written.await {
                Ok(path) => path,
                Err(problem) => {
                    tracing::warn!("a pasted picture could not be attached: {problem}");
                    return;
                }
            };
            composer
                .update_in(cx, |composer, window, cx| {
                    composer.attach_files_to(channel_id, vec![path], window, cx);
                })
                .ok();
        })
        .detach();
        true
    }

    /// Where a picker opened from the button at `button` is anchored: the button's columns, from
    /// the composer's top edge down, so the picker opens above the composer (its own gap away)
    /// and never over it (DESIGN.md Â§5.5). The button alone until the composer is drawn.
    pub(crate) fn picker_anchor(&self, button: Bounds<Pixels>, cx: &App) -> Bounds<Pixels> {
        picker_anchor_on_composer_edge(button, *self.card_bounds.read(cx))
    }

    /// As many rows as fit in half the window (DESIGN.md, desktop: "up to half the smallest
    /// window"), then the field scrolls.
    fn follow_window_height(&mut self, window: &Window, cx: &mut Context<Self>) {
        let rem_size = window.rem_size();
        let line_height =
            length(TYPE_MESSAGE.font_size * TYPE_MESSAGE.line_height).to_pixels(rem_size);
        let room = window.viewport_size().height / 2.0
            - length(2.0 * FIELD_PADDING_BLOCK).to_pixels(rem_size);
        let rows = (room / line_height).floor().max(1.0);
        // A window height in rows is a small positive number.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let rows = rows as usize;
        if rows != self.maximum_rows {
            self.maximum_rows = rows;
            self.input
                .update(cx, |input, cx| input.set_auto_grow(1, rows, cx));
        }
    }
}

/// `button` stretched up to the composer's top edge.
fn picker_anchor_on_composer_edge(
    button: Bounds<Pixels>,
    composer_box: Option<Bounds<Pixels>>,
) -> Bounds<Pixels> {
    let Some(composer_box) = composer_box else {
        return button;
    };
    let top = composer_box.top().min(button.top());
    Bounds::from_corners(gpui::point(button.left(), top), button.bottom_right())
}

/// The file's bytes, or `None` when it holds more than `maximum_bytes`: reads at most one byte
/// past the limit, even from a file that grew since its size was read.
/// What a paste into the field does.
#[derive(Debug, PartialEq)]
enum PasteAction {
    /// Left to the field, which pastes the text.
    Text,
    Files(Vec<PathBuf>),
    Picture(gpui::Image),
}

/// Copied files attach. A copied picture attaches only when the clipboard holds no text
/// (spreadsheets put copied cells there as text and as a picture of them) and its format can be
/// attached; otherwise the field pastes the text, so a paste is never swallowed.
fn paste_action(entries: &[ClipboardEntry]) -> PasteAction {
    let paths: Vec<PathBuf> = entries
        .iter()
        .filter_map(|entry| match entry {
            ClipboardEntry::ExternalPaths(paths) => Some(paths.paths().to_vec()),
            ClipboardEntry::String(_) | ClipboardEntry::Image(_) => None,
        })
        .flatten()
        .collect();
    if !paths.is_empty() {
        return PasteAction::Files(paths);
    }
    let has_text = entries.iter().any(|entry| match entry {
        ClipboardEntry::String(text) => !text.text().trim().is_empty(),
        ClipboardEntry::Image(_) | ClipboardEntry::ExternalPaths(_) => false,
    });
    if has_text {
        return PasteAction::Text;
    }
    entries
        .iter()
        .find_map(|entry| match entry {
            ClipboardEntry::Image(image) if pasted_picture::is_attachable(image.format) => {
                Some(PasteAction::Picture(image.clone()))
            }
            ClipboardEntry::String(_)
            | ClipboardEntry::Image(_)
            | ClipboardEntry::ExternalPaths(_) => None,
        })
        .unwrap_or(PasteAction::Text)
}

pub(crate) fn read_file_within(
    path: &Path,
    maximum_bytes: u64,
) -> std::io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(maximum_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    let is_within = u64::try_from(bytes.len()).is_ok_and(|length| length <= maximum_bytes);
    Ok(is_within.then_some(bytes))
}

/// Why a file did not upload, naming it (DESIGN.md Â§8): the size and the instance for a file too
/// large, otherwise the instance's reason, never its own text.
fn upload_error_sentence(
    error: &ClientError,
    file_name: &str,
    size_bytes: u64,
    instance_host: &str,
    catalogue: Strings,
) -> String {
    if matches!(error, ClientError::FileTooLarge) {
        return catalogue.chat().file_too_large(
            file_name,
            &written_file_size(size_bytes, catalogue),
            instance_host,
        );
    }
    let reasons = catalogue.errors().reasons();
    let reason = match error {
        ClientError::Network(_) | ClientError::TransferStalled => reasons.network(),
        ClientError::Api { code, .. } => match code {
            ApiErrorCode::ValidationFailed => reasons.validation_failed(),
            ApiErrorCode::RateLimited => reasons.rate_limited(),
            ApiErrorCode::ServerBusy => reasons.server_busy(),
            ApiErrorCode::MissingPermissions => reasons.missing_permissions(),
            ApiErrorCode::NotFound => reasons.not_found(),
            ApiErrorCode::LimitReached => reasons.limit_reached(),
            ApiErrorCode::Conflict => reasons.conflict(),
            _ => catalogue.errors().unknown_reason(),
        },
        _ => catalogue.errors().unknown_reason(),
    };
    catalogue
        .errors()
        .with_reason(&catalogue.chat().upload_failed(file_name), reason)
}

/// "48 MB", Â« 48 Mo Â», as the web's `humanFileSize`.
fn written_file_size(bytes: u64, catalogue: Strings) -> String {
    let locale = match catalogue.language() {
        Language::English => Locale::English,
        Language::French => Locale::French,
    };
    match human_file_size(locale, bytes) {
        FileSize::Bytes(bytes) => catalogue
            .file_size()
            .bytes(i64::try_from(bytes).unwrap_or(i64::MAX)),
        FileSize::InUnit { value, unit } => catalogue.file_size().in_unit(
            &value,
            match unit {
                FileSizeUnit::Kilobytes => KbOrMbOrGb::Kb,
                FileSizeUnit::Megabytes => KbOrMbOrGb::Mb,
                FileSizeUnit::Gigabytes => KbOrMbOrGb::Gb,
            },
        ),
    }
}

impl Composer {
    /// The "/" menu above the field while a "/query" names commands.
    fn render_slash_menu(
        &self,
        entity: Entity<Self>,
        list_lift: f32,
        cx: &App,
    ) -> Option<impl IntoElement + use<>> {
        let commands = self.slash_menu.visible().to_vec();
        if !self.can_send_messages || commands.is_empty() {
            return None;
        }
        let chat = strings(cx).chat();
        let query = self
            .slash_menu
            .query()
            .map(|query| query.query.clone())
            .unwrap_or_default();
        let count = i64::try_from(commands.len()).unwrap_or(i64::MAX);
        let hover = entity.clone();
        Some(deferred(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(relative(1.0))
                .pb(length(list_lift))
                .child(SlashMenuList {
                    title: chat.slash_command_suggestions_title(&query).into(),
                    count_sentence: chat.slash_command_suggestions_count(count).into(),
                    commands,
                    active_index: self.slash_menu.active_index(),
                    scroll: self.slash_menu.scroll_handle().clone(),
                    on_choose: Arc::new(move |index, window, cx| {
                        entity.update(cx, |composer, cx| {
                            composer.choose_slash_command(index, window, cx);
                        });
                    }),
                    on_hover: Arc::new(move |index, _, cx| {
                        hover.update(cx, |composer, cx| {
                            if composer.slash_menu.active_index() != index {
                                composer.slash_menu.hover(index);
                                play_interface_sound(InterfaceSound::Navigate, cx);
                                cx.notify();
                            }
                        });
                    }),
                }),
        ))
    }
}

/// The base row is as tall as the user card. Its round buttons, lip included, sit centred on it
/// with this inset above and below, which is also the row's inset at its ends: one line of text is
/// centred with them, and with more lines they stay on the first one, as Discord's do (owner,
/// 2026-12-08).
const ROUND_BUTTON_INSET: f32 =
    (SIZE_DOCK_HEIGHT - COMPONENT_COMPOSER_BUTTON_SIZE - COMPONENT_BUTTON_LIP_HEIGHT) / 2.0;

/// The slot of a round button on the base row: its face, then its lip, inside the inset.
fn round_button_slot() -> gpui::Div {
    div()
        .flex_none()
        .mt(length(ROUND_BUTTON_INSET))
        .mb(length(ROUND_BUTTON_INSET + COMPONENT_BUTTON_LIP_HEIGHT))
}

/// The toolbar's quiet buttons (variant A, owner's choice of 2026-12-08): the icon alone in `ink`,
/// on an apricot wash under the pointer or while the picker it opens is open.
pub(super) fn toolbar_colours(ink: u32, is_open: bool, cx: &App) -> IconButtonColours {
    let tokens = theme(cx);
    let wash = color(tokens.component_composer_toolbar_wash);
    let active = color(tokens.component_composer_toolbar_icon_active);
    IconButtonColours {
        fill: if is_open {
            wash
        } else {
            gpui::Hsla::transparent_black()
        },
        fill_hover: wash,
        icon: if is_open { active } else { color(ink) },
        icon_hover: active,
    }
}

/// A switch between one line and more, and when it began: the bubble grows or shrinks and the
/// buttons hop, one after the other.
#[derive(Debug, Clone, Copy)]
struct LineSwitch {
    started_at: Instant,
    is_going_up: bool,
}

/// The switch in progress and how long ago it began, in milliseconds.
type SwitchClock = Option<(LineSwitch, f32)>;

/// Which of `tools` leaves `order`-th: up to the bubble the one nearest its end goes first, home
/// the first one does.
fn hop_order(tool: Tool, tools: &[Tool], is_going_up: bool) -> usize {
    let index = tools.iter().position(|&other| other == tool).unwrap_or(0);
    if is_going_up {
        tools.len().saturating_sub(index + 1)
    } else {
        index
    }
}

/// How much of `tool` shows in its new place: nothing until it lands, a short fade under reduced
/// motion.
fn tool_opacity(tool: Tool, tools: &[Tool], clock: SwitchClock, is_reduced_motion: bool) -> f32 {
    let Some((switch, elapsed)) = clock else {
        return 1.0;
    };
    if is_reduced_motion {
        return (elapsed / bubble::reduced_hop_milliseconds()).clamp(0.0, 1.0);
    }
    let lands_at = bubble::hop_start_milliseconds(hop_order(tool, tools, switch.is_going_up))
        + bubble::hop_duration_milliseconds();
    if elapsed >= lands_at { 1.0 } else { 0.0 }
}

/// A toolbar button's place in the bubble.
fn toolbar_place(tool: Tool, tools: &[Tool]) -> gpui::Div {
    div()
        .absolute()
        .top(length(bubble::TOOLBAR_TOP))
        .right(length(bubble::toolbar_right(tool, tools)))
}

/// The message's width on one line as the field shows it, in token pixels: each mention as its
/// chip (face, the shown name in bold, the chip's insets), never as the `@name` typed.
fn single_line_message_width(text: &str, people: &[PublicUser], window: &Window) -> f32 {
    let chips = composer_mention_chips(text, &mentionable_people(people));
    if chips.is_empty() {
        return single_line_text_width(text, FONT_WEIGHT_REGULAR_OF_MESSAGE, window);
    }
    let em = TYPE_MESSAGE.font_size;
    let chip_frame = em
        * (COMPONENT_MENTION_CHIP_FACE_INSET_SHARE
            + COMPONENT_MENTION_CHIP_FACE_SHARE
            + COMPONENT_MENTION_CHIP_FACE_GAP_SHARE
            + COMPONENT_MENTION_CHIP_PADDING_END_SHARE);
    let mut plain = String::with_capacity(text.len());
    let mut chips_width = 0.0;
    let mut cursor = 0;
    for (range, person) in chips {
        plain.push_str(text.get(cursor..range.start).unwrap_or_default());
        cursor = range.end;
        chips_width +=
            chip_frame + single_line_text_width(display_name(&person), FONT_WEIGHT_BOLD, window);
    }
    plain.push_str(text.get(cursor..).unwrap_or_default());
    single_line_text_width(&plain, FONT_WEIGHT_REGULAR_OF_MESSAGE, window) + chips_width
}

/// `type.message`'s own weight.
const FONT_WEIGHT_REGULAR_OF_MESSAGE: u16 = TYPE_MESSAGE.font_weight;

/// The text's width on one line in `type.message` at `weight`, in token pixels.
fn single_line_text_width(text: &str, weight: u16, window: &Window) -> f32 {
    let scale = token_pixel_scale(window);
    let family = TYPE_MESSAGE
        .font_family
        .first()
        .copied()
        .unwrap_or_default();
    let run = gpui::TextRun {
        len: text.len(),
        font: gpui::Font {
            weight: gpui::FontWeight(f32::from(weight)),
            ..gpui::font(family)
        },
        color: gpui::Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(
        SharedString::from(text.to_owned()),
        px(TYPE_MESSAGE.font_size * scale),
        &[run],
        None,
    );
    f32::from(line.width) / scale
}

impl Composer {
    /// The buttons on the row or in the bubble, in toolbar order.
    fn tools(&self, is_editing: bool, has_something_to_send: bool) -> Vec<Tool> {
        if !self.can_send_messages {
            return Vec::new();
        }
        let mut tools = Vec::with_capacity(4);
        if self.can_attach_files {
            tools.push(Tool::Attach);
        }
        if self.shows_gif_button(is_editing) {
            tools.push(Tool::Gif);
        }
        tools.push(Tool::Emoji);
        if has_something_to_send {
            tools.push(Tool::Send);
        }
        tools
    }

    /// How far the bubble reaches from the composer's end, in token pixels (0 without it): the
    /// typing line ends before it.
    #[must_use]
    pub fn bubble_room(&self) -> f32 {
        self.bubble_room
    }

    /// Follows the message from one line to more and back. The text's width on one line is
    /// weighed against the field's with the buttons on the row, never read from the field's own
    /// wrapping: with the bubble out the field is wider, and it would flip back and forth at the
    /// edge. The card's width is last frame's, so the switch comes a frame after the change.
    fn follow_line_count(
        &mut self,
        text: &str,
        tools: &[Tool],
        now: Instant,
        window: &Window,
        cx: &App,
    ) {
        let is_multiline = !tools.is_empty()
            && !text.is_empty()
            && self.card_bounds.read(cx).is_some_and(|card| {
                let width = f32::from(card.size.width) / token_pixel_scale(window);
                let buttons: f32 = tools.iter().map(|_| bubble::TOOL_STEP).sum();
                // The field's own padding, `space.2xs` each side (its extra-small size).
                let single_line_width =
                    width - 2.0 * ROUND_BUTTON_INSET - buttons - 2.0 * SPACE_2XS;
                text.contains('\n')
                    || !bubble::fits_on_one_line(
                        text,
                        single_line_message_width(text, &self.mention_candidates, window),
                        single_line_width,
                    )
            });
        if is_multiline == self.is_multiline {
            return;
        }
        self.is_multiline = is_multiline;
        // Without buttons (a channel turned read-only) there is nothing to move.
        self.line_switch = (!tools.is_empty()).then_some(LineSwitch {
            started_at: now,
            is_going_up: is_multiline,
        });
    }

    /// The send button, popping in on the icon spring once there is something to send (owner's
    /// mockup, 2026-12-07): GPUI cannot scale an element, so on the row its slot's width and
    /// opacity spring from nothing; in the bubble (`toolbar_right`) only its opacity does. Enter
    /// still sends; editing saves with Enter alone.
    fn render_send_button(
        has_something_to_send: bool,
        toolbar_right: Option<f32>,
        opacity: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown = spring(
            gpui::ElementId::Name("composer-send-presence".into()),
            if has_something_to_send { 1.0_f32 } else { 0.0 },
            Spring::new(animation_duration(
                COMPONENT_ICON_BUTTON_ICON_SPRING_RESPONSE,
                cx,
            ))
            .with_damping(COMPONENT_ICON_BUTTON_ICON_SPRING_DAMPING),
            window,
            cx,
        )
        .max(0.0);
        if shown < 0.01 {
            return None;
        }
        let send = cx.entity().downgrade();
        let button = Button::new("composer-send", strings(cx).chat().send_message())
            .icon_only(IconName::PaperPlaneRight, COMPONENT_COMPOSER_ICON_SIZE)
            .variant(ButtonVariant::Primary)
            .on_click(move |window, cx| {
                let _ = send.update(cx, |composer, cx| {
                    composer.send(window, cx);
                    composer.focus(window, cx);
                });
            });
        if let Some(right) = toolbar_right {
            return Some(
                div()
                    .absolute()
                    .top(length(bubble::TOOLBAR_TOP))
                    .right(length(right))
                    .opacity(shown.min(1.0) * opacity)
                    .child(button)
                    .into_any_element(),
            );
        }
        let is_settled = (shown - 1.0).abs() < 0.001;
        // The row's gap is inside the slot, so nothing jumps as it opens.
        Some(
            div()
                .flex_none()
                .ml(-length(SPACE_2XS))
                .pl(length(SPACE_2XS))
                .w(length((COMPONENT_COMPOSER_BUTTON_SIZE + SPACE_2XS) * shown))
                .opacity(shown.min(1.0) * opacity)
                // Clipped only while it opens or closes: at rest its focus ring shows whole.
                .when(!is_settled, gpui::Styled::overflow_hidden)
                .child(round_button_slot().child(button))
                .into_any_element(),
        )
    }

    /// The buttons in flight while they hop between the row and the bubble, drawn over the bar
    /// (GPUI cannot scale an element: each is a disc whose size squashes and stretches). The
    /// disc fades into the toolbar's quiet look on the way up and back on the way home; the send
    /// button keeps it.
    fn render_hops(
        &self,
        tools: &[Tool],
        clock: SwitchClock,
        window: &Window,
        cx: &App,
    ) -> Vec<AnyElement> {
        let (Some((switch, elapsed)), Some(card), Some(row)) =
            (clock, *self.card_bounds.read(cx), *self.row_bounds.read(cx))
        else {
            return Vec::new();
        };
        if cx.reduce_motion() {
            return Vec::new();
        }
        let tokens = theme(cx);
        let scale = token_pixel_scale(window);
        let width = f32::from(card.size.width) / scale;
        let row_top = f32::from(row.top() - card.top()) / scale;
        let easing = bubble::hop_easing();
        let duration = bubble::hop_duration_milliseconds();
        let is_going_up = switch.is_going_up;
        tools
            .iter()
            .filter_map(|&tool| {
                let start = bubble::hop_start_milliseconds(hop_order(tool, tools, is_going_up));
                let progress = (elapsed - start) / duration;
                if progress >= 1.0 {
                    return None;
                }
                let progress = progress.max(0.0);
                let on_row = bubble::row_place(tool, tools, width, row_top, ROUND_BUTTON_INSET);
                let in_bubble = bubble::bubble_place(tool, tools, width);
                let (from, to) = if is_going_up {
                    (on_row, in_bubble)
                } else {
                    (in_bubble, on_row)
                };
                let pose = bubble::hop_pose(
                    from,
                    to,
                    bubble::hop_lift(is_going_up),
                    easing.sample(progress),
                );
                let is_open = match tool {
                    Tool::Gif => self.is_gif_picker_open(),
                    Tool::Emoji => self.is_emoji_picker_open,
                    Tool::Attach | Tool::Send => false,
                };
                let shown = if tool == Tool::Send {
                    1.0
                } else {
                    bubble::disc_share(progress, is_going_up)
                };
                Some(hop_disc(tool, pose, shown, is_open, tokens))
            })
            .collect()
    }
}

/// A button in flight: its disc `shown` (0 for the toolbar's quiet look), squashed or stretched
/// about its centre as `pose` says.
fn hop_disc(
    tool: Tool,
    pose: bubble::HopPose,
    shown: f32,
    is_open: bool,
    tokens: &ThemeTokens,
) -> AnyElement {
    let is_primary = matches!(tool, Tool::Attach | Tool::Send) || is_open;
    let (disc, disc_ink, disc_lip) = if is_primary {
        (
            tokens.component_button_primary_background,
            tokens.component_button_primary_text,
            tokens.component_button_primary_lip,
        )
    } else {
        (
            tokens.component_button_secondary_background,
            tokens.component_button_secondary_text,
            tokens.component_button_secondary_lip,
        )
    };
    let quiet_ink = match tool {
        Tool::Attach => tokens.component_composer_toolbar_icon_attach,
        _ if is_open => tokens.component_composer_toolbar_icon_active,
        _ => tokens.component_composer_toolbar_icon,
    };
    let ink = color(quiet_ink).blend(color(disc_ink).opacity(shown));
    let icon_name = match tool {
        Tool::Attach => IconName::Plus,
        Tool::Gif => IconName::Gif,
        Tool::Emoji => IconName::Smiley,
        Tool::Send => IconName::PaperPlaneRight,
    };
    let (disc_width, disc_height) = (
        COMPONENT_COMPOSER_BUTTON_SIZE * pose.scale_x,
        COMPONENT_COMPOSER_BUTTON_SIZE * pose.scale_y,
    );
    div()
        .absolute()
        .left(length(
            pose.x + (COMPONENT_COMPOSER_BUTTON_SIZE - disc_width) / 2.0,
        ))
        .top(length(
            pose.y + (COMPONENT_COMPOSER_BUTTON_SIZE - disc_height) / 2.0,
        ))
        .w(length(disc_width))
        .h(length(disc_height))
        .rounded_full()
        .bg(color(disc).opacity(shown))
        .shadow(vec![lip(
            color(disc_lip).opacity(shown),
            COMPONENT_BUTTON_LIP_HEIGHT,
        )])
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, COMPONENT_COMPOSER_ICON_SIZE, ink))
        .into_any_element()
}

/// The dotted rule after the attach button in the bubble's toolbar, `shown` as the bubble grows.
fn toolbar_rule(tools: &[Tool], shown: f32, cx: &App) -> Option<impl IntoElement + use<>> {
    if !tools.contains(&Tool::Attach) || tools.len() < 2 {
        return None;
    }
    let dot = color(theme(cx).component_composer_toolbar_separator_dot).opacity(shown);
    Some(
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let scale = token_pixel_scale(window);
                let diameter = COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_WIDTH * scale;
                let height = f32::from(bounds.size.height);
                let mut y = 0.0;
                while y + diameter <= height + 0.5 {
                    window.paint_quad(
                        fill(
                            Bounds::new(
                                bounds.origin + point(px(0.0), px(y)),
                                size(px(diameter), px(diameter)),
                            ),
                            dot,
                        )
                        .corner_radii(px(diameter / 2.0)),
                    );
                    y += COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_SPACING * scale;
                }
            },
        )
        .absolute()
        .top(length(
            bubble::TOOLBAR_TOP
                + (COMPONENT_COMPOSER_BUTTON_SIZE - COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_HEIGHT)
                    / 2.0,
        ))
        .right(length(
            bubble::toolbar_right(Tool::Attach, tools) - bubble::RULE_ROOM
                + COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_MARGIN,
        ))
        .w(length(COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_WIDTH))
        .h(length(COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_HEIGHT)),
    )
}

impl Render for Composer {
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The people whose chips show in the field, for their faces.
        let chip_people: Vec<PublicUser> = self
            .input
            .read(cx)
            .tokens()
            .iter()
            .filter_map(|span| {
                self.mention_candidates
                    .iter()
                    .find(|person| person.id.to_string() == span.token().id().as_ref())
                    .cloned()
            })
            .collect();
        self.follow_window_height(window, cx);
        if self.is_field_focus_pending && self.can_send_messages {
            self.is_field_focus_pending = false;
            self.focus(window, cx);
        }
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let chat = catalogue.chat();
        let entity = cx.entity();
        let text = self.input.read(cx).value();
        let characters_left = message_characters_left(&self.text_as_sent(&text));
        let is_too_long = characters_left < 0;
        let is_editing = self.edit_session.is_some();
        let has_tried_too_long = if is_editing {
            self.editor.has_tried_saving_too_long()
        } else {
            self.has_tried_sending_too_long
        };
        let is_counter_shown = characters_left <= MESSAGE_LENGTH_COUNTER_THRESHOLD;
        let input_focus = self.input.read(cx).focus_handle(cx);
        // The apricot ring and halo while the field has focus (owner's mockup, 2026-12-07).
        let is_ring_shown = input_focus.is_focused(window);

        // One line keeps the buttons on the row; from two, they hop into the bubble (DESIGN.md
        // Â§5.5, owner's mockup of 2026-12-08).
        let has_something_to_send = self.can_send_messages
            && !is_editing
            && (!text.trim().is_empty() || !self.drafts.tray().is_empty());
        let tools = self.tools(is_editing, has_something_to_send);
        let now = cx.background_executor().now();
        self.follow_line_count(&text, &tools, now, window, cx);
        let is_multiline = self.is_multiline;
        let is_reduced_motion = cx.reduce_motion();
        let clock: SwitchClock = self.line_switch.map(|switch| {
            let elapsed = now.saturating_duration_since(switch.started_at);
            (switch, elapsed.as_secs_f32() * 1000.0)
        });
        if let Some((_, elapsed)) = clock {
            if elapsed < bubble::switch_milliseconds(tools.len(), is_reduced_motion) {
                window.request_animation_frame();
            } else {
                self.line_switch = None;
            }
        }
        let bubble_target = if is_multiline { 1.0_f32 } else { 0.0 };
        let bubble_progress = if is_reduced_motion {
            // No bounce: a short straight change, as the buttons' fade.
            clock.map_or(bubble_target, |(switch, elapsed)| {
                let grown = (elapsed / bubble::reduced_hop_milliseconds()).clamp(0.0, 1.0);
                if switch.is_going_up {
                    grown
                } else {
                    1.0 - grown
                }
            })
        } else {
            spring(
                gpui::ElementId::Name("composer-bubble".into()),
                bubble_target,
                Spring::new(delay(COMPONENT_COMPOSER_BUBBLE_SPRING_RESPONSE))
                    .with_damping(COMPONENT_COMPOSER_BUBBLE_SPRING_DAMPING),
                window,
                cx,
            )
        };
        let grown = bubble_progress.clamp(0.0, 1.0);
        let bar_radius = bubble::bar_radius_at_progress(bubble_progress);
        self.bubble_room = self
            .card_bounds
            .read(cx)
            .and_then(|card| {
                let width = f32::from(card.size.width) / token_pixel_scale(window);
                let size = bubble::bubble_size(&tools, width)?;
                let shape = bubble::bubble_at_progress(size, bubble_progress)?;
                Some(COMPONENT_COMPOSER_MARGIN_INLINE + width - shape.start + SPACE_XS)
            })
            .unwrap_or(0.0);
        // The lists open above the bubble, never over it.
        let list_lift = COMPONENT_COMPOSER_TYPING_HEIGHT.max(bubble::BUBBLE_RISE * bubble_progress);
        let opacity_of = |tool: Tool| tool_opacity(tool, &tools, clock, is_reduced_motion);

        // The field's name, then what describes it: the reply and the characters left.
        let mut field_label = self.channel_label.to_string();
        if let Some(reply_target) = &self.reply_target {
            field_label = format!(
                "{field_label}, {}",
                chat.reply_hint(&reply_target.author_name)
            );
        }
        if is_counter_shown {
            field_label = format!(
                "{field_label}, {}",
                chat.message_characters_left(characters_left)
            );
        }

        let errors: Vec<SharedString> = self
            .notice
            .map(|notice| match notice {
                ComposerNotice::TooManyAttachments => chat.too_many_attachments(
                    i64::try_from(MAXIMUM_ATTACHMENTS_PER_MESSAGE).unwrap_or(i64::MAX),
                ),
                ComposerNotice::UploadsRunning => chat.uploads_running().to_owned(),
            })
            .into_iter()
            .chain((is_too_long && has_tried_too_long).then(|| {
                chat.message_too_long(i64::try_from(MAXIMUM_MESSAGE_LENGTH).unwrap_or(i64::MAX))
            }))
            .map(SharedString::from)
            .collect();
        let announced_errors = errors
            .iter()
            .map(AsRef::<str>::as_ref)
            .collect::<Vec<_>>()
            .join(" ");
        let error_lines = div()
            .id("composer-errors")
            .live_assertive(announced_errors)
            .children(errors.into_iter().map(|error| {
                with_type(div(), TYPE_BODY)
                    .py(length(COMPONENT_COMPOSER_ERROR_PADDING_BLOCK))
                    .text_color(color(tokens.component_composer_error_text))
                    .child(error)
            }));

        let suggestion_rows = self.suggestions.visible().to_vec();
        let suggestion_list = (self.can_send_messages && !suggestion_rows.is_empty()).then(|| {
            let title = match self.suggestions.query() {
                Some(SuggestionQuery::Emoji(query)) => chat.emoji_suggestions_title(&query.query),
                Some(SuggestionQuery::Mention(query)) => {
                    chat.mention_suggestions_title(&query.query)
                }
                None => String::new(),
            };
            let choose = entity.clone();
            let hover = entity.clone();
            deferred(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(relative(1.0))
                    .pb(length(list_lift))
                    .child(SuggestionList {
                        title: title.into(),
                        suggestions: suggestion_rows,
                        active_index: self.suggestions.active_index(),
                        on_choose: Arc::new(move |index, window, cx| {
                            choose.update(cx, |composer, cx| {
                                composer.choose_suggestion(index, window, cx);
                            });
                        }),
                        on_hover: Arc::new(move |index, _, cx| {
                            hover.update(cx, |composer, cx| {
                                if composer.suggestions.active_index() != index {
                                    composer.suggestions.hover(index);
                                    play_interface_sound(InterfaceSound::Navigate, cx);
                                    cx.notify();
                                }
                            });
                        }),
                    }),
            )
        });

        let command_list = self.render_slash_menu(entity.clone(), list_lift, cx);

        // Where the reply or edit bar ends: its fill is painted with the outline, cut to the
        // outline's own corners. As a background of its own, GPUI would round it to half its
        // height at most, squarer than the bar, and cover the ring at the top corners.
        let reply_band_bottom: Rc<Cell<Option<Pixels>>> = Rc::default();
        let measured_band = Rc::clone(&reply_band_bottom);
        let bar = |content: gpui::Div| {
            let measured_band = Rc::clone(&measured_band);
            with_type(div(), TYPE_BODY)
                .relative()
                .flex()
                .items_center()
                .gap(length(SPACE_XS))
                .min_h(length(COMPONENT_COMPOSER_REPLY_BAR_MIN_HEIGHT))
                .pl(length(COMPONENT_COMPOSER_REPLY_BAR_PADDING_INLINE))
                .pr(length(SPACE_2XS))
                .child(
                    canvas(
                        move |bounds, _, _| measured_band.set(Some(bounds.bottom())),
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .text_color(color(tokens.component_composer_reply_bar_text))
                .child(content.min_w_0().flex_1().truncate())
        };
        let messages = catalogue.messages();
        let top_bar = if is_editing {
            let link = |id: &'static str, word: &'static str, label: &'static str| {
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label)
                    .cursor_pointer()
                    .text_color(color(tokens.component_message_editor_hint_link))
                    .hover(gpui::Styled::underline)
                    .child(word)
            };
            let cancel = entity.clone();
            let save = entity.clone();
            Some(
                bar(div().child(messages.edit_message())).child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(length(COMPONENT_MESSAGE_EDITOR_HINT_GAP))
                        .pr(length(SPACE_XS))
                        .text_color(color(tokens.component_message_editor_hint_text))
                        .child(messages.esc_to())
                        .child(
                            link(
                                "composer-cancel-edit",
                                messages.cancel_lowercase(),
                                messages.cancel_editing(),
                            )
                            .on_click(move |_, window, cx| {
                                cancel.update(cx, |composer, cx| {
                                    composer.escape(&EscapeInComposer, window, cx);
                                });
                            }),
                        )
                        .child(messages.enter_to())
                        .child(
                            link(
                                "composer-save-edit",
                                messages.save_lowercase(),
                                messages.save_changes(),
                            )
                            .on_click(move |_, window, cx| {
                                save.update(cx, |composer, cx| composer.save_edit(window, cx));
                            }),
                        ),
                ),
            )
        } else {
            self.reply_target
                .as_ref()
                .filter(|_| self.can_send_messages)
                .map(|reply_target| {
                    let close = entity.clone();
                    bar(div()
                        .child(format!("{} ", chat.replying_to()))
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(color(tokens.component_composer_reply_bar_author_text))
                                .child(reply_target.author_name.clone()),
                        )
                        .flex())
                    .child(
                        IconButton::new(
                            "composer-cancel-reply",
                            IconName::XCircle,
                            chat.cancel_reply(),
                        )
                        .sizes(
                            COMPONENT_COMPOSER_REPLY_BAR_BUTTON_SIZE,
                            COMPONENT_COMPOSER_REPLY_BAR_ICON_SIZE,
                        )
                        .on_click(move |window, cx| {
                            close.update(cx, |composer, cx| {
                                composer.reply_target = None;
                                composer.focus(window, cx);
                                cx.emit(ComposerEvent::Cancel(Cancelled::Reply));
                                cx.notify();
                            });
                        }),
                    )
                })
        };

        let emoji_button = self.emoji_button(is_multiline, cx);
        let send_button = Self::render_send_button(
            has_something_to_send,
            is_multiline.then(|| bubble::toolbar_right(Tool::Send, &tools)),
            opacity_of(Tool::Send),
            window,
            cx,
        );
        let gif_button = self
            .shows_gif_button(is_editing)
            .then(|| self.render_gif_button(is_multiline, cx));
        let attach = entity.clone();
        let attach_button = self.can_attach_files.then(|| {
            let open_file_picker = move |window: &mut Window, cx: &mut App| {
                attach.update(cx, |composer, cx| composer.open_file_picker(window, cx));
            };
            if is_multiline {
                IconButton::new("composer-attach", IconName::Plus, chat.attach_files())
                    .sizes(COMPONENT_COMPOSER_BUTTON_SIZE, COMPONENT_COMPOSER_ICON_SIZE)
                    .colours(toolbar_colours(
                        tokens.component_composer_toolbar_icon_attach,
                        false,
                        cx,
                    ))
                    .on_click(open_file_picker)
                    .into_any_element()
            } else {
                Button::new("composer-attach", chat.attach_files())
                    .icon_only(IconName::Plus, COMPONENT_COMPOSER_ICON_SIZE)
                    .variant(ButtonVariant::Primary)
                    .on_click(open_file_picker)
                    .into_any_element()
            }
        });
        // In the bubble, the attach button comes before the field and the others after it, so
        // Tab still goes "+", the text, GIF, emoji, send.
        let place = |tool: Tool, button: AnyElement| {
            if is_multiline {
                toolbar_place(tool, &tools)
                    .opacity(opacity_of(tool))
                    .child(button)
                    .into_any_element()
            } else {
                round_button_slot()
                    .opacity(opacity_of(tool))
                    .child(button)
                    .into_any_element()
            }
        };
        let attach_button = attach_button.map(|button| place(Tool::Attach, button));
        let gif_button = gif_button.map(|button| place(Tool::Gif, button));
        let emoji_button = place(Tool::Emoji, emoji_button);
        let (row_attach, toolbar_attach) = if is_multiline {
            (None, attach_button)
        } else {
            (attach_button, None)
        };
        let (row_tools, toolbar_tools) = {
            let after_field = gif_button
                .into_iter()
                .chain(Some(emoji_button))
                .chain(send_button)
                .collect::<Vec<_>>();
            if is_multiline {
                (Vec::new(), after_field)
            } else {
                (after_field, Vec::new())
            }
        };
        let hops = self.render_hops(&tools, clock, window, cx);
        let rule = is_multiline
            .then(|| toolbar_rule(&tools, grown, cx))
            .flatten();
        let tray = (self.can_send_messages && !self.drafts.tray().is_empty())
            .then(|| tray::tray(self.drafts.tray(), &entity, catalogue, window, cx));
        let base_row = if self.can_send_messages {
            let paste = entity.clone();
            div()
                .relative()
                .flex()
                .items_start()
                .gap(length(SPACE_2XS))
                .px(length(ROUND_BUTTON_INSET))
                // First, so its static place is the row's corner.
                .child(bounds_recorder(self.row_bounds.clone()))
                .children(row_attach)
                .child(
                    with_type(div(), TYPE_MESSAGE)
                        .flex_1()
                        .min_w_0()
                        // One line sits centred in a row as tall as the user card; more lines
                        // keep that room above and below, as the web field's padding does.
                        .py(length(FIELD_PADDING_BLOCK))
                        .text_color(color(tokens.component_composer_text))
                        .child(
                            // The extra-small size pads the text by 4 px (`space.2xs`) each side,
                            // the web field's `px-2xs`: the text starts 12 px after the attach
                            // button. The message type replaces the size's own text size.
                            with_type(
                                Textarea::new(&self.input)
                                    .appearance(false)
                                    .with_size(Size::XSmall)
                                    .token(move |token, window, cx| {
                                        mention_chip_in_field(
                                            token,
                                            chip_people.iter().find(|person| {
                                                person.id.to_string() == token.token().id().as_ref()
                                            }),
                                            window,
                                            cx,
                                        )
                                    }),
                                TYPE_MESSAGE,
                            )
                            .aria_label(SharedString::from(field_label))
                            .on_paste(move |item, window, cx| {
                                paste.update(cx, |composer, cx| {
                                    composer.paste_files(item, window, cx)
                                })
                            }),
                        ),
                )
                .when(is_counter_shown, |row| {
                    // Discord's counter: only near the limit, the number alone on screen.
                    row.child(
                        with_type(div(), TYPE_MESSAGE_SUBTEXT)
                            .flex()
                            .flex_none()
                            .items_center()
                            .min_h(length(SIZE_DOCK_HEIGHT))
                            .px(length(SPACE_2XS))
                            .text_color(color(if is_too_long {
                                tokens.component_composer_error_text
                            } else {
                                tokens.component_composer_placeholder
                            }))
                            .child(characters_left.to_string()),
                    )
                })
                .children(row_tools)
        } else if let Some(recipient) = self.blocked_recipient.clone() {
            // `Composer.svelte`: the sentence, then "Unblock", wrapping below it when narrow.
            let unblock = entity.clone();
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_x(length(SPACE_SM))
                .gap_y(length(SPACE_2XS))
                .min_h(length(SIZE_DOCK_HEIGHT))
                .px(length(SPACE_XS))
                .py(length(SPACE_2XS))
                .child(
                    with_type(div(), TYPE_MESSAGE)
                        .text_color(color(tokens.component_composer_locked_text))
                        .child(chat.you_blocked(&recipient.name)),
                )
                .child(
                    Button::new("composer-unblock", catalogue.friends().unblock())
                        .disabled(self.is_unblocking)
                        .on_click(move |_, cx| {
                            unblock.update(cx, |composer, cx| {
                                if composer.is_unblocking {
                                    return;
                                }
                                composer.is_unblocking = true;
                                cx.emit(ComposerEvent::Unblock(recipient.clone()));
                                cx.notify();
                            });
                        }),
                )
        } else {
            with_type(div(), TYPE_MESSAGE)
                .flex()
                .items_center()
                .min_h(length(SIZE_DOCK_HEIGHT))
                .px(length(SPACE_XS))
                .text_color(color(tokens.component_composer_locked_text))
                .child(chat.cannot_send())
        };

        let can_drop = self.can_send_messages && self.can_attach_files;
        let drop_target = entity.clone();
        let hover_wash = color(tokens.color_state_hover);
        // One outline for the bar and its bubble: a pill on its lip and, while the field has
        // focus, the apricot ring with a soft halo outside it (owner's mockups, 2026-12-07 and
        // 2026-12-08), all following the bubble as it grows. Drawn as the web's: halo, lip, ring,
        // then the fill over them.
        let outline_tools = tools.clone();
        let surface = color(tokens.component_composer_background);
        let lip_colour = color(tokens.component_composer_lip);
        let ring = color(tokens.component_composer_focus_ring);
        let halo = color(tokens.component_composer_focus_halo);
        // With the bubble out, the bar and the reply are one surface under its outline.
        let reply_band = (!is_multiline).then(|| {
            (
                reply_band_bottom,
                color(tokens.component_composer_reply_bar_background),
            )
        });
        let outline = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let scale = token_pixel_scale(window);
                let width = f32::from(bounds.size.width) / scale;
                let height = f32::from(bounds.size.height) / scale;
                let shape = bubble::bubble_size(&outline_tools, width)
                    .and_then(|size| bubble::bubble_at_progress(size, bubble_progress));
                let paint = |window: &mut Window, distance: f32, drop: f32, colour: gpui::Hsla| {
                    let (size, radius, shape) =
                        bubble::outset((width, height), bar_radius, shape, distance);
                    let origin =
                        bounds.origin + point(px(-distance * scale), px((drop - distance) * scale));
                    let builder = bubble::outline(
                        gpui::PathBuilder::fill(),
                        origin,
                        scale,
                        size,
                        radius,
                        shape,
                    );
                    // A malformed path cannot come from the tokens; drawing nothing is harmless.
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, colour);
                    }
                };
                if is_ring_shown {
                    paint(
                        window,
                        COMPONENT_COMPOSER_FOCUS_RING_WIDTH + COMPONENT_COMPOSER_FOCUS_HALO_WIDTH,
                        0.0,
                        halo,
                    );
                    // The ring goes over the lip, unbroken along the bottom too, and the lip
                    // sits below it (owner, 2026-12-08).
                    paint(
                        window,
                        0.0,
                        COMPONENT_COMPOSER_LIP_HEIGHT + COMPONENT_COMPOSER_FOCUS_RING_WIDTH,
                        lip_colour,
                    );
                    paint(window, COMPONENT_COMPOSER_FOCUS_RING_WIDTH, 0.0, ring);
                } else {
                    paint(window, 0.0, COMPONENT_COMPOSER_LIP_HEIGHT, lip_colour);
                }
                paint(window, 0.0, 0.0, surface);
                if let Some((bottom, fill)) = reply_band
                    .as_ref()
                    .and_then(|(bottom, fill)| bottom.get().map(|bottom| (bottom, *fill)))
                {
                    let band = Bounds::from_corners(
                        bounds.origin,
                        point(bounds.right(), bottom.min(bounds.bottom())),
                    );
                    window.with_content_mask(Some(ContentMask { bounds: band }), |window| {
                        paint(window, 0.0, 0.0, fill);
                    });
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let composer_box = div()
            .id("composer-box")
            .debug_selector(|| "composer".to_owned())
            .relative()
            // The bubble's room above the bar, past the typing line it rises beside.
            .mt(length(
                (bubble::BUBBLE_RISE * grown - COMPONENT_COMPOSER_TYPING_HEIGHT).max(0.0),
            ))
            .can_drop(move |dragged, _, _| can_drop && dragged.is::<ExternalPaths>())
            .on_drop(move |paths: &ExternalPaths, window, cx| {
                drop_target.update(cx, |composer, cx| {
                    composer.attach_files(paths.paths().to_vec(), window, cx);
                });
            })
            .child(outline)
            .child(
                // Files dragged over the bar wash it, under its content.
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(length(bar_radius))
                    .when(can_drop, |wash| {
                        wash.drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(hover_wash))
                    }),
            )
            .children(toolbar_attach)
            .child(
                // The field's top corners square off under the bar (DESIGN.md Â§5.5).
                div()
                    .rounded(length(bar_radius))
                    .overflow_hidden()
                    .children(top_bar)
                    .children(tray)
                    .child(base_row),
            )
            .children(rule)
            .children(toolbar_tools)
            .children(hops)
            .children(suggestion_list)
            .children(command_list)
            .child(bounds_recorder(self.card_bounds.clone()))
            .when(is_ring_shown, |composer_box| {
                // The ring's frame, which the outline draws: nothing to paint here.
                let outside = -length(COMPONENT_COMPOSER_FOCUS_RING_WIDTH);
                composer_box.child(
                    div()
                        .debug_selector(|| "composer-focus-ring".to_owned())
                        .absolute()
                        .top(outside)
                        .left(outside)
                        .right(outside)
                        .bottom(outside),
                )
            });

        div()
            .id("composer")
            .key_context(COMPOSER_KEY_CONTEXT)
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::tab))
            .on_action(|_: &ShiftTabInComposer, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(Self::escape))
            .on_action(cx.listener(Self::open_emoji_picker))
            .flex_none()
            .flex()
            .flex_col()
            .px(length(COMPONENT_COMPOSER_MARGIN_INLINE))
            .pb(length(SIZE_DOCK_MARGIN))
            .child(error_lines)
            .child(composer_box)
            .child(
                // Upload results, for screen readers only.
                div()
                    .id("composer-announcement")
                    .live_polite(self.announcement.clone())
                    .size_0()
                    .overflow_hidden(),
            )
    }
}

impl std::fmt::Debug for Composer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Composer")
            .field("channel_id", &self.drafts.open_channel_id())
            .field("editing", &self.editor.message_id())
            .finish_non_exhaustive()
    }
}

/// `text` with each person it mentions outside code as a chip token: the person's id, "@name" as
/// written, their shown name as its label.
fn mention_chip_content(text: String, people: &[PublicUser]) -> InputContent {
    let chips = composer_mention_chips(&text, &mentionable_people(people));
    let mut content = InputContent::new(text);
    for (range, person) in chips {
        let Some(written) = content.text().get(range.clone()).map(str::to_owned) else {
            continue;
        };
        let token = InlineToken::new(person.id.to_string(), written)
            .with_label(display_name(&person).to_owned());
        // A name the field would refuse as a token stays plain text.
        if let Ok(with_chip) = content.clone().with_token(range, token) {
            content = with_chip;
        }
    }
    content
}

/// A chip in the field (owner's validated mockup, 2026-12-08): the face, then the name in bold,
/// on the message's chip; apricot while selected. It stands in the line's height, centred, so its
/// name keeps the line's baseline.
fn mention_chip_in_field(
    token: &InlineTokenContext,
    person: Option<&PublicUser>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::AnyElement {
    let tokens = theme(cx);
    let em = window.text_style().font_size.to_pixels(window.rem_size());
    let face_side = TYPE_MESSAGE.font_size * COMPONENT_MENTION_CHIP_FACE_SHARE;
    let (background, ink) = if token.is_selected() {
        (
            tokens.component_mention_chip_background_self,
            tokens.component_mention_chip_text_self,
        )
    } else {
        (
            tokens.component_mention_chip_background,
            tokens.component_mention_chip_text,
        )
    };
    let face = person.map(|person| {
        let picture = person
            .avatar
            .map(|avatar| crate::shell::profile_picture(avatar, face_side, false, window, cx));
        Avatar::new(AvatarPerson::from_user(person, picture), face_side)
    });
    div()
        .h(token.line_height())
        .flex()
        .items_center()
        .child(
            div()
                .flex()
                .items_center()
                .h(em * COMPONENT_MENTION_CHIP_HEIGHT_SHARE)
                .pl(em * COMPONENT_MENTION_CHIP_FACE_INSET_SHARE)
                .pr(em * COMPONENT_MENTION_CHIP_PADDING_END_SHARE)
                .gap(em * COMPONENT_MENTION_CHIP_FACE_GAP_SHARE)
                .rounded_full()
                .bg(color(background))
                .text_color(color(ink))
                .font_weight(gpui::FontWeight(f32::from(FONT_WEIGHT_BOLD)))
                .children(face)
                .child(token.token().label().clone()),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests;
