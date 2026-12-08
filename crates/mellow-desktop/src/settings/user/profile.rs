//! Profile (`ProfileSettings.svelte` and `ProfileDetailsSettings.svelte`, DESIGN.md §5.9,
//! ADR-0021, ADR-0050): the avatar and banner editors, then "About me" and links, saved with
//! their own button since a text is typed in several goes. The instance crops, resizes and
//! compresses a picture before answering, a second or two for a large GIF, so the buttons say so
//! meanwhile; one change runs at a time. Beside the editors, "Preview" shows the profile card
//! with "About me" and the links as typed.
//!
//! A chosen picture opens the crop dialog (`settings/picture_crop_dialog.rs`, DESIGN.md §6.54):
//! a circle for the avatar, the card's band for the banner. The file is sent as it is with the
//! crop, so an animated GIF stays animated.

use std::path::PathBuf;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, Render,
    SharedString, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _,
};
use gpui_component::input::{InputEvent, InputState, Textarea, TextareaState};
use mellow_client_core::shared_logic::format::display_name;
use mellow_client_core::shared_logic::user_settings::{
    MAXIMUM_PROFILE_IMAGE_BYTES, ProfileDraft, ProfileLinkDraft, ProfileLinkProblem, link_problem,
};
use mellow_client_core::{ClientError, DownloadableFile};
use mellow_protocol::{
    MAXIMUM_ABOUT_ME_LENGTH, MAXIMUM_PROFILE_LINK_LABEL_LENGTH, MAXIMUM_PROFILE_LINKS, PublicUser,
    UserProfile,
};
use std::sync::Arc;

use super::parts::{description_text, error_line, section_label};
use crate::components::{
    AvatarPerson, Button, ButtonVariant, IconButton, ModalDialog, ModalDialogEvent,
    ProfileCardParts, TextField, bullet_heading, icon, profile_card, with_type,
};
use crate::i18n::{Strings, strings};
use crate::messages::{file_size_label, picture_animation, picture_for_box};
use crate::profile_surfaces::card_pictures;
use crate::session::Session;
use crate::settings::picture_crop::{SentCrop, banner_crop_query, icon_crop_query};
use crate::settings::picture_crop_dialog::{
    ChosenPicture, CropKind, CropStage, open_crop_dialog, prepare_picture,
};
use crate::settings::picture_upload::{
    describe_image_failure, describe_read_problem, read_picture,
};
use crate::settings::{SettingsPage, SettingsPageEvent, saved_notice};
use crate::sign_in_form::describe_error;
use crate::strings_pending_i18n::strings as pending_strings;
use crate::theme::icons::IconName;
use crate::theme::tokens::COMPONENT_BUTTON_ICON_SIZE_SMALL;
use crate::theme::tokens::{
    COMPONENT_LETTER_FIELD_COUNT_HEIGHT, COMPONENT_LETTER_FIELD_COUNT_LOW_THRESHOLD,
    COMPONENT_LETTER_FIELD_COUNT_PADDING_INLINE, COMPONENT_LETTER_FIELD_FOCUS_HALO_WIDTH,
    COMPONENT_LETTER_FIELD_FOCUS_RING_WIDTH, COMPONENT_LETTER_FIELD_LINE_HEIGHT,
    COMPONENT_LETTER_FIELD_PADDING_BOTTOM, COMPONENT_LETTER_FIELD_PADDING_INLINE,
    COMPONENT_LETTER_FIELD_PADDING_TOP, COMPONENT_LETTER_FIELD_PENCIL_SIZE,
    COMPONENT_LETTER_FIELD_RADIUS, COMPONENT_LETTER_FIELD_ROWS,
    COMPONENT_LETTER_FIELD_RULE_DOT_SIZE, COMPONENT_LETTER_FIELD_RULE_SPACING,
    COMPONENT_LETTER_FIELD_TAB_HEIGHT, COMPONENT_LETTER_FIELD_TAB_INSET,
    COMPONENT_LETTER_FIELD_TAB_PADDING_END, COMPONENT_LETTER_FIELD_TAB_PADDING_START,
    COMPONENT_PROFILE_POPOVER_AVATAR_SIZE, COMPONENT_PROFILE_POPOVER_LINK_GAP,
    COMPONENT_PROFILE_POPOVER_LINK_ICON_PLATE_SIZE, COMPONENT_PROFILE_POPOVER_LINK_ICON_SIZE,
    COMPONENT_PROFILE_POPOVER_LINK_ROW_HEIGHT, COMPONENT_PROFILE_POPOVER_SECTION_GAP,
    COMPONENT_PROFILE_POPOVER_WIDTH, COMPONENT_SETTINGS_ACCOUNT_BUTTON_GAP,
    COMPONENT_SETTINGS_PAGE_TITLE_GAP, COMPONENT_SETTINGS_SECTION_GAP,
    COMPONENT_SETTINGS_SECTION_LABEL_GAP, COMPONENT_TEXT_FIELD_FIELD_GAP,
    COMPONENT_TEXT_FIELD_HEIGHT, COMPONENT_TEXT_FIELD_ICON_SIZE, SPACE_2XS, SPACE_XS, TYPE_BODY,
    TYPE_BODY_SM, TYPE_HEADING_LG,
};
use crate::theme::{color, length, theme};

/// Rows of the "About me" field: four, growing to eight before it scrolls.
const ABOUT_ME_ROWS: (usize, usize) = (4, 8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImageKind {
    Avatar,
    Banner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImageAction {
    Upload,
    Remove,
}

/// A chosen picture's crop dialog, its stage, and its subscriptions (events, Enter).
type OpenCropDialog = (
    ImageKind,
    Entity<ModalDialog>,
    Entity<CropStage>,
    [Subscription; 2],
);

/// A picture change before its crop dialog opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choosing {
    /// The file picker is open: a second click must not open another.
    Picker,
    /// The chosen file is being read and measured.
    Reading,
}

/// One link row: its address and its name.
struct LinkRow {
    url: Entity<InputState>,
    label: Entity<InputState>,
}

enum DetailsLoad {
    Loading,
    Failed,
    /// The answer, turned into fields when next drawn (they need the window).
    Arrived(UserProfile),
    Ready,
}

pub struct ProfilePage {
    session: Entity<Session>,
    busy: Option<(ImageKind, ImageAction)>,
    choosing: Option<(ImageKind, Choosing)>,
    image_error: Option<(ImageKind, SharedString)>,
    image_notice: Option<(ImageKind, SharedString)>,
    change_focus: [FocusHandle; 2],
    crop_dialog: Option<OpenCropDialog>,
    details: DetailsLoad,
    saved: ProfileDraft,
    about_input: Option<Entity<TextareaState>>,
    link_rows: Vec<LinkRow>,
    field_subscriptions: Vec<Subscription>,
    is_saving: bool,
    details_error: Option<SharedString>,
    details_notice: Option<SharedString>,
    add_link_focus: FocusHandle,
    focus_on_render: Option<FocusHandle>,
    _session_observation: Subscription,
}

impl EventEmitter<SettingsPageEvent> for ProfilePage {}

impl SettingsPage for ProfilePage {
    fn set_attention(&mut self, _: u32, _: &mut Context<Self>) {}
}

impl std::fmt::Debug for ProfilePage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProfilePage")
            .field("busy", &self.busy)
            .field("choosing", &self.choosing)
            .field("is_saving", &self.is_saving)
            .finish_non_exhaustive()
    }
}

impl ImageKind {
    fn index(self) -> usize {
        match self {
            Self::Avatar => 0,
            Self::Banner => 1,
        }
    }
}

/// The words of one picture editor.
struct ImageWords {
    title: &'static str,
    empty_text: &'static str,
    saved: &'static str,
    removed: &'static str,
    change: &'static str,
    uploading: &'static str,
    remove: &'static str,
    removing: &'static str,
    change_failed: &'static str,
    remove_failed: &'static str,
}

fn image_words(kind: ImageKind, catalogue: Strings) -> ImageWords {
    let profile = catalogue.profile();
    match kind {
        ImageKind::Avatar => {
            let words = profile.avatar();
            ImageWords {
                title: words.title(),
                empty_text: words.empty_text(),
                saved: words.saved(),
                removed: words.removed(),
                change: words.change(),
                uploading: words.uploading(),
                remove: words.remove(),
                removing: words.removing(),
                change_failed: words.change_failed(),
                remove_failed: words.remove_failed(),
            }
        }
        ImageKind::Banner => {
            let words = profile.banner();
            ImageWords {
                title: words.title(),
                empty_text: words.empty_text(),
                saved: words.saved(),
                removed: words.removed(),
                change: words.change(),
                uploading: words.uploading(),
                remove: words.remove(),
                removing: words.removing(),
                change_failed: words.change_failed(),
                remove_failed: words.remove_failed(),
            }
        }
    }
}

impl ProfilePage {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&session, |_, _, cx| cx.notify());
        let mut page = Self {
            session,
            busy: None,
            choosing: None,
            image_error: None,
            image_notice: None,
            change_focus: [cx.focus_handle(), cx.focus_handle()],
            crop_dialog: None,
            details: DetailsLoad::Loading,
            saved: ProfileDraft::default(),
            about_input: None,
            link_rows: Vec::new(),
            field_subscriptions: Vec::new(),
            is_saving: false,
            details_error: None,
            details_notice: None,
            add_link_focus: cx.focus_handle(),
            focus_on_render: None,
            _session_observation: observation,
        };
        page.load_details(cx);
        page
    }

    // --- Pictures ---------------------------------------------------------------------------

    fn has_picture(&self, kind: ImageKind, cx: &App) -> bool {
        self.session
            .read(cx)
            .state()
            .current_user()
            .is_some_and(|user| match kind {
                ImageKind::Avatar => user.avatar.is_some(),
                ImageKind::Banner => user.banner.is_some(),
            })
    }

    /// No picture change under way: the picture buttons can be used.
    fn is_idle(&self) -> bool {
        self.busy.is_none() && self.choosing.is_none() && self.crop_dialog.is_none()
    }

    fn choose_picture(&mut self, kind: ImageKind, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_idle() {
            return;
        }
        self.choosing = Some((kind, Choosing::Picker));
        cx.notify();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let window_handle = window.window_handle();
        cx.spawn(async move |page, cx| {
            let path = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(error)) => {
                    tracing::warn!(%error, "the file picker failed");
                    None
                }
            };
            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = page.update(cx, |page, cx| {
                    page.choosing = None;
                    match path {
                        Some(path) => page.open_picked_file(kind, path, window, cx),
                        None => cx.notify(),
                    }
                });
            });
        })
        .detach();
    }

    /// Reads and measures the picked file off the UI thread, then opens the crop dialog on it.
    fn open_picked_file(
        &mut self,
        kind: ImageKind,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_idle() {
            return;
        }
        self.choosing = Some((kind, Choosing::Reading));
        self.image_error = None;
        self.image_notice = None;
        cx.notify();
        let window_handle = window.window_handle();
        cx.spawn(async move |page, cx| {
            let prepared = cx
                .background_spawn(async move { read_picture(&path).and_then(prepare_picture) })
                .await;
            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = page.update(cx, |page, cx| {
                    page.choosing = None;
                    match prepared {
                        Ok(picture) => page.open_crop_dialog(kind, picture, window, cx),
                        Err(problem) => {
                            let summary = image_words(kind, strings(cx)).change_failed;
                            page.image_error =
                                Some((kind, describe_read_problem(&problem, summary, cx).into()));
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn open_crop_dialog(
        &mut self,
        kind: ImageKind,
        picture: ChosenPicture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let crop_kind = match kind {
            ImageKind::Avatar => CropKind::Avatar,
            ImageKind::Banner => {
                let Some(person) = self.current_avatar_person(window, cx) else {
                    return;
                };
                CropKind::Banner { person }
            }
        };
        let bytes = Arc::clone(&picture.bytes);
        let (dialog, stage, enter) = open_crop_dialog(picture, crop_kind, window, cx);
        let subscribed_stage = stage.clone();
        let subscription = cx.subscribe(&dialog, move |page, dialog, event, cx| match event {
            ModalDialogEvent::Closed => {
                page.crop_dialog = None;
                cx.notify();
            }
            ModalDialogEvent::Submitted => {
                let crop = subscribed_stage.read(cx).crop_to_send();
                dialog.update(cx, |dialog, cx| {
                    dialog.set_error(None, cx);
                    dialog.set_busy(true, cx);
                });
                page.upload(kind, bytes.as_ref().clone(), crop, cx);
            }
        });
        self.crop_dialog = Some((kind, dialog, stage, [subscription, enter]));
    }

    fn upload(
        &mut self,
        kind: ImageKind,
        bytes: Vec<u8>,
        crop: Option<SentCrop>,
        cx: &mut Context<Self>,
    ) {
        self.run(kind, ImageAction::Upload, cx, move |rest| async move {
            match kind {
                ImageKind::Avatar => rest.set_avatar(bytes, &icon_crop_query(crop)).await,
                ImageKind::Banner => rest.set_banner(bytes, &banner_crop_query(crop)).await,
            }
        });
    }

    fn remove(&mut self, kind: ImageKind, cx: &mut Context<Self>) {
        self.run(kind, ImageAction::Remove, cx, move |rest| async move {
            match kind {
                ImageKind::Avatar => rest.remove_avatar().await,
                ImageKind::Banner => rest.remove_banner().await,
            }
        });
    }

    fn run<Request>(
        &mut self,
        kind: ImageKind,
        action: ImageAction,
        cx: &mut Context<Self>,
        request: impl FnOnce(mellow_client_core::RestClient) -> Request,
    ) where
        Request: std::future::Future<Output = Result<mellow_protocol::CurrentUser, ClientError>>
            + Send
            + 'static,
    {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some((kind, action));
        self.image_error = None;
        self.image_notice = None;
        cx.notify();
        let page = cx.entity().downgrade();
        self.session.update(cx, |session, cx| {
            session.send_current_user_change(
                match action {
                    ImageAction::Upload => "change profile picture",
                    ImageAction::Remove => "remove profile picture",
                },
                request,
                cx,
                move |outcome, cx| {
                    let _ =
                        page.update(cx, |page, cx| page.finish_image(kind, action, outcome, cx));
                },
            );
        });
    }

    fn finish_image(
        &mut self,
        kind: ImageKind,
        action: ImageAction,
        outcome: Result<(), ClientError>,
        cx: &mut Context<Self>,
    ) {
        self.busy = None;
        let words = image_words(kind, strings(cx));
        let open_dialog = self
            .crop_dialog
            .as_ref()
            .filter(|(dialog_kind, ..)| action == ImageAction::Upload && *dialog_kind == kind)
            .map(|(_, dialog, ..)| dialog.clone());
        if let Some(dialog) = open_dialog {
            dialog.update(cx, |dialog, cx| dialog.set_busy(false, cx));
            match &outcome {
                Ok(()) => {
                    // Saved: the dialog goes, and focus goes back to the button that opened it.
                    self.crop_dialog = None;
                    self.focus_on_render = Some(self.change_focus[kind.index()].clone());
                }
                Err(error) => {
                    // The dialog stays open with its crop, so trying again needs no new pick.
                    let message = describe_image_failure(error, words.change_failed, cx);
                    dialog.update(cx, |dialog, cx| dialog.set_error(Some(message.into()), cx));
                    cx.notify();
                    return;
                }
            }
        }
        match outcome {
            Ok(()) => {
                let text = match action {
                    ImageAction::Upload => words.saved,
                    ImageAction::Remove => words.removed,
                };
                self.image_notice = Some((kind, text.into()));
                // The Remove button is gone once it worked: focus stays in the editor.
                if action == ImageAction::Remove {
                    self.focus_on_render = Some(self.change_focus[kind.index()].clone());
                }
            }
            Err(error) => {
                let summary = match action {
                    ImageAction::Upload => words.change_failed,
                    ImageAction::Remove => words.remove_failed,
                };
                self.image_error = Some((kind, describe_image_failure(&error, summary, cx).into()));
            }
        }
        cx.notify();
    }

    // --- About me and links -----------------------------------------------------------------

    fn load_details(&mut self, cx: &mut Context<Self>) {
        self.details = DetailsLoad::Loading;
        cx.notify();
        let page = cx.entity().downgrade();
        self.session.update(cx, |session, cx| {
            session.send_account_request(
                "load own profile",
                |rest| async move { rest.my_profile().await },
                cx,
                move |answer, cx| {
                    let _ = page.update(cx, |page, cx| {
                        page.details = answer.map_or(DetailsLoad::Failed, DetailsLoad::Arrived);
                        cx.notify();
                    });
                },
            );
        });
    }

    fn watch(&mut self, input: &Entity<InputState>, cx: &mut Context<Self>) {
        let subscription = cx.subscribe(input, |page, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.details_notice = None;
                cx.notify();
            }
        });
        self.field_subscriptions.push(subscription);
    }

    fn new_link_row(
        &mut self,
        link: &ProfileLinkDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> LinkRow {
        let placeholder = strings(cx).profile_details().link_name_placeholder();
        let url = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_value(link.url.clone(), window, cx);
            input
        });
        let label = cx.new(|cx| {
            let mut input = InputState::new(window, cx)
                .placeholder(placeholder)
                .validate(|text, _| text.chars().count() <= MAXIMUM_PROFILE_LINK_LABEL_LENGTH);
            input.set_value(link.label.clone(), window, cx);
            input
        });
        self.watch(&url, cx);
        self.watch(&label, cx);
        LinkRow { url, label }
    }

    /// Puts `draft` in the fields, replacing what they held.
    fn fill_fields(&mut self, draft: &ProfileDraft, window: &mut Window, cx: &mut Context<Self>) {
        self.field_subscriptions.clear();
        let about = cx.new(|cx| {
            let mut input =
                TextareaState::new(window, cx).auto_grow(ABOUT_ME_ROWS.0, ABOUT_ME_ROWS.1);
            input.set_value(draft.about_me.clone(), window, cx);
            input
        });
        let subscription = cx.subscribe(&about, |page, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.details_notice = None;
                cx.notify();
            }
        });
        self.field_subscriptions.push(subscription);
        self.about_input = Some(about);
        let rows = draft
            .links
            .iter()
            .map(|link| self.new_link_row(link, window, cx))
            .collect();
        self.link_rows = rows;
    }

    fn draft(&self, cx: &App) -> ProfileDraft {
        ProfileDraft {
            about_me: self
                .about_input
                .as_ref()
                .map(|input| input.read(cx).value().to_string())
                .unwrap_or_default(),
            links: self
                .link_rows
                .iter()
                .map(|row| ProfileLinkDraft {
                    url: row.url.read(cx).value().to_string(),
                    label: row.label.read(cx).value().to_string(),
                })
                .collect(),
        }
    }

    fn can_save_details(&self, cx: &App) -> bool {
        let draft = self.draft(cx);
        matches!(self.details, DetailsLoad::Ready)
            && !self.is_saving
            && draft.request() != self.saved.request()
            && draft.can_save()
    }

    fn add_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.link_rows.len() >= MAXIMUM_PROFILE_LINKS {
            return;
        }
        let row = self.new_link_row(&ProfileLinkDraft::default(), window, cx);
        row.url.update(cx, |input, cx| input.focus(window, cx));
        self.link_rows.push(row);
        self.details_notice = None;
        cx.notify();
    }

    fn remove_link(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.link_rows.len() {
            return;
        }
        self.link_rows.remove(index);
        self.details_notice = None;
        // Focus stays in the list: the row now in its place, else the one above, else "Add".
        match self.link_rows.get(index).or_else(|| self.link_rows.last()) {
            Some(row) => row.url.update(cx, |input, cx| input.focus(window, cx)),
            None => window.focus(&self.add_link_focus, cx),
        }
        cx.notify();
    }

    fn save_details(&mut self, cx: &mut Context<Self>) {
        if !self.can_save_details(cx) {
            return;
        }
        self.is_saving = true;
        self.details_error = None;
        self.details_notice = None;
        cx.notify();
        let request = self.draft(cx).request();
        let page = cx.entity().downgrade();
        self.session.update(cx, |session, cx| {
            session.send_account_request(
                "save own profile",
                move |rest| async move { rest.update_my_profile(&request).await },
                cx,
                move |answer, cx| {
                    let _ = page.update(cx, |page, cx| page.finish_details(answer, cx));
                },
            );
        });
    }

    fn finish_details(&mut self, answer: Result<UserProfile, ClientError>, cx: &mut Context<Self>) {
        self.is_saving = false;
        let words = strings(cx).profile_details();
        match answer {
            Ok(profile) => {
                self.details_notice = Some(words.saved().into());
                // The fields take what was stored when next drawn.
                self.details = DetailsLoad::Arrived(profile);
            }
            Err(error) => {
                self.details_error =
                    Some(describe_error(&error, words.save_failed(), pending_strings(cx)).into());
            }
        }
        cx.notify();
    }

    // --- Drawing ----------------------------------------------------------------------------

    fn render_image_editor(&self, kind: ImageKind, cx: &mut Context<Self>) -> AnyElement {
        let words = image_words(kind, strings(cx));
        let has_picture = self.has_picture(kind, cx);
        let is_this_busy = self.busy.map(|(busy_kind, _)| busy_kind) == Some(kind);
        let busy_action = self.busy.map(|(_, action)| action);
        let is_idle = self.is_idle();
        let id = match kind {
            ImageKind::Avatar => "profile-avatar",
            ImageKind::Banner => "profile-banner",
        };
        let change_page = cx.entity();
        let remove_page = cx.entity();
        div()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_SETTINGS_SECTION_LABEL_GAP))
            .child(section_label(
                SharedString::from(format!("{id}-title")),
                words.title,
                cx,
            ))
            .when(!has_picture, |editor| {
                editor.child(description_text(words.empty_text, cx))
            })
            .child(
                div()
                    .mt(length(COMPONENT_SETTINGS_SECTION_LABEL_GAP))
                    .flex()
                    .flex_wrap()
                    .gap(length(COMPONENT_SETTINGS_ACCOUNT_BUTTON_GAP))
                    .child(
                        Button::new(
                            SharedString::from(format!("{id}-change")),
                            if self.choosing == Some((kind, Choosing::Reading)) {
                                strings(cx).icon_editor().crop().opening()
                            } else if is_this_busy && busy_action == Some(ImageAction::Upload) {
                                words.uploading
                            } else {
                                words.change
                            },
                        )
                        .disabled(!is_idle)
                        .track_focus(&self.change_focus[kind.index()])
                        .on_click(move |window, cx| {
                            change_page
                                .update(cx, |page, cx| page.choose_picture(kind, window, cx));
                        }),
                    )
                    .when(has_picture, |buttons| {
                        buttons.child(
                            Button::new(
                                SharedString::from(format!("{id}-remove")),
                                if is_this_busy && busy_action == Some(ImageAction::Remove) {
                                    words.removing
                                } else {
                                    words.remove
                                },
                            )
                            .disabled(!is_idle)
                            .on_click(move |_, cx| {
                                remove_page.update(cx, |page, cx| page.remove(kind, cx));
                            }),
                        )
                    }),
            )
            .child(error_line(
                SharedString::from(format!("{id}-error")),
                self.image_error
                    .as_ref()
                    .filter(|(error_kind, _)| *error_kind == kind)
                    .map(|(_, text)| text.clone()),
                cx,
            ))
            .child(saved_notice(
                match kind {
                    ImageKind::Avatar => "profile-avatar-notice",
                    ImageKind::Banner => "profile-banner-notice",
                },
                self.image_notice
                    .as_ref()
                    .filter(|(notice_kind, _)| *notice_kind == kind)
                    .map(|(_, text)| text.clone()),
                cx,
            ))
            .into_any_element()
    }

    /// "About me" as a letter (owner's validated mockup, 2026-12-07): a sunken rounded sheet whose
    /// title is a pill tab on its top edge, the text on dotted rules, a pencil in the corner, and
    /// the characters left in a pill that warms up near the limit.
    fn render_about_me(input: &Entity<TextareaState>, window: &Window, cx: &App) -> AnyElement {
        let tokens = theme(cx);
        let words = strings(cx).profile_details();
        let draft_length = input.read(cx).value().trim().chars().count();
        let is_too_long = draft_length > MAXIMUM_ABOUT_ME_LENGTH;
        let maximum = i64::try_from(MAXIMUM_ABOUT_ME_LENGTH).unwrap_or(i64::MAX);
        let left = maximum - i64::try_from(draft_length).unwrap_or(i64::MAX);
        // A count token: a small whole number.
        #[allow(clippy::cast_possible_truncation)]
        let is_near_limit =
            !is_too_long && left <= COMPONENT_LETTER_FIELD_COUNT_LOW_THRESHOLD as i64;
        let helper = words.about_me_helper(maximum);
        let remaining = words.remaining(left);
        let is_focused = input.read(cx).focus_handle(cx).is_focused(window);
        let tab_height = COMPONENT_LETTER_FIELD_TAB_HEIGHT;
        let letter =
            div()
                .relative()
                .pt(length(COMPONENT_LETTER_FIELD_PADDING_TOP))
                .pb(length(COMPONENT_LETTER_FIELD_PADDING_BOTTOM))
                .pl(length(COMPONENT_LETTER_FIELD_PADDING_INLINE))
                .pr(length(
                    COMPONENT_LETTER_FIELD_PADDING_INLINE + COMPONENT_LETTER_FIELD_PENCIL_SIZE,
                ))
                .rounded(length(COMPONENT_LETTER_FIELD_RADIUS))
                .bg(color(tokens.component_letter_field_background))
                .map(|letter| {
                    let rem_size = window.rem_size();
                    if is_too_long {
                        letter.shadow(letter_ring(tokens.color_text_danger, None, rem_size))
                    } else if is_focused {
                        letter.shadow(letter_ring(
                            tokens.component_letter_field_focus_ring,
                            Some(tokens.component_letter_field_focus_halo),
                            rem_size,
                        ))
                    } else {
                        letter
                    }
                })
                .child(letter_tab(words.about_me(), cx))
                .child(
                    div()
                        .absolute()
                        .top(length(COMPONENT_LETTER_FIELD_PADDING_BOTTOM))
                        .right(length(COMPONENT_LETTER_FIELD_PADDING_INLINE))
                        .child(icon(
                            IconName::PencilSimple,
                            COMPONENT_LETTER_FIELD_PENCIL_SIZE,
                            color(tokens.component_letter_field_pencil),
                        )),
                )
                .child(
                    with_type(div(), TYPE_BODY)
                        .relative()
                        .min_h(length(
                            COMPONENT_LETTER_FIELD_LINE_HEIGHT * COMPONENT_LETTER_FIELD_ROWS,
                        ))
                        .line_height(length(COMPONENT_LETTER_FIELD_LINE_HEIGHT))
                        .text_color(color(tokens.component_text_field_text))
                        .child(letter_rules(color(
                            tokens.component_letter_field_rule_color,
                        )))
                        .child(Textarea::new(input).appearance(false).aria_label(
                            SharedString::from(format!(
                                "{}, {helper} {remaining}",
                                words.about_me()
                            )),
                        )),
                );
        let (count_background, count_text) = if is_too_long {
            (tokens.color_danger_wash, tokens.color_text_danger)
        } else if is_near_limit {
            (
                tokens.component_letter_field_count_low_background,
                tokens.component_letter_field_count_low_text,
            )
        } else {
            (
                tokens.component_letter_field_count_background,
                tokens.component_letter_field_count_text,
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(length(SPACE_XS))
            .pt(length(tab_height / 2.0))
            .child(letter)
            .child(letter_footer(
                helper,
                remaining,
                count_background,
                count_text,
                cx,
            ))
            .into_any_element()
    }

    fn render_link_row(&self, index: usize, row: &LinkRow, cx: &mut Context<Self>) -> AnyElement {
        let words = strings(cx).profile_details();
        let position = i64::try_from(index + 1).unwrap_or(i64::MAX);
        let problem = link_problem(&ProfileLinkDraft {
            url: row.url.read(cx).value().to_string(),
            label: row.label.read(cx).value().to_string(),
        });
        let mut url_field = TextField::new(
            SharedString::from(format!("profile-link-{index}-url")),
            words.link_address(position),
            &row.url,
        )
        .read_only(self.is_saving);
        if let Some(problem) = problem {
            url_field = url_field.error(match problem {
                ProfileLinkProblem::NotHttps => words.not_https(),
                ProfileLinkProblem::TooLong => words.too_long(),
            });
        }
        let page = cx.entity();
        div()
            .flex()
            .items_end()
            .gap(length(COMPONENT_SETTINGS_ACCOUNT_BUTTON_GAP))
            // The address takes the larger share, as on the web.
            .child(div().flex_1().min_w_0().child(url_field))
            .child(
                div().flex_1().min_w_0().child(
                    TextField::new(
                        SharedString::from(format!("profile-link-{index}-label")),
                        words.link_name(position),
                        &row.label,
                    )
                    .read_only(self.is_saving),
                ),
            )
            .child(
                IconButton::new(
                    SharedString::from(format!("profile-link-{index}-remove")),
                    IconName::Trash,
                    words.remove_link(position),
                )
                .sizes(COMPONENT_TEXT_FIELD_HEIGHT, COMPONENT_TEXT_FIELD_ICON_SIZE)
                .on_click(move |window, cx| {
                    page.update(cx, |page, cx| page.remove_link(index, window, cx));
                }),
            )
            .into_any_element()
    }

    fn render_links(&self, cx: &mut Context<Self>) -> AnyElement {
        let words = strings(cx).profile_details();
        let rows: Vec<AnyElement> = self
            .link_rows
            .iter()
            .enumerate()
            .map(|(index, row)| self.render_link_row(index, row, cx))
            .collect();
        let maximum_links = i64::try_from(MAXIMUM_PROFILE_LINKS).unwrap_or(i64::MAX);
        let can_add = self.link_rows.len() < MAXIMUM_PROFILE_LINKS;
        let add_page = cx.entity();
        div()
            .mt(length(COMPONENT_SETTINGS_SECTION_LABEL_GAP))
            .flex()
            .flex_col()
            .gap(length(COMPONENT_TEXT_FIELD_FIELD_GAP))
            .child(section_label("profile-links-title", words.links(), cx))
            .child(
                with_type(div(), TYPE_BODY_SM)
                    .text_color(color(theme(cx).component_text_field_helper_text))
                    .child(words.links_helper(maximum_links)),
            )
            .children(rows)
            .when(can_add, |links| {
                links.child(
                    div().flex().child(
                        Button::new("profile-add-link", words.add_link())
                            .leading_icon(IconName::LinkSimple, COMPONENT_BUTTON_ICON_SIZE_SMALL)
                            .variant(ButtonVariant::Ghost)
                            .track_focus(&self.add_link_focus)
                            .on_click(move |window, cx| {
                                add_page.update(cx, |page, cx| page.add_link(window, cx));
                            }),
                    ),
                )
            })
            .into_any_element()
    }

    fn render_details(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let words = strings(cx).profile_details();
        let editor = div()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_SETTINGS_SECTION_LABEL_GAP))
            .child(section_label(
                "profile-details-title",
                words.editor_title(),
                cx,
            ))
            .child(description_text(words.editor_intro(), cx));
        match &self.details {
            DetailsLoad::Loading => {
                return editor
                    .child(description_text(words.loading(), cx))
                    .into_any_element();
            }
            DetailsLoad::Failed => {
                let page = cx.entity();
                return editor
                    .child(error_line(
                        "profile-details-load-error",
                        Some(words.load_editor_failed().into()),
                        cx,
                    ))
                    .child(
                        div().child(
                            Button::new(
                                "profile-details-try-again",
                                strings(cx).common().try_again(),
                            )
                            .on_click(move |_, cx| page.update(cx, Self::load_details)),
                        ),
                    )
                    .into_any_element();
            }
            DetailsLoad::Arrived(_) | DetailsLoad::Ready => {}
        }
        let Some(about) = self.about_input.clone() else {
            return editor.into_any_element();
        };
        let save_page = cx.entity();
        editor
            .child(
                div()
                    .mt(length(COMPONENT_SETTINGS_SECTION_LABEL_GAP))
                    .child(Self::render_about_me(&about, window, cx)),
            )
            .child(self.render_links(cx))
            .child(error_line(
                "profile-details-error",
                self.details_error.clone(),
                cx,
            ))
            .child(
                div().flex().child(
                    Button::new(
                        "profile-details-save",
                        if self.is_saving {
                            words.saving()
                        } else {
                            words.save()
                        },
                    )
                    .disabled(!self.can_save_details(cx))
                    .on_click(move |_, cx| save_page.update(cx, Self::save_details)),
                ),
            )
            .child(saved_notice(
                "profile-details-notice",
                self.details_notice.clone(),
                cx,
            ))
            .into_any_element()
    }
}

impl ProfilePage {
    fn current_public_user(&self, cx: &App) -> Option<PublicUser> {
        let me = self.session.read(cx).state().current_user()?.clone();
        Some(PublicUser {
            id: me.id,
            username: me.username,
            display_name: me.display_name,
            avatar: me.avatar,
            banner: me.banner,
        })
    }

    /// The person's avatar as the profile card shows it.
    fn card_avatar_person(user: &PublicUser, window: &Window, cx: &App) -> AvatarPerson {
        let animation = picture_animation(cx);
        AvatarPerson::from_user(
            user,
            user.avatar.map(|image| {
                picture_for_box(
                    DownloadableFile::ProfileImage(image.id),
                    COMPONENT_PROFILE_POPOVER_AVATAR_SIZE,
                    COMPONENT_PROFILE_POPOVER_AVATAR_SIZE,
                    animation,
                    window,
                )
            }),
        )
    }

    /// Whose avatar covers the band in the banner's crop sample.
    fn current_avatar_person(&self, window: &Window, cx: &App) -> Option<AvatarPerson> {
        let user = self.current_public_user(cx)?;
        Some(Self::card_avatar_person(&user, window, cx))
    }

    /// "Preview" (`ProfileCard.svelte` in `ProfileSettings.svelte`): the card others open, with
    /// the pictures as saved and "About me" and the links as typed, so a change shows before it
    /// is saved. It repeats the page for the eye.
    fn render_preview(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let user = self.current_public_user(cx)?;
        let surface = color(tokens.component_profile_popover_background);
        let card_width = COMPONENT_PROFILE_POPOVER_WIDTH;
        let (banner, avatar) = card_pictures(&user, None, surface, card_width, window, cx);
        let draft = self.draft(cx);
        let about_me = draft.about_me.trim().to_owned();
        let links: Vec<String> = draft
            .links
            .iter()
            .filter(|link| link_problem(link).is_none() && !link.url.trim().is_empty())
            .map(|link| {
                let label = link.label.trim();
                if label.is_empty() {
                    link.url.trim().to_owned()
                } else {
                    label.to_owned()
                }
            })
            .collect();
        let words = catalogue.profile_details();
        let section = |title: &'static str| {
            div()
                .mt(length(COMPONENT_PROFILE_POPOVER_SECTION_GAP))
                .flex()
                .flex_col()
                .gap(length(SPACE_2XS))
                .child(bullet_heading(title, cx))
        };
        let mut body: Vec<AnyElement> = Vec::new();
        if !about_me.is_empty() {
            body.push(
                section(words.about_me())
                    .child(
                        with_type(div(), TYPE_BODY)
                            .text_color(color(tokens.component_profile_popover_about_text))
                            .child(about_me),
                    )
                    .into_any_element(),
            );
        }
        if !links.is_empty() {
            body.push(
                section(words.links())
                    .children(links.into_iter().map(|label| preview_link_row(label, cx)))
                    .into_any_element(),
            );
        }
        let card = profile_card(
            ProfileCardParts {
                surface,
                width: card_width,
                banner,
                avatar,
                name: with_type(div(), TYPE_HEADING_LG)
                    .text_color(color(tokens.component_profile_popover_name_text))
                    .child(display_name(&user).to_owned())
                    .into_any_element(),
                presence_pill: None,
                body,
                is_raised: false,
            },
            cx,
        );
        Some(
            div()
                .flex()
                .flex_col()
                // The card's frame is drawn for its width: it keeps it, and wraps under the
                // editors when the page cannot hold the two.
                .flex_none()
                .w(length(card_width))
                .gap(length(COMPONENT_SETTINGS_SECTION_LABEL_GAP))
                .child(section_label(
                    "profile-preview-title",
                    catalogue.profile().preview(),
                    cx,
                ))
                .child(card)
                .into_any_element(),
        )
    }
}

/// A link in the preview: its label (or address) after the link glyph. A long label wraps:
/// nothing in the card is cut short.
fn preview_link_row(label: String, cx: &App) -> gpui::Div {
    let tokens = theme(cx);
    with_type(div(), TYPE_BODY)
        .flex()
        .items_center()
        .gap(length(COMPONENT_PROFILE_POPOVER_LINK_GAP))
        .min_h(length(COMPONENT_PROFILE_POPOVER_LINK_ROW_HEIGHT))
        .text_color(color(tokens.component_profile_popover_link_text))
        .child(
            div()
                .flex_none()
                .size(length(COMPONENT_PROFILE_POPOVER_LINK_ICON_PLATE_SIZE))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(
                    IconName::LinkSimple,
                    COMPONENT_PROFILE_POPOVER_LINK_ICON_SIZE,
                    color(tokens.component_profile_popover_link_icon_fallback),
                )),
        )
        .child(div().min_w_0().child(label))
}

impl Render for ProfilePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let DetailsLoad::Arrived(profile) =
            std::mem::replace(&mut self.details, DetailsLoad::Ready)
        {
            self.saved = ProfileDraft::of_profile(&profile);
            let saved = self.saved.clone();
            self.fill_fields(&saved, window, cx);
        }
        if let Some(focus) = self.focus_on_render.take() {
            window.focus(&focus, cx);
        }
        let catalogue = strings(cx);
        let size_label = file_size_label(MAXIMUM_PROFILE_IMAGE_BYTES, catalogue);
        let preview = self.render_preview(window, cx);
        div()
            .flex()
            .flex_col()
            .child(
                // Right under the title, as on the web: the sheet's title gap is for intros.
                div()
                    .mt(-length(
                        COMPONENT_SETTINGS_PAGE_TITLE_GAP - COMPONENT_SETTINGS_SECTION_LABEL_GAP,
                    ))
                    .child(description_text(
                        catalogue.profile().formats(&size_label),
                        cx,
                    )),
            )
            .child(
                // Both columns start at the card's width, so the preview wraps under the editors
                // when the page cannot hold the two.
                div()
                    .mt(length(COMPONENT_SETTINGS_PAGE_TITLE_GAP))
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap(length(COMPONENT_SETTINGS_SECTION_GAP))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_grow(1.0)
                            .flex_shrink(1.0)
                            .flex_basis(length(COMPONENT_PROFILE_POPOVER_WIDTH))
                            .min_w_0()
                            .gap(length(COMPONENT_SETTINGS_SECTION_GAP))
                            .child(self.render_image_editor(ImageKind::Avatar, cx))
                            .child(self.render_image_editor(ImageKind::Banner, cx))
                            .child(self.render_details(window, cx)),
                    )
                    .children(preview),
            )
            .when_some(self.crop_dialog.as_ref(), |page, (_, dialog, ..)| {
                page.child(dialog.clone())
            })
    }
}

/// The letter's title, a pill tab on its top edge.
fn letter_tab(title: &'static str, cx: &App) -> impl IntoElement {
    let tokens = theme(cx);
    let tab_height = COMPONENT_LETTER_FIELD_TAB_HEIGHT;
    div()
        .absolute()
        .left(length(COMPONENT_LETTER_FIELD_TAB_INSET))
        .top(-length(tab_height / 2.0))
        .h(length(tab_height))
        .flex()
        .items_center()
        .pl(length(COMPONENT_LETTER_FIELD_TAB_PADDING_START))
        .pr(length(COMPONENT_LETTER_FIELD_TAB_PADDING_END))
        .rounded_full()
        .bg(color(tokens.component_letter_field_tab_background))
        .child(bullet_heading(title, cx).text_color(color(tokens.component_letter_field_tab_text)))
}

/// Under the letter: its helper, and the characters left in a pill coloured by how close the
/// limit is.
fn letter_footer(
    helper: String,
    remaining: String,
    count_background: u32,
    count_text: u32,
    cx: &App,
) -> impl IntoElement {
    let tokens = theme(cx);
    with_type(div(), TYPE_BODY_SM)
        .flex()
        .items_start()
        .justify_between()
        .gap(length(SPACE_XS))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(color(tokens.component_text_field_helper_text))
                .child(helper),
        )
        .child(
            div()
                .id("profile-about-count")
                .flex_none()
                .h(length(COMPONENT_LETTER_FIELD_COUNT_HEIGHT))
                .flex()
                .items_center()
                .px(length(COMPONENT_LETTER_FIELD_COUNT_PADDING_INLINE))
                .rounded_full()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .bg(color(count_background))
                .text_color(color(count_text))
                .child(remaining),
        )
}

/// The letter's ring: `colour` hugging its edge, and a wider `halo` around it when focused.
fn letter_ring(colour: u32, halo: Option<u32>, rem_size: gpui::Pixels) -> Vec<gpui::BoxShadow> {
    let ring_width = COMPONENT_LETTER_FIELD_FOCUS_RING_WIDTH;
    let layer = |colour: u32, width: f32| gpui::BoxShadow {
        color: color(colour),
        offset: gpui::point(gpui::px(0.0), gpui::px(0.0)),
        blur_radius: gpui::px(0.0),
        spread_radius: length(width).to_pixels(rem_size),
        inset: false,
    };
    let mut layers = vec![layer(colour, ring_width)];
    layers
        .extend(halo.map(|halo| layer(halo, ring_width + COMPONENT_LETTER_FIELD_FOCUS_HALO_WIDTH)));
    layers
}

/// One dotted rule under each written line of the letter, as many as the sheet holds.
fn letter_rules(rule_colour: gpui::Hsla) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let rem = window.rem_size();
            let line = f32::from(length(COMPONENT_LETTER_FIELD_LINE_HEIGHT).to_pixels(rem));
            let dot = f32::from(length(COMPONENT_LETTER_FIELD_RULE_DOT_SIZE).to_pixels(rem));
            let spacing = f32::from(length(COMPONENT_LETTER_FIELD_RULE_SPACING).to_pixels(rem));
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            let mut y = line - dot * 2.0;
            while y + dot <= height {
                let mut x = 0.0;
                while x + dot <= width {
                    window.paint_quad(
                        gpui::fill(
                            gpui::Bounds::new(
                                gpui::point(
                                    bounds.origin.x + gpui::px(x),
                                    bounds.origin.y + gpui::px(y),
                                ),
                                gpui::size(gpui::px(dot), gpui::px(dot)),
                            ),
                            rule_colour,
                        )
                        .corner_radii(gpui::px(dot / 2.0)),
                    );
                    x += spacing;
                }
                y += line;
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, VisualTestContext, WindowAppearance};

    use super::*;

    fn png_bytes() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbaImage::new(64, 48)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    }

    fn profile_page(cx: &mut TestAppContext) -> (Entity<ProfilePage>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_global(crate::strings_pending_i18n::ActiveStrings(
                &crate::strings_pending_i18n::ENGLISH,
            ));
            cx.set_global(crate::theme::ActiveTheme::for_appearance(
                WindowAppearance::Dark,
            ));
        });
        let session = cx.new(|_| Session::signed_out_kept_in_memory_only());
        let (page, cx) = cx.add_window_view(|_, cx| ProfilePage::new(session, cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        (page, cx)
    }

    fn open_avatar_dialog(
        page: &Entity<ProfilePage>,
        cx: &mut VisualTestContext,
    ) -> Entity<ModalDialog> {
        let picture = prepare_picture(png_bytes()).expect("a readable picture");
        cx.update(|window, cx| {
            page.update(cx, |page, cx| {
                page.open_crop_dialog(ImageKind::Avatar, picture, window, cx);
            });
        });
        cx.run_until_parked();
        page.read_with(cx, |page, _| {
            page.crop_dialog
                .as_ref()
                .map(|(_, dialog, ..)| dialog.clone())
        })
        .expect("the crop dialog is open")
    }

    #[gpui::test]
    fn a_saved_picture_closes_the_dialog_and_gives_focus_back_to_change(cx: &mut TestAppContext) {
        let (page, cx) = profile_page(cx);
        open_avatar_dialog(&page, cx);
        // The instance's answer to the upload: saved.
        page.update(cx, |page, cx| {
            page.busy = Some((ImageKind::Avatar, ImageAction::Upload));
            page.finish_image(ImageKind::Avatar, ImageAction::Upload, Ok(()), cx);
        });
        cx.run_until_parked();
        page.read_with(cx, |page, _| {
            assert!(page.crop_dialog.is_none());
            assert!(page.is_idle());
            assert!(page.image_notice.is_some());
        });
        let is_change_focused = cx.update(|window, cx| {
            page.read(cx).change_focus[ImageKind::Avatar.index()].is_focused(window)
        });
        assert!(is_change_focused);
    }

    #[gpui::test]
    fn a_refused_picture_keeps_the_dialog_open_with_the_reason(cx: &mut TestAppContext) {
        let (page, cx) = profile_page(cx);
        let dialog = open_avatar_dialog(&page, cx);
        // Saved as the button would; the session is signed out, so the request fails.
        dialog.update(cx, ModalDialog::submit_now);
        cx.run_until_parked();
        page.read_with(cx, |page, _| {
            assert!(page.crop_dialog.is_some());
            assert!(page.busy.is_none());
            // The reason is in the dialog, not under the editor.
            assert!(page.image_error.is_none());
        });
        dialog.read_with(cx, |dialog, _| {
            assert!(!dialog.is_busy());
            assert!(dialog.error_message().is_some());
        });
    }

    #[gpui::test]
    fn an_unreadable_file_says_why_and_frees_the_buttons(cx: &mut TestAppContext) {
        let (page, cx) = profile_page(cx);
        cx.update(|window, cx| {
            page.update(cx, |page, cx| {
                page.open_picked_file(
                    ImageKind::Banner,
                    PathBuf::from("/nonexistent/mellow-test/banner.png"),
                    window,
                    cx,
                );
                assert_eq!(page.choosing, Some((ImageKind::Banner, Choosing::Reading)));
            });
        });
        cx.run_until_parked();
        page.read_with(cx, |page, _| {
            assert!(page.is_idle());
            assert!(page.crop_dialog.is_none());
            assert!(matches!(page.image_error, Some((ImageKind::Banner, _))));
        });
    }
}
