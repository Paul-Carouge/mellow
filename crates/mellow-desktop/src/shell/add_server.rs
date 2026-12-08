//! "Add a server" (`AddServerDialog.svelte`, DESIGN.md §5.2, owner's validated mockup of
//! 2026-12-08): one frame whose dark band holds the Create and Join tabs and the close cross; the
//! starry panel raises a notch with its star under the open tab, springing across when the tab
//! changes. Create gives a new server a picture (the crop dialog of §6.54), a name and a starter
//! template beside a live preview of its channel list; Join reads an invite code in three pills
//! and shows the server it opens before joining. The `ModalDialog` around it is frameless: it
//! keeps Esc, the scrim, focus and the open and close sounds; this body draws the rest.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Bounds, BoxShadow, Context,
    Corners, Entity, FocusHandle, Focusable as _, Hsla, InteractiveElement as _, IntoElement,
    KeyDownEvent, ObjectFit, ParentElement as _, PathBuilder, PathPromptOptions, Pixels, Render,
    RenderImage, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, WeakEntity, Window, canvas, div, fill, img, point,
    prelude::FluentBuilder as _, px, size,
};
use gpui_component::input::{Input, InputEvent, InputState, Position};
use mellow_client_core::interface_sounds::InterfaceSound;
use mellow_client_core::shared_logic::format::server_initials;
use mellow_client_core::shared_logic::invites::{
    INVITE_CODE_PART_LENGTH, INVITE_CODE_PARTS, LEGACY_INVITE_CODE_LENGTH, edited_invite_code,
    invite_code_caret, invite_code_parts, is_complete_invite_code, spoken_invite_code,
};
use mellow_client_core::shared_logic::server_settings::MAXIMUM_SERVER_NAME_LENGTH;
use mellow_client_core::{DownloadableFile, InviteCode};
use mellow_protocol::{IconCropQuery, InvitePreview};

use super::conversation_sheet::solid_lip;
use crate::components::{
    Button, ButtonColours, ButtonSize, ButtonVariant, IconButton, ModalDialog, ModalDialogEvent,
    bounds_recorder, focus_ring, icon, is_focus_visible, pebble_corners, remembered_bounds, shadow,
    with_type,
};
use crate::i18n::{Strings, strings};
use crate::interface_sounds::play_interface_sound;
use crate::messages::picture_for_box;
use crate::pictures::chosen_profile_image_animation;
use crate::session::Session;
use crate::settings::picture_crop::icon_crop_query;
use crate::settings::picture_crop_dialog::{
    ChosenPicture, CropKind, CropStage, open_crop_dialog, prepare_picture,
};
use crate::settings::picture_upload::{describe_read_problem, read_picture};
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_ADD_SERVER_BAND_GAP, COMPONENT_ADD_SERVER_BAND_HEIGHT,
    COMPONENT_ADD_SERVER_BUTTON_MIN_WIDTH, COMPONENT_ADD_SERVER_CARD_ICON_SIZE,
    COMPONENT_ADD_SERVER_CARD_LIP_HEIGHT, COMPONENT_ADD_SERVER_CARD_RADIUS,
    COMPONENT_ADD_SERVER_CLOSE_INSET, COMPONENT_ADD_SERVER_CODE_DASH_HEIGHT,
    COMPONENT_ADD_SERVER_CODE_DASH_WIDTH, COMPONENT_ADD_SERVER_CODE_GAP,
    COMPONENT_ADD_SERVER_CODE_HEIGHT, COMPONENT_ADD_SERVER_CODE_MIN_WIDTH,
    COMPONENT_ADD_SERVER_FIELD_HEIGHT, COMPONENT_ADD_SERVER_FIELD_INSET_HEIGHT,
    COMPONENT_ADD_SERVER_FIELD_PADDING_INLINE, COMPONENT_ADD_SERVER_FOCUS_RING_WIDTH,
    COMPONENT_ADD_SERVER_FOOTER_PADDING_BLOCK, COMPONENT_ADD_SERVER_FRAME_LIP_HEIGHT,
    COMPONENT_ADD_SERVER_FRAME_PADDING, COMPONENT_ADD_SERVER_FRAME_RADIUS,
    COMPONENT_ADD_SERVER_GEM_ICON_SIZE, COMPONENT_ADD_SERVER_GEM_SHADE_HEIGHT,
    COMPONENT_ADD_SERVER_GEM_SIZE, COMPONENT_ADD_SERVER_LABEL_INSET,
    COMPONENT_ADD_SERVER_NOTCH_HEIGHT, COMPONENT_ADD_SERVER_NOTCH_STAR_SIZE,
    COMPONENT_ADD_SERVER_NOTCH_WIDTH, COMPONENT_ADD_SERVER_PANEL_GAP,
    COMPONENT_ADD_SERVER_PANEL_PADDING, COMPONENT_ADD_SERVER_PANEL_RADIUS,
    COMPONENT_ADD_SERVER_PICKER_BORDER_WIDTH, COMPONENT_ADD_SERVER_PICKER_ICON_SIZE,
    COMPONENT_ADD_SERVER_PICKER_PLUS_ICON_SIZE, COMPONENT_ADD_SERVER_PICKER_PLUS_OFFSET,
    COMPONENT_ADD_SERVER_PICKER_PLUS_SIZE, COMPONENT_ADD_SERVER_PICKER_SIZE,
    COMPONENT_ADD_SERVER_PREVIEW_PADDING, COMPONENT_ADD_SERVER_PREVIEW_RADIUS,
    COMPONENT_ADD_SERVER_PREVIEW_WIDTH, COMPONENT_ADD_SERVER_ROW_DISC_SIZE,
    COMPONENT_ADD_SERVER_ROW_HEIGHT, COMPONENT_ADD_SERVER_RULE_WIDTH,
    COMPONENT_ADD_SERVER_SECTION_GAP, COMPONENT_ADD_SERVER_SEPARATOR_HEIGHT,
    COMPONENT_ADD_SERVER_SEPARATOR_WIDTH, COMPONENT_ADD_SERVER_SPARKLE_SIZE,
    COMPONENT_ADD_SERVER_SPARKLE_SMALL_SIZE, COMPONENT_ADD_SERVER_TAB_DISC_ICON_SIZE,
    COMPONENT_ADD_SERVER_TAB_DISC_LIP_HEIGHT, COMPONENT_ADD_SERVER_TAB_DISC_SIZE,
    COMPONENT_ADD_SERVER_TAB_GAP, COMPONENT_ADD_SERVER_TEMPLATE_GAP,
    COMPONENT_ADD_SERVER_TEMPLATE_LIP_HEIGHT, COMPONENT_ADD_SERVER_TEMPLATE_MIN_HEIGHT,
    COMPONENT_ADD_SERVER_TEMPLATE_PADDING_END, COMPONENT_ADD_SERVER_TEMPLATE_PADDING_START,
    COMPONENT_ADD_SERVER_TICKET_ICON_LIP_HEIGHT, COMPONENT_ADD_SERVER_TICKET_ICON_RADIUS,
    COMPONENT_ADD_SERVER_TICKET_ICON_SIZE, COMPONENT_ADD_SERVER_TICKET_NOTCH_RADIUS,
    COMPONENT_ADD_SERVER_TICKET_PADDING, COMPONENT_ADD_SERVER_TICKET_PERFORATION_INSET,
    COMPONENT_ADD_SERVER_TICKET_PERFORATION_WIDTH, COMPONENT_ADD_SERVER_TICKET_RADIUS,
    COMPONENT_ADD_SERVER_TICKET_STUB_WIDTH, COMPONENT_ADD_SERVER_TITLE_RULE_GAP,
    COMPONENT_ADD_SERVER_WIDTH, COMPONENT_BUTTON_ICON_SIZE, COMPONENT_CHANNEL_ROW_ICON_SIZE,
    COMPONENT_DIALOG_ERROR_GAP, COMPONENT_DIALOG_ERROR_ICON_SIZE, COMPONENT_DIALOG_MARGIN,
    COMPONENT_ICON_BUTTON_ICON_SPRING_RESPONSE, COMPONENT_STATUS_SIZE_SMALL,
    MOTION_DURATION_SPRING, MOTION_SPRING_SETTLE_DAMPING_RATIO, SIZE_HIT_WEB_MIN, SPACE_2XS,
    SPACE_3XS, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS, TYPE_BODY, TYPE_BODY_LG, TYPE_BODY_SM,
    TYPE_BUTTON, TYPE_CATEGORY, TYPE_CHANNEL_NAME, TYPE_HEADING_LG, TYPE_HEADING_MD,
    TYPE_HEADING_XL, TYPE_INVITE_CODE, ThemeTokens,
};
use crate::theme::{
    animation_duration, color, length, theme, token_pixel_scale, window_width_at_default_zoom,
};
use gpui_base::motion::{Spring, spring};

/// The starter templates (`server-templates.ts`), in the order listed; the first is chosen when
/// the dialog opens.
pub(super) const TEMPLATE_COUNT: usize = 5;
/// Long enough to type a code's last symbol and short enough to feel immediate.
const PREVIEW_DELAY: Duration = Duration::from_millis(250);
/// Below this frame width the preview goes under the form, as the web's flex wrap does.
const STACKED_FRAME_WIDTH: f32 = 640.0;
/// The notch's outline in its 64 × 18 box (`NOTCH_PATH` on the web): a dome on two fillets whose
/// tangents meet it, so it is one piece with the panel.
const NOTCH_BOX: (f32, f32) = (64.0, 18.0);
/// How far the notch reaches into the panel, so no seam shows between them.
const NOTCH_OVERLAP: f32 = 1.0;

/// Create or Join.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AddServerTab {
    Create,
    Join,
}

/// A picture cropped before its server exists: what is sent once it does, and what shows now.
struct ChosenIcon {
    bytes: Arc<Vec<u8>>,
    crop: IconCropQuery,
    preview: Arc<RenderImage>,
}

#[allow(clippy::struct_excessive_bools)] // Independent states of one dialog, as the web's.
pub(super) struct AddServerBody {
    pub(super) tab: AddServerTab,
    /// Join only when the instance keeps server creation to its administrators.
    pub(super) may_create: bool,
    pub(super) name: Entity<InputState>,
    code_parts: [Entity<InputState>; INVITE_CODE_PARTS],
    /// The code's symbols, as typed (case kept: older codes need it).
    pub(super) code: String,
    pub(super) template_index: usize,
    pub(super) is_busy: bool,
    /// The server exists but its icon was refused: only Close is left.
    pub(super) is_created_without_icon: bool,
    icon: Option<ChosenIcon>,
    crop: Option<(Entity<ModalDialog>, Entity<CropStage>, [Subscription; 2])>,
    is_opening_picture: bool,
    /// A picture that could not be opened, in words.
    picture_error: Option<String>,
    /// The server the typed code opens, or why it opens none, for the code it was asked for.
    preview: Option<(String, InvitePreview)>,
    preview_error: Option<(String, String)>,
    preview_generation: u64,
    pub(super) dialog: Option<WeakEntity<ModalDialog>>,
    tab_focus: [FocusHandle; 2],
    picker_focus: FocusHandle,
    template_focus: Vec<FocusHandle>,
    session: Entity<Session>,
    subscriptions: Vec<Subscription>,
}

/// A template's words, gem colour and glyph.
fn template_of(
    words: Strings,
    index: usize,
) -> (
    &'static str,
    &'static [crate::i18n::catalogue::CategoriesEntry],
) {
    let templates = words.add_server().templates();
    match index {
        0 => (templates.friends().name(), templates.friends().categories()),
        1 => (
            templates.community().name(),
            templates.community().categories(),
        ),
        2 => (
            templates.study_group().name(),
            templates.study_group().categories(),
        ),
        3 => (templates.gaming().name(), templates.gaming().categories()),
        _ => (templates.blank().name(), templates.blank().categories()),
    }
}

pub(super) fn template_categories(
    words: Strings,
    index: usize,
) -> &'static [crate::i18n::catalogue::CategoriesEntry] {
    template_of(words, index).1
}

fn template_gem(index: usize, tokens: &ThemeTokens) -> (IconName, Hsla, Hsla) {
    let ink = color(tokens.component_add_server_gem_icon);
    match index {
        0 => (
            IconName::Users,
            color(tokens.component_add_server_gem_friends),
            ink,
        ),
        1 => (
            IconName::Megaphone,
            color(tokens.component_add_server_gem_community),
            ink,
        ),
        2 => (
            IconName::BookOpen,
            color(tokens.component_add_server_gem_study_group),
            ink,
        ),
        3 => (
            IconName::GameController,
            color(tokens.component_add_server_gem_gaming),
            ink,
        ),
        _ => (
            IconName::Square,
            color(tokens.component_add_server_gem_blank),
            color(tokens.component_add_server_gem_blank_icon),
        ),
    }
}

/// "general, photos, plans": the channels a template brings, as its row describes it.
pub(super) fn template_channel_names(words: Strings, index: usize) -> String {
    template_of(words, index)
        .1
        .iter()
        .flat_map(|category| category.channels.iter().map(|channel| channel.name))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Where the notch's centre sits, from the panel's leading edge: under the middle of the open
/// tab, disc and word together.
#[must_use]
pub(super) fn notch_centre(tab: Bounds<Pixels>, panel: Bounds<Pixels>) -> f32 {
    f32::from(tab.origin.x + tab.size.width / 2.0 - panel.origin.x)
}

/// A soft overshoot for the recognised server's card: it lands, goes a touch past and settles.
fn little_bounce(progress: f32) -> f32 {
    const OVERSHOOT: f32 = 1.4;
    let t = progress - 1.0;
    1.0 + (OVERSHOOT + 1.0) * t.powi(3) + OVERSHOOT * t.powi(2)
}

/// A field's sunken top edge.
fn sunken_shadow(tokens: &ThemeTokens) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: color(tokens.component_add_server_field_inset),
        offset: point(px(0.0), px(COMPONENT_ADD_SERVER_FIELD_INSET_HEIGHT)),
        blur_radius: px(0.0),
        spread_radius: px(0.0),
        inset: true,
    }]
}

/// The ring all the way round a focused pill, bottom included (owner, 2026-12-08).
fn pill_focus_ring(tokens: &ThemeTokens) -> impl IntoElement {
    let width = COMPONENT_ADD_SERVER_FOCUS_RING_WIDTH;
    div()
        .absolute()
        .top(-length(width))
        .left(-length(width))
        .right(-length(width))
        .bottom(-length(width))
        .rounded_full()
        .border(length(width))
        .border_color(color(tokens.component_add_server_focus_ring))
}

/// A dotted rule of round dots, as the web's `border-bottom: 3px dotted`.
fn dotted_rule(colour: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let scale = token_pixel_scale(window);
            let diameter = COMPONENT_ADD_SERVER_RULE_WIDTH * scale;
            let mut x = 0.0;
            while x + diameter <= f32::from(bounds.size.width) {
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(bounds.origin.x + px(x), bounds.origin.y),
                            size(px(diameter), px(diameter)),
                        ),
                        colour,
                    )
                    .corner_radii(px(diameter / 2.0)),
                );
                x += 2.0 * diameter;
            }
        },
    )
    .w_full()
    .h(length(COMPONENT_ADD_SERVER_RULE_WIDTH))
}

/// The notch's outline, its box scaled to `bounds`.
fn notch_path(bounds: Bounds<Pixels>) -> PathBuilder {
    let scale = f32::from(bounds.size.width) / NOTCH_BOX.0;
    let at = |x: f32, y: f32| bounds.origin + point(px(x * scale), px(y * scale));
    let radius = px(20.0 * scale);
    let mut builder = PathBuilder::fill();
    builder.move_to(at(0.0, 18.0));
    builder.curve_to(at(14.0, 12.0), at(11.1, 18.0));
    builder.arc_to(point(radius, radius), px(0.0), false, true, at(50.0, 12.0));
    builder.curve_to(at(64.0, 18.0), at(52.9, 18.0));
    builder.close();
    builder
}

/// A four-point sparkle filling `bounds`.
fn sparkle_path(bounds: Bounds<Pixels>) -> PathBuilder {
    let side = f32::from(bounds.size.width);
    let at = |x: f32, y: f32| bounds.origin + point(px(x * side / 20.0), px(y * side / 20.0));
    let mut builder = PathBuilder::fill();
    builder.move_to(at(10.0, 0.0));
    builder.cubic_bezier_to(at(20.0, 10.0), at(11.0, 6.0), at(14.0, 9.0));
    builder.cubic_bezier_to(at(10.0, 20.0), at(14.0, 11.0), at(11.0, 14.0));
    builder.cubic_bezier_to(at(0.0, 10.0), at(9.0, 14.0), at(6.0, 11.0));
    builder.cubic_bezier_to(at(10.0, 0.0), at(6.0, 9.0), at(9.0, 6.0));
    builder.close();
    builder
}

fn painted(path: fn(Bounds<Pixels>) -> PathBuilder, colour: Hsla) -> gpui::Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            // A malformed path cannot come from these constants; drawing nothing is harmless.
            if let Ok(built) = path(bounds).build() {
                window.paint_path(built, colour);
            }
        },
    )
}

/// The pebble's corners at `side`.
fn pebble<E: gpui::Styled>(element: E, side: f32) -> E {
    let corners: Corners<f32> = pebble_corners(side);
    element
        .rounded_tl(length(corners.top_left))
        .rounded_tr(length(corners.top_right))
        .rounded_br(length(corners.bottom_right))
        .rounded_bl(length(corners.bottom_left))
}

impl AddServerBody {
    pub(super) fn new(
        tab: AddServerTab,
        may_create: bool,
        session: Entity<Session>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = strings(cx).add_server().preview_placeholder();
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .validate(|text, _| text.chars().count() <= MAXIMUM_SERVER_NAME_LENGTH)
        });
        let placeholders: Vec<String> = strings(cx)
            .add_server()
            .invite_code_placeholder()
            .split('-')
            .map(str::to_owned)
            .collect();
        let code_parts: [Entity<InputState>; INVITE_CODE_PARTS] = std::array::from_fn(|part| {
            let placeholder = placeholders.get(part).cloned().unwrap_or_default();
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        });
        let mut subscriptions = vec![cx.subscribe_in(
            &name,
            window,
            |body, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => body.submit(cx),
                _ => {}
            },
        )];
        for (part, state) in code_parts.iter().enumerate() {
            subscriptions.push(cx.subscribe_in(
                state,
                window,
                move |body, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => body.on_code_change(part, window, cx),
                    InputEvent::PressEnter { .. } => body.submit(cx),
                    _ => {}
                },
            ));
        }
        Self {
            tab: if may_create { tab } else { AddServerTab::Join },
            may_create,
            name,
            code_parts,
            code: String::new(),
            template_index: 0,
            is_busy: false,
            is_created_without_icon: false,
            icon: None,
            crop: None,
            is_opening_picture: false,
            picture_error: None,
            preview: None,
            preview_error: None,
            preview_generation: 0,
            dialog: None,
            tab_focus: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
            picker_focus: cx.focus_handle().tab_stop(true),
            template_focus: (0..TEMPLATE_COUNT)
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            session,
            subscriptions,
        }
    }

    /// Ties the body to the dialog around it: it draws the dialog's error and busy state.
    pub(super) fn attach(&mut self, dialog: &Entity<ModalDialog>, cx: &mut Context<Self>) {
        self.dialog = Some(dialog.downgrade());
        self.subscriptions
            .push(cx.observe(dialog, |_, _, cx| cx.notify()));
    }

    pub(super) fn can_submit(&self, cx: &App) -> bool {
        !self.is_busy
            && !self.is_created_without_icon
            && match self.tab {
                AddServerTab::Join => {
                    is_complete_invite_code(&self.code)
                        || self.code.chars().count() == LEGACY_INVITE_CODE_LENGTH
                }
                AddServerTab::Create => !self.name.read(cx).value().trim().is_empty(),
            }
    }

    /// The picture to send once the server exists, and its crop.
    pub(super) fn icon_to_send(&self) -> Option<(Vec<u8>, IconCropQuery)> {
        self.icon
            .as_ref()
            .map(|icon| (icon.bytes.as_ref().clone(), icon.crop))
    }

    /// Focuses the open tab's first field.
    pub(super) fn focus_field(&self, window: &mut Window, cx: &mut App) {
        match self.tab {
            AddServerTab::Create => self.name.update(cx, |input, cx| input.focus(window, cx)),
            AddServerTab::Join => {
                let (part, _) = invite_code_caret(self.code.len(), self.code.chars().count());
                self.code_parts[part].update(cx, |input, cx| input.focus(window, cx));
            }
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if !self.can_submit(cx) {
            return;
        }
        if let Some(dialog) = self.dialog.as_ref().and_then(WeakEntity::upgrade) {
            dialog.update(cx, ModalDialog::submit_now);
        }
    }

    fn close(&self, window: &mut Window, cx: &mut App) {
        if let Some(dialog) = self.dialog.as_ref().and_then(WeakEntity::upgrade) {
            dialog.update(cx, |dialog, cx| dialog.request_close(window, cx));
        }
    }

    pub(super) fn choose_tab(
        &mut self,
        tab: AddServerTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_busy || tab == self.tab || (tab == AddServerTab::Create && !self.may_create) {
            return;
        }
        play_interface_sound(InterfaceSound::Navigate, cx);
        self.tab = tab;
        cx.notify();
        let index = usize::from(tab == AddServerTab::Join);
        window.focus(&self.tab_focus[index], cx);
    }

    fn on_code_change(&mut self, part: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (typed, cursor) = {
            let state = self.code_parts[part].read(cx);
            let typed = state.value().to_string();
            let cursor = typed
                .get(..state.cursor())
                .map_or(typed.chars().count(), |before| before.chars().count());
            (typed, cursor)
        };
        let (symbols, caret) = edited_invite_code(&self.code, part, &typed, cursor);
        self.set_code(symbols, caret, window, cx);
    }

    /// Puts `symbols` back in the pills, the caret `caret` symbols in, and asks which server they
    /// open once they make a code.
    pub(super) fn set_code(
        &mut self,
        symbols: String,
        caret: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.code = symbols;
        let parts = invite_code_parts(&self.code);
        for (state, text) in self.code_parts.iter().zip(parts) {
            if state.read(cx).value().as_ref() != text {
                // `set_value` sends no `Change`: this is not typing.
                state.update(cx, |input, cx| input.set_value(text, window, cx));
            }
        }
        let (part, position) = invite_code_caret(caret, self.code.chars().count());
        self.code_parts[part].update(cx, |input, cx| {
            input.set_cursor_position(
                Position::new(0, u32::try_from(position).unwrap_or(0)),
                window,
                cx,
            );
        });
        self.ask_preview(cx);
        cx.notify();
    }

    fn on_code_key(
        &mut self,
        part: usize,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let (cursor, length) = {
            let state = self.code_parts[part].read(cx);
            (state.cursor(), state.value().len())
        };
        let part_start = part * INVITE_CODE_PART_LENGTH;
        match event.keystroke.key.as_str() {
            // Over the dash: the previous pill's last symbol goes.
            "backspace" if cursor == 0 && part > 0 => {
                cx.stop_propagation();
                let mut symbols: Vec<char> = self.code.chars().collect();
                if part_start <= symbols.len() {
                    symbols.remove(part_start - 1);
                }
                self.set_code(symbols.into_iter().collect(), part_start - 1, window, cx);
            }
            "left" if cursor == 0 && part > 0 => {
                cx.stop_propagation();
                self.set_code(self.code.clone(), part_start - 1, window, cx);
                let previous = &self.code_parts[part - 1];
                let end = previous.read(cx).value().chars().count();
                previous.update(cx, |input, cx| {
                    input.set_cursor_position(
                        Position::new(0, u32::try_from(end).unwrap_or(0)),
                        window,
                        cx,
                    );
                });
            }
            "right" if cursor == length && part + 1 < INVITE_CODE_PARTS => {
                let next = &self.code_parts[part + 1];
                if !next.read(cx).value().is_empty() {
                    cx.stop_propagation();
                    next.update(cx, |input, cx| {
                        input.set_cursor_position(Position::new(0, 0), window, cx);
                    });
                }
            }
            _ => {}
        }
    }

    /// Once the code is whole (or as long as an older code), the server it opens shows under it,
    /// a moment after the last symbol. A generation drops answers for a code typed over meanwhile.
    fn ask_preview(&mut self, cx: &mut Context<Self>) {
        self.preview_generation += 1;
        let generation = self.preview_generation;
        let symbols = self.code.clone();
        let is_complete = is_complete_invite_code(&symbols);
        if !is_complete && symbols.chars().count() != LEGACY_INVITE_CODE_LENGTH {
            return;
        }
        cx.spawn(async move |body, cx| {
            cx.background_executor().timer(PREVIEW_DELAY).await;
            let _ = body.update(cx, |body, cx| {
                if body.preview_generation != generation {
                    return;
                }
                let summary = strings(cx).add_server().preview_failed().to_owned();
                let answered = cx.entity().downgrade();
                body.session.update(cx, |session, cx| {
                    session.preview_invite(symbols.clone(), summary, cx, move |answer, cx| {
                        let _ = answered.update(cx, |body, cx| {
                            if body.preview_generation != generation {
                                return;
                            }
                            match answer {
                                Ok(preview) => {
                                    body.preview = Some((symbols, preview));
                                    play_interface_sound(InterfaceSound::SwitchOn, cx);
                                }
                                // An older code's length is also a new code half typed: only a
                                // whole one is called wrong.
                                Err(message) if is_complete => {
                                    body.preview_error = Some((symbols, message));
                                    play_interface_sound(InterfaceSound::Error, cx);
                                }
                                Err(_) => {}
                            }
                            cx.notify();
                        });
                    });
                });
            });
        })
        .detach();
    }

    fn choose_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy || self.is_opening_picture || self.crop.is_some() {
            return;
        }
        self.is_opening_picture = true;
        self.picture_error = None;
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let window_handle = window.window_handle();
        cx.spawn(async move |body, cx| {
            let path: Option<PathBuf> = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(error)) => {
                    tracing::warn!(%error, "the file picker failed");
                    None
                }
            };
            let Some(path) = path else {
                let _ = body.update(cx, |body, cx| {
                    body.is_opening_picture = false;
                    cx.notify();
                });
                return;
            };
            let prepared = cx
                .background_spawn(async move { read_picture(&path).and_then(prepare_picture) })
                .await;
            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = body.update(cx, |body, cx| {
                    body.is_opening_picture = false;
                    match prepared {
                        Ok(picture) => body.open_crop(picture, window, cx),
                        Err(problem) => {
                            body.picture_error = Some(describe_read_problem(
                                &problem,
                                strings(cx).icon_editor().change_failed(),
                                cx,
                            ));
                            play_interface_sound(InterfaceSound::Error, cx);
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn open_crop(&mut self, picture: ChosenPicture, window: &mut Window, cx: &mut Context<Self>) {
        let bytes = Arc::clone(&picture.bytes);
        let (dialog, stage, enter) = open_crop_dialog(picture, CropKind::ServerIcon, window, cx);
        let kept_stage = stage.clone();
        let subscription = cx.subscribe_in(
            &dialog,
            window,
            move |body, dialog, event: &ModalDialogEvent, window, cx| {
                if event == &ModalDialogEvent::Submitted {
                    let side = COMPONENT_ADD_SERVER_PICKER_SIZE * window.scale_factor();
                    let (preview, crop) = {
                        let stage = kept_stage.read(cx);
                        (
                            stage.cropped_still_picture(side),
                            icon_crop_query(stage.crop_to_send()),
                        )
                    };
                    if let Some(preview) = preview {
                        body.forget_icon(cx);
                        body.icon = Some(ChosenIcon {
                            bytes: Arc::clone(&bytes),
                            crop,
                            preview: Arc::new(preview),
                        });
                    }
                    dialog.update(cx, |dialog, cx| dialog.request_close(window, cx));
                    return;
                }
                body.crop = None;
                window.focus(&body.picker_focus, cx);
                cx.notify();
            },
        );
        self.crop = Some((dialog, stage, [subscription, enter]));
        cx.notify();
    }

    /// Frees the chosen picture's tiles.
    fn forget_icon(&mut self, cx: &mut App) {
        if let Some(icon) = self.icon.take() {
            let preview = icon.preview;
            cx.defer(move |cx| cx.drop_image(preview, None));
        }
    }

    /// The crop dialog, drawn over this one while a picture is being framed.
    pub(super) fn crop_dialog(&self) -> Option<Entity<ModalDialog>> {
        self.crop.as_ref().map(|(dialog, _, _)| dialog.clone())
    }
}

impl Render for AddServerBody {
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme(cx);
        let width = COMPONENT_ADD_SERVER_WIDTH
            .min(window_width_at_default_zoom(window) - 2.0 * COMPONENT_DIALOG_MARGIN);
        let is_stacked = width < STACKED_FRAME_WIDTH;
        let (dialog_error, is_dialog_busy) = self
            .dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .map_or((None, false), |dialog| {
                let dialog = dialog.read(cx);
                (dialog.error_message().cloned(), dialog.is_busy())
            });
        let is_busy = self.is_busy || is_dialog_busy;

        let panel_bounds = remembered_bounds(&"add-server-panel".into(), window, cx);
        let band = self.render_band(window, cx);
        let content = match self.tab {
            AddServerTab::Create => self.render_create(is_stacked, window, cx),
            AddServerTab::Join => self.render_join(is_stacked, window, cx),
        };
        let error = dialog_error
            .map(|error| error.to_string())
            .or_else(|| {
                (self.tab == AddServerTab::Create)
                    .then(|| self.picture_error.clone())
                    .flatten()
            })
            .or_else(|| {
                (self.tab == AddServerTab::Join)
                    .then(|| {
                        self.preview_error
                            .as_ref()
                            .filter(|(symbols, _)| *symbols == self.code)
                            .map(|(_, message)| message.clone())
                    })
                    .flatten()
            });
        let panel = div()
            .id("add-server-panel")
            .role(Role::TabPanel)
            .relative()
            .flex()
            .flex_col()
            .rounded(length(COMPONENT_ADD_SERVER_PANEL_RADIUS))
            .bg(color(tokens.component_add_server_panel_background))
            .child(bounds_recorder(panel_bounds.clone()))
            .child(
                painted(sparkle_path, color(tokens.component_add_server_panel_star))
                    .absolute()
                    .left(length(SPACE_MD))
                    .bottom(length(SPACE_LG * 2.0))
                    .size(length(COMPONENT_ADD_SERVER_SPARKLE_SIZE)),
            )
            .child(
                painted(sparkle_path, color(tokens.component_add_server_panel_star))
                    .absolute()
                    .right(length(SPACE_SM))
                    .bottom(length(SPACE_LG * 4.0))
                    .size(length(COMPONENT_ADD_SERVER_SPARKLE_SMALL_SIZE)),
            )
            .children(self.render_notch(&panel_bounds, window, cx))
            .child(
                div()
                    .p(length(COMPONENT_ADD_SERVER_PANEL_PADDING))
                    .flex()
                    .flex_col()
                    .child(content)
                    .when_some(error, |panel, error| {
                        panel.child(
                            with_type(div(), TYPE_BODY)
                                .id("add-server-error")
                                .mt(length(SPACE_MD))
                                .flex()
                                .gap(length(COMPONENT_DIALOG_ERROR_GAP))
                                .text_color(color(tokens.component_dialog_error_text))
                                .child(icon(
                                    IconName::WarningCircle,
                                    COMPONENT_DIALOG_ERROR_ICON_SIZE,
                                    color(tokens.component_dialog_error_text),
                                ))
                                .child(div().flex_1().min_w_0().child(error)),
                        )
                    }),
            );
        let footer = self.render_footer(is_busy, is_stacked, cx);
        div()
            .w(length(width))
            // Room for the frame's lip, which the dialog's scrolling content would clip.
            .pb(length(COMPONENT_ADD_SERVER_FRAME_LIP_HEIGHT))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px(length(COMPONENT_ADD_SERVER_FRAME_PADDING))
                    .pb(length(COMPONENT_ADD_SERVER_FRAME_PADDING))
                    .rounded(length(COMPONENT_ADD_SERVER_FRAME_RADIUS))
                    .bg(color(tokens.component_add_server_frame_background))
                    .text_color(color(tokens.component_dialog_body_text))
                    .shadow({
                        let mut layers = solid_lip(
                            color(tokens.component_add_server_frame_lip),
                            COMPONENT_ADD_SERVER_FRAME_LIP_HEIGHT,
                            window,
                        );
                        layers.extend(shadow(tokens.elevation_high));
                        layers
                    })
                    .child(band)
                    .child(panel)
                    .child(footer),
            )
            .children(self.crop_dialog())
    }
}

impl AddServerBody {
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_band(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tokens = theme(cx);
        let words = strings(cx).add_server();
        let mut tabs: Vec<AnyElement> = Vec::new();
        let candidates: Vec<(AddServerTab, &'static str, IconName)> = if self.may_create {
            vec![
                (AddServerTab::Create, words.create(), IconName::Plus),
                (AddServerTab::Join, words.join(), IconName::SignIn),
            ]
        } else {
            vec![(AddServerTab::Join, words.join(), IconName::SignIn)]
        };
        let tab_count = candidates.len();
        for (position, (candidate, label, glyph)) in candidates.into_iter().enumerate() {
            let index = usize::from(candidate == AddServerTab::Join);
            let is_selected = candidate == self.tab;
            let focus = self.tab_focus[index].clone().tab_stop(is_selected);
            let tab_id: gpui::ElementId = ("add-server-tab", index).into();
            let bounds = remembered_bounds(&tab_id, window, cx);
            let is_ring_shown = is_focus_visible(&focus, window);
            if position > 0 {
                tabs.push(
                    div()
                        .flex_none()
                        .w(length(COMPONENT_ADD_SERVER_SEPARATOR_WIDTH))
                        .h(length(COMPONENT_ADD_SERVER_SEPARATOR_HEIGHT))
                        .rounded_full()
                        .bg(color(tokens.component_add_server_rule))
                        .into_any_element(),
                );
            }
            let (text, disc, ink) = if is_selected {
                (
                    tokens.component_add_server_tab_text_selected,
                    tokens.component_add_server_tab_disc_background_selected,
                    tokens.component_add_server_tab_disc_icon_selected,
                )
            } else {
                (
                    tokens.component_add_server_tab_text,
                    tokens.component_add_server_tab_disc_background,
                    tokens.component_add_server_tab_disc_icon,
                )
            };
            tabs.push(
                with_type(div(), TYPE_HEADING_LG)
                    .id(tab_id)
                    .role(Role::Tab)
                    .aria_label(SharedString::from(label))
                    .aria_selected(is_selected)
                    .aria_position_in_set(position + 1)
                    .aria_size_of_set(tab_count)
                    .track_focus(&focus)
                    .relative()
                    .flex()
                    .items_center()
                    .gap(length(COMPONENT_ADD_SERVER_TAB_GAP))
                    .min_h(length(SIZE_HIT_WEB_MIN))
                    .px(length(SPACE_2XS))
                    .rounded_full()
                    .cursor_pointer()
                    .text_color(color(text))
                    .when(!is_selected, |tab| {
                        tab.hover(|tab| {
                            tab.text_color(color(tokens.component_add_server_tab_text_hover))
                        })
                    })
                    .on_click(cx.listener(move |body, _, window, cx| {
                        play_interface_sound(InterfaceSound::Press, cx);
                        body.choose_tab(candidate, window, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(length(COMPONENT_ADD_SERVER_TAB_DISC_SIZE))
                            .rounded_full()
                            .bg(color(disc))
                            .when(is_selected, |disc| {
                                disc.shadow(solid_lip(
                                    color(tokens.component_add_server_tab_disc_lip),
                                    COMPONENT_ADD_SERVER_TAB_DISC_LIP_HEIGHT,
                                    window,
                                ))
                            })
                            .child(icon(
                                glyph,
                                COMPONENT_ADD_SERVER_TAB_DISC_ICON_SIZE,
                                color(ink),
                            )),
                    )
                    .child(label)
                    .child(bounds_recorder(bounds))
                    .when(is_ring_shown, |tab| {
                        tab.child(focus_ring(SIZE_HIT_WEB_MIN / 2.0, cx))
                    })
                    .into_any_element(),
            );
        }
        let close_label = strings(cx).common().close();
        let may_create = self.may_create;
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .min_h(length(COMPONENT_ADD_SERVER_BAND_HEIGHT))
            .px(length(SIZE_HIT_WEB_MIN + COMPONENT_ADD_SERVER_CLOSE_INSET))
            .child(
                div()
                    .id("add-server-tabs")
                    .role(Role::TabList)
                    .aria_label(SharedString::from(strings(cx).rail().add_server()))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap_x(length(COMPONENT_ADD_SERVER_BAND_GAP))
                    .on_key_down(cx.listener(move |body, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.modifiers.modified() || !may_create {
                            return;
                        }
                        let next = match event.keystroke.key.as_str() {
                            "left" | "right" => Some(if body.tab == AddServerTab::Create {
                                AddServerTab::Join
                            } else {
                                AddServerTab::Create
                            }),
                            "home" => Some(AddServerTab::Create),
                            "end" => Some(AddServerTab::Join),
                            _ => None,
                        };
                        if let Some(next) = next {
                            cx.stop_propagation();
                            body.choose_tab(next, window, cx);
                        }
                    }))
                    .children(tabs),
            )
            .child(
                div()
                    .absolute()
                    .right(length(COMPONENT_ADD_SERVER_CLOSE_INSET))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .child(
                        IconButton::close("add-server-close", close_label)
                            .sizes(SIZE_HIT_WEB_MIN, COMPONENT_BUTTON_ICON_SIZE)
                            .on_click({
                                let body = cx.entity().downgrade();
                                move |window, cx| {
                                    let _ = body.update(cx, |body, cx| body.close(window, cx));
                                }
                            }),
                    ),
            )
            .into_any_element()
    }

    /// The notch and its star, under the middle of the open tab, springing across on a change.
    fn render_notch(
        &self,
        panel_bounds: &Entity<Option<Bounds<Pixels>>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let tokens = theme(cx);
        let index = usize::from(self.tab == AddServerTab::Join);
        let tab_bounds = remembered_bounds(&("add-server-tab", index).into(), window, cx);
        let (tab, panel) = (*tab_bounds.read(cx)).zip(*panel_bounds.read(cx))?;
        let scale = token_pixel_scale(window);
        // In token pixels, as the lengths below are.
        let target = notch_centre(tab, panel) / scale;
        // The first placement lands at once (a spring starts where it is first asked to be);
        // reduced motion makes every move instant.
        let centre = spring(
            "add-server-notch",
            target,
            Spring::new(animation_duration(MOTION_DURATION_SPRING, cx))
                .with_damping(MOTION_SPRING_SETTLE_DAMPING_RATIO),
            window,
            cx,
        );
        let width = COMPONENT_ADD_SERVER_NOTCH_WIDTH;
        let height = COMPONENT_ADD_SERVER_NOTCH_HEIGHT;
        let star = COMPONENT_ADD_SERVER_NOTCH_STAR_SIZE;
        Some(
            div()
                .absolute()
                .top(length(NOTCH_OVERLAP - height))
                .left(length(centre - width / 2.0))
                .w(length(width))
                .h(length(height))
                .child(
                    painted(
                        notch_path,
                        color(tokens.component_add_server_panel_background),
                    )
                    .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .top(length(height * 3.0 / NOTCH_BOX.1))
                        .left(length((width - star) / 2.0))
                        .child(icon(
                            IconName::Star,
                            star,
                            color(tokens.component_add_server_notch_star),
                        )),
                )
                .into_any_element(),
        )
    }

    fn render_title(&self, cx: &App) -> impl IntoElement {
        let tokens = theme(cx);
        let words = strings(cx).add_server();
        let (title, lead) = match self.tab {
            AddServerTab::Create => (words.create_heading(), words.create_subtitle()),
            AddServerTab::Join => (words.join_heading(), words.join_subtitle()),
        };
        div()
            .flex()
            .flex_col()
            .child(
                with_type(div(), TYPE_HEADING_XL)
                    .pb(length(COMPONENT_ADD_SERVER_TITLE_RULE_GAP))
                    .text_color(color(tokens.component_dialog_title_text))
                    .child(title),
            )
            .child(dotted_rule(color(tokens.component_add_server_rule)))
            .child(
                with_type(div(), TYPE_BODY)
                    .mt(length(SPACE_XS))
                    .mb(length(COMPONENT_ADD_SERVER_SECTION_GAP))
                    .text_color(color(tokens.color_text_muted))
                    .child(lead),
            )
    }

    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_create(
        &mut self,
        is_stacked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let words = catalogue.add_server();
        let name_value = self.name.read(cx).value().to_string();
        let is_name_focused = self.name.read(cx).focus_handle(cx).is_focused(window);
        let picker = self.render_picker(window, cx);
        let name_field = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(length(SPACE_3XS))
            .child(
                div()
                    .mx(length(COMPONENT_ADD_SERVER_LABEL_INSET))
                    .flex()
                    .flex_wrap()
                    .items_baseline()
                    .justify_between()
                    .gap_x(length(SPACE_XS))
                    .child(
                        with_type(div(), TYPE_BUTTON)
                            .text_color(color(tokens.component_add_server_label_text))
                            .child(words.server_name()),
                    )
                    .child(
                        with_type(div(), TYPE_BODY_SM)
                            .text_color(color(tokens.component_add_server_counter_text))
                            .child(words.name_length(
                                i64::try_from(name_value.chars().count()).unwrap_or(0),
                                i64::try_from(MAXIMUM_SERVER_NAME_LENGTH).unwrap_or(0),
                            )),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .h(length(COMPONENT_ADD_SERVER_FIELD_HEIGHT))
                    .px(length(COMPONENT_ADD_SERVER_FIELD_PADDING_INLINE))
                    .rounded_full()
                    .bg(color(tokens.component_add_server_field_background))
                    .shadow(sunken_shadow(tokens))
                    .child(
                        div().flex_1().min_w_0().child(
                            with_type(Input::new(&self.name), TYPE_BODY_LG)
                                .px_0()
                                .text_color(color(tokens.component_add_server_field_text))
                                .appearance(false)
                                .readonly(self.is_busy || self.is_created_without_icon)
                                .aria_label(SharedString::from(words.server_name())),
                        ),
                    )
                    .when(is_name_focused, |field| {
                        field.child(pill_focus_ring(tokens))
                    }),
            );
        let id_row = div()
            .flex()
            .items_end()
            .gap(length(SPACE_SM))
            .child(picker)
            .child(name_field);

        let options: Vec<AnyElement> = (0..TEMPLATE_COUNT)
            .map(|index| self.render_template(index, window, cx))
            .collect();
        let templates = div()
            .mt(length(COMPONENT_ADD_SERVER_SECTION_GAP))
            .flex()
            .flex_col()
            .child(
                with_type(div(), TYPE_BUTTON)
                    .mb(length(SPACE_XS))
                    .ml(length(COMPONENT_ADD_SERVER_LABEL_INSET))
                    .text_color(color(tokens.component_add_server_label_text))
                    .child(words.start_with()),
            )
            .child(
                div()
                    .id("add-server-templates")
                    .role(Role::RadioGroup)
                    .aria_label(SharedString::from(words.start_with()))
                    .grid()
                    .grid_cols(if is_stacked { 1 } else { 2 })
                    .gap(length(COMPONENT_ADD_SERVER_TEMPLATE_GAP))
                    .children(options),
            );
        let form = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(self.render_title(cx))
            .child(id_row)
            .child(templates);
        let preview = self.render_preview(&name_value, window, cx);
        div()
            .flex()
            .when(is_stacked, gpui::Styled::flex_col)
            .gap(length(COMPONENT_ADD_SERVER_PANEL_GAP))
            .child(form)
            .child(
                div()
                    .when(!is_stacked, |column| {
                        column.w(length(COMPONENT_ADD_SERVER_PREVIEW_WIDTH))
                    })
                    .flex_none()
                    .child(preview),
            )
            .into_any_element()
    }

    fn render_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tokens = theme(cx);
        let words = strings(cx).icon_editor();
        let side = COMPONENT_ADD_SERVER_PICKER_SIZE;
        let is_ring_shown = is_focus_visible(&self.picker_focus, window);
        let corners = pebble_corners(side);
        let plus = COMPONENT_ADD_SERVER_PICKER_PLUS_SIZE;
        let offset = COMPONENT_ADD_SERVER_PICKER_PLUS_OFFSET;
        let corner_disc = |background: Hsla, ink: Hsla, glyph: IconName| {
            div()
                .absolute()
                .right(-length(offset))
                .bottom(-length(offset / 1.5))
                .flex()
                .items_center()
                .justify_center()
                .size(length(plus))
                .rounded_full()
                .bg(background)
                .border(length(COMPONENT_ADD_SERVER_FOCUS_RING_WIDTH))
                .border_color(color(tokens.component_add_server_panel_background))
                .child(icon(glyph, COMPONENT_ADD_SERVER_PICKER_PLUS_ICON_SIZE, ink))
        };
        let tile = pebble(div(), side)
            .id("add-server-picker")
            .role(Role::Button)
            .aria_label(SharedString::from(words.upload()))
            .track_focus(&self.picker_focus)
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .size(length(side))
            .bg(color(tokens.component_add_server_picker_background))
            .border(length(COMPONENT_ADD_SERVER_PICKER_BORDER_WIDTH))
            .border_color(color(tokens.component_add_server_picker_border))
            .when(self.icon.is_none(), gpui::Styled::border_dashed)
            .cursor_pointer()
            .on_click(cx.listener(|body, _, window, cx| {
                play_interface_sound(InterfaceSound::Press, cx);
                body.choose_picture(window, cx);
            }))
            .map(|tile| match &self.icon {
                Some(chosen) => tile.child(
                    img(Arc::clone(&chosen.preview))
                        .size_full()
                        .rounded_tl(length(corners.top_left))
                        .rounded_tr(length(corners.top_right))
                        .rounded_br(length(corners.bottom_right))
                        .rounded_bl(length(corners.bottom_left)),
                ),
                None => tile.child(icon(
                    IconName::Camera,
                    COMPONENT_ADD_SERVER_PICKER_ICON_SIZE,
                    color(tokens.component_add_server_picker_icon),
                )),
            })
            .when(is_ring_shown, |tile| tile.child(focus_ring(side / 2.0, cx)));
        let disc = if self.icon.is_some() {
            corner_disc(
                color(tokens.component_add_server_cancel_background),
                color(tokens.component_add_server_cancel_text),
                IconName::X,
            )
            .id("add-server-picker-remove")
            .role(Role::Button)
            .aria_label(SharedString::from(words.remove()))
            .cursor_pointer()
            .on_click(cx.listener(|body, _, window, cx| {
                play_interface_sound(InterfaceSound::Press, cx);
                body.forget_icon(cx);
                window.focus(&body.picker_focus, cx);
                cx.notify();
            }))
            .into_any_element()
        } else {
            corner_disc(
                color(tokens.color_accent_fill),
                color(tokens.color_text_on_accent),
                IconName::Plus,
            )
            .shadow(solid_lip(
                color(tokens.component_add_server_tab_disc_lip),
                COMPONENT_ADD_SERVER_TAB_DISC_LIP_HEIGHT,
                window,
            ))
            .into_any_element()
        };
        div()
            .relative()
            .flex_none()
            .child(tile)
            .child(disc)
            .into_any_element()
    }

    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_template(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let (name, _) = template_of(catalogue, index);
        let description = template_channel_names(catalogue, index);
        let is_chosen = self.template_index == index;
        let focus = self.template_focus[index].clone();
        let is_ring_shown = is_focus_visible(&focus, window);
        let (glyph, gem, ink) = template_gem(index, tokens);
        let (background, lip, name_colour, description_colour) = if is_chosen {
            (
                tokens.component_add_server_template_background_selected,
                tokens.component_add_server_template_lip_selected,
                tokens.component_add_server_template_name_selected,
                tokens.component_add_server_template_description_selected,
            )
        } else {
            (
                tokens.component_add_server_template_background,
                tokens.component_add_server_template_lip,
                tokens.component_add_server_template_name,
                tokens.component_add_server_template_description,
            )
        };
        let height = COMPONENT_ADD_SERVER_TEMPLATE_MIN_HEIGHT;
        let is_last_alone = index == TEMPLATE_COUNT - 1 && TEMPLATE_COUNT % 2 == 1;
        div()
            .id(("add-server-template", index))
            .role(Role::RadioButton)
            .aria_label(SharedString::from(format!("{name}, {description}")))
            .aria_toggled(if is_chosen {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
            .track_focus(&focus)
            .relative()
            // The last of an odd count takes the whole row, so no row has a hole.
            .when(is_last_alone, gpui::Styled::col_span_full)
            .flex()
            .items_center()
            .gap(length(SPACE_XS))
            .min_h(length(height))
            .py(length(SPACE_XS))
            .pl(length(COMPONENT_ADD_SERVER_TEMPLATE_PADDING_START))
            .pr(length(COMPONENT_ADD_SERVER_TEMPLATE_PADDING_END))
            .rounded_full()
            .bg(color(background))
            .when(!is_chosen, |row| {
                row.hover(|row| {
                    row.bg(color(tokens.component_add_server_template_background_hover))
                })
            })
            .shadow(solid_lip(
                color(lip),
                COMPONENT_ADD_SERVER_TEMPLATE_LIP_HEIGHT,
                window,
            ))
            .cursor_pointer()
            .on_click(cx.listener(move |body, _, _, cx| {
                if body.is_busy || body.is_created_without_icon {
                    return;
                }
                play_interface_sound(InterfaceSound::Press, cx);
                body.template_index = index;
                cx.notify();
            }))
            .on_key_down(cx.listener(move |body, event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let next = match event.keystroke.key.as_str() {
                    "right" | "down" => Some((index + 1) % TEMPLATE_COUNT),
                    "left" | "up" => Some((index + TEMPLATE_COUNT - 1) % TEMPLATE_COUNT),
                    _ => None,
                };
                if let Some(next) = next {
                    cx.stop_propagation();
                    if !body.is_busy {
                        play_interface_sound(InterfaceSound::Press, cx);
                        body.template_index = next;
                    }
                    window.focus(&body.template_focus[next], cx);
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(length(COMPONENT_ADD_SERVER_GEM_SIZE))
                    .rounded_full()
                    .bg(gem)
                    .shadow(vec![BoxShadow {
                        color: color(tokens.component_add_server_gem_shade),
                        offset: point(px(0.0), px(-COMPONENT_ADD_SERVER_GEM_SHADE_HEIGHT)),
                        blur_radius: px(0.0),
                        spread_radius: px(0.0),
                        inset: true,
                    }])
                    .child(icon(glyph, COMPONENT_ADD_SERVER_GEM_ICON_SIZE, ink)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        with_type(div(), TYPE_HEADING_MD)
                            .text_color(color(name_colour))
                            .child(name),
                    )
                    .child(
                        with_type(div(), TYPE_BODY_SM)
                            .text_color(color(description_colour))
                            .child(description),
                    ),
            )
            .when(is_ring_shown, |row| row.child(focus_ring(height / 2.0, cx)))
            .into_any_element()
    }

    /// The live preview: the server's card and its channels as the channel list draws them, the
    /// first one open. A long name wraps; nothing is cut.
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_preview(&self, name: &str, window: &mut Window, cx: &App) -> AnyElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let words = catalogue.add_server();
        let shown_name = if name.trim().is_empty() {
            words.preview_placeholder().to_owned()
        } else {
            name.trim().to_owned()
        };
        let caption = |text: &str| {
            with_type(div(), TYPE_CATEGORY)
                .flex()
                .items_center()
                .gap(length(SPACE_2XS))
                .px(length(SPACE_2XS))
                .text_color(color(tokens.component_add_server_preview_caption))
                .child(text.to_owned())
                .child(
                    div()
                        .flex_1()
                        .min_w(length(SPACE_MD))
                        .child(dotted_rule(color(tokens.component_add_server_rule))),
                )
        };
        let icon_side = COMPONENT_ADD_SERVER_CARD_ICON_SIZE;
        let server_icon = pebble(div(), icon_side)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .size(length(icon_side))
            .bg(color(tokens.component_add_server_card_icon))
            .map(|tile| match &self.icon {
                // Its own corners: GPUI clips the tile's children to a rectangle.
                Some(chosen) => tile.child(pebble(
                    img(Arc::clone(&chosen.preview)).size_full(),
                    icon_side,
                )),
                None => tile.child(
                    with_type(div(), TYPE_HEADING_MD)
                        .text_color(color(tokens.component_add_server_card_icon_text))
                        .child(server_initials(&shown_name)),
                ),
            });
        let mut rows: Vec<AnyElement> = Vec::new();
        for (category_index, category) in template_categories(catalogue, self.template_index)
            .iter()
            .enumerate()
        {
            rows.push(
                caption(category.name)
                    .mt(length(SPACE_SM))
                    .mb(length(SPACE_3XS))
                    .into_any_element(),
            );
            for (channel_index, channel) in category.channels.iter().enumerate() {
                let is_open = category_index == 0 && channel_index == 0;
                rows.push(
                    with_type(div(), TYPE_CHANNEL_NAME)
                        .my(length(SPACE_3XS))
                        .flex()
                        .items_center()
                        .gap(length(SPACE_XS))
                        .min_h(length(COMPONENT_ADD_SERVER_ROW_HEIGHT))
                        .py(length(SPACE_3XS))
                        .pl(length(SPACE_3XS))
                        .pr(length(SPACE_SM))
                        .rounded_full()
                        .map(|row| {
                            if is_open {
                                row.bg(color(tokens.component_add_server_row_background_selected))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(
                                        tokens.component_add_server_row_text_selected,
                                    ))
                                    .shadow(solid_lip(
                                        color(tokens.component_add_server_row_lip_selected),
                                        COMPONENT_ADD_SERVER_CARD_LIP_HEIGHT,
                                        window,
                                    ))
                            } else {
                                row.text_color(color(tokens.component_add_server_row_text))
                            }
                        })
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(length(COMPONENT_ADD_SERVER_ROW_DISC_SIZE))
                                .rounded_full()
                                .bg(color(if is_open {
                                    tokens.component_add_server_row_disc_selected
                                } else {
                                    tokens.component_add_server_row_disc
                                }))
                                .child(icon(
                                    IconName::Hash,
                                    COMPONENT_CHANNEL_ROW_ICON_SIZE,
                                    color(if is_open {
                                        tokens.component_add_server_row_text_selected
                                    } else {
                                        tokens.component_add_server_row_text
                                    }),
                                )),
                        )
                        .child(div().min_w_0().child(channel.name))
                        .into_any_element(),
                );
            }
        }
        div()
            .flex()
            .flex_col()
            .rounded(length(COMPONENT_ADD_SERVER_PREVIEW_RADIUS))
            .bg(color(tokens.component_add_server_preview_background))
            .p(length(COMPONENT_ADD_SERVER_PREVIEW_PADDING))
            .child(caption(words.preview()).mb(length(SPACE_XS)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(length(SPACE_XS))
                    .p(length(SPACE_XS))
                    .rounded(length(COMPONENT_ADD_SERVER_CARD_RADIUS))
                    .bg(color(tokens.component_add_server_card_background))
                    .shadow(solid_lip(
                        color(tokens.component_add_server_card_lip),
                        COMPONENT_ADD_SERVER_CARD_LIP_HEIGHT,
                        window,
                    ))
                    .child(server_icon)
                    .child(
                        with_type(div(), TYPE_HEADING_MD)
                            .flex_1()
                            .min_w_0()
                            .text_color(color(tokens.color_text_heading))
                            .child(shown_name),
                    ),
            )
            .children(rows)
            .into_any_element()
    }

    fn render_join(
        &mut self,
        is_stacked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        // Narrow: the pills share the row and their symbols shrink, so none goes alone below.
        let code_type = if is_stacked {
            TYPE_HEADING_LG
        } else {
            TYPE_INVITE_CODE
        };
        let words = strings(cx).add_server();
        let mut pills: Vec<AnyElement> = Vec::new();
        for part in 0..INVITE_CODE_PARTS {
            if part > 0 {
                pills.push(
                    div()
                        .flex_none()
                        .w(length(COMPONENT_ADD_SERVER_CODE_DASH_WIDTH))
                        .h(length(COMPONENT_ADD_SERVER_CODE_DASH_HEIGHT))
                        .rounded_full()
                        .bg(color(tokens.component_add_server_rule))
                        .into_any_element(),
                );
            }
            let state = &self.code_parts[part];
            let is_focused = state.read(cx).focus_handle(cx).is_focused(window);
            pills.push(
                div()
                    .id(("add-server-code", part))
                    .relative()
                    .flex()
                    .items_center()
                    .map(|pill| {
                        if is_stacked {
                            pill.flex_1().min_w_0().px(length(SPACE_SM))
                        } else {
                            pill.w(length(COMPONENT_ADD_SERVER_CODE_MIN_WIDTH))
                                .px(length(SPACE_MD))
                        }
                    })
                    .h(length(COMPONENT_ADD_SERVER_CODE_HEIGHT))
                    .rounded_full()
                    .bg(color(tokens.component_add_server_field_background))
                    .shadow(sunken_shadow(tokens))
                    .capture_key_down(cx.listener(move |body, event: &KeyDownEvent, window, cx| {
                        body.on_code_key(part, event, window, cx);
                    }))
                    .child(
                        div().flex_1().min_w_0().child(
                            with_type(Input::new(state), code_type)
                                .px_0()
                                .text_color(color(tokens.component_add_server_field_text))
                                .appearance(false)
                                .readonly(self.is_busy)
                                .aria_label(SharedString::from(words.code_part(
                                    i64::try_from(part + 1).unwrap_or(0),
                                    i64::try_from(INVITE_CODE_PARTS).unwrap_or(0),
                                ))),
                        ),
                    )
                    .when(is_focused, |pill| pill.child(pill_focus_ring(tokens)))
                    .into_any_element(),
            );
        }
        let found = self
            .preview
            .as_ref()
            .filter(|(symbols, _)| *symbols == self.code)
            .map(|(symbols, preview)| Self::render_found(symbols, preview, window, cx));
        div()
            .flex()
            .flex_col()
            .child(self.render_title(cx))
            .child(
                div()
                    .id("add-server-code")
                    .role(Role::Group)
                    .aria_label(SharedString::from(words.invite_code()))
                    .flex()
                    .when(!is_stacked, gpui::Styled::flex_wrap)
                    .items_center()
                    .justify_center()
                    .gap(length(COMPONENT_ADD_SERVER_CODE_GAP))
                    .children(pills),
            )
            .children(found)
            .into_any_element()
    }

    /// The server a recognised code opens as an admission ticket (owner's mockup C1,
    /// 2026-12-08): the apricot stub holding its icon, a dotted perforation between two notches,
    /// the code printed as the ticket's number. It pops in with a little bounce. GPUI has no
    /// masks: the notches are discs of the panel's colour over the card and its lip.
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_found(
        symbols: &str,
        preview: &InvitePreview,
        window: &mut Window,
        cx: &App,
    ) -> AnyElement {
        let tokens = theme(cx);
        let words = strings(cx).add_server();
        let is_online = preview.online_count > 0;
        let icon_side = COMPONENT_ADD_SERVER_TICKET_ICON_SIZE;
        let number = invite_code_parts(symbols)
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let icon_picture = preview
            .icon
            .zip(InviteCode::new(&number))
            .map(|(icon, code)| {
                img(picture_for_box(
                    DownloadableFile::InviteIcon {
                        code,
                        icon_id: icon.id,
                    },
                    icon_side,
                    icon_side,
                    chosen_profile_image_animation(&icon, true, cx),
                    window,
                ))
                // GPUI does not clip a picture to its parent's corners: it rounds itself.
                .size(length(icon_side))
                .rounded(length(COMPONENT_ADD_SERVER_TICKET_ICON_RADIUS))
                .object_fit(ObjectFit::Cover)
                .into_any_element()
            });
        let icon_box = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(length(icon_side))
            .overflow_hidden()
            .rounded(length(COMPONENT_ADD_SERVER_TICKET_ICON_RADIUS))
            .bg(color(tokens.component_add_server_card_icon))
            .shadow(solid_lip(
                color(tokens.component_add_server_ticket_icon_lip),
                COMPONENT_ADD_SERVER_TICKET_ICON_LIP_HEIGHT,
                window,
            ))
            .map(|icon_box| match icon_picture {
                Some(picture) => icon_box.child(picture),
                None => icon_box.child(
                    with_type(div(), TYPE_HEADING_LG)
                        .text_color(color(tokens.component_add_server_card_icon_text))
                        .child(server_initials(&preview.guild_name)),
                ),
            });
        let notch_side = COMPONENT_ADD_SERVER_TICKET_NOTCH_RADIUS * 2.0;
        let notch = |is_top: bool| {
            div()
                .absolute()
                .left(length(
                    COMPONENT_ADD_SERVER_TICKET_STUB_WIDTH
                        - COMPONENT_ADD_SERVER_TICKET_NOTCH_RADIUS,
                ))
                .when(is_top, |notch| {
                    notch.top(length(-COMPONENT_ADD_SERVER_TICKET_NOTCH_RADIUS))
                })
                .when(!is_top, |notch| {
                    // Over the lip too, so the cut goes through the whole ticket.
                    notch.bottom(length(
                        -COMPONENT_ADD_SERVER_TICKET_NOTCH_RADIUS
                            - COMPONENT_ADD_SERVER_CARD_LIP_HEIGHT,
                    ))
                })
                .size(length(notch_side))
                .rounded_full()
                .bg(color(tokens.component_add_server_panel_background))
        };
        let details = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(length(SPACE_3XS))
            .p(length(COMPONENT_ADD_SERVER_TICKET_PADDING))
            .child(
                with_type(div(), TYPE_CATEGORY)
                    .text_color(color(tokens.component_add_server_ticket_kicker_text))
                    .child(words.ticket_kicker().to_uppercase()),
            )
            .child(
                with_type(div(), TYPE_HEADING_MD)
                    .text_color(color(tokens.color_text_heading))
                    .child(preview.guild_name.clone()),
            )
            .child(
                with_type(div(), TYPE_BODY)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(length(SPACE_SM))
                    .text_color(color(tokens.color_text_muted))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(length(SPACE_2XS))
                            .child(
                                div()
                                    .size(length(COMPONENT_STATUS_SIZE_SMALL))
                                    .rounded_full()
                                    .bg(color(if is_online {
                                        tokens.color_status_online
                                    } else {
                                        tokens.color_status_offline
                                    })),
                            )
                            .child(words.online_count(i64::from(preview.online_count))),
                    )
                    .child(words.member_count(i64::from(preview.member_count))),
            )
            .when(preview.is_member, |text| {
                text.child(
                    with_type(div(), TYPE_BODY_SM)
                        .text_color(color(tokens.color_text_secondary))
                        .child(words.already_member()),
                )
            })
            .child(
                with_type(div(), TYPE_BODY_SM)
                    .id("add-server-ticket-number")
                    .aria_label(words.ticket_number_spoken(&spoken_invite_code(&number)))
                    .mt(length(SPACE_3XS))
                    .text_color(color(tokens.component_add_server_ticket_serial_text))
                    .child(words.ticket_number(&number)),
            );
        let card = div()
            .relative()
            .mt(length(SPACE_LG))
            .flex()
            .min_h(length(COMPONENT_ADD_SERVER_TICKET_STUB_WIDTH))
            .rounded(length(COMPONENT_ADD_SERVER_TICKET_RADIUS))
            .bg(color(tokens.component_add_server_card_background))
            .shadow(solid_lip(
                color(tokens.component_add_server_card_lip),
                COMPONENT_ADD_SERVER_CARD_LIP_HEIGHT,
                window,
            ))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(length(COMPONENT_ADD_SERVER_TICKET_STUB_WIDTH))
                    .rounded_l(length(COMPONENT_ADD_SERVER_TICKET_RADIUS))
                    .bg(color(tokens.component_add_server_ticket_stub_background))
                    .child(icon_box),
            )
            .child(
                div()
                    .flex_none()
                    .my(length(COMPONENT_ADD_SERVER_TICKET_PERFORATION_INSET))
                    .border_l(length(COMPONENT_ADD_SERVER_TICKET_PERFORATION_WIDTH))
                    .border_dashed()
                    .border_color(color(tokens.component_add_server_ticket_perforation)),
            )
            .child(details)
            .child(notch(true))
            .child(notch(false));
        // GPUI cannot scale a box yet: the card rises a few pixels on the overshoot instead,
        // fading in. Reduced motion shows it at rest at once.
        let duration = animation_duration(COMPONENT_ICON_BUTTON_ICON_SPRING_RESPONSE, cx) * 2;
        div()
            .child(card.with_animation(
                SharedString::from(format!("add-server-found-{symbols}")),
                Animation::new(duration.max(Duration::from_millis(1))),
                move |card, progress| {
                    let settled = little_bounce(progress);
                    card.opacity((progress * 3.0).min(1.0))
                        .top(length(SPACE_SM * (1.0 - settled)))
                },
            ))
            .into_any_element()
    }

    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_footer(&self, is_busy: bool, is_stacked: bool, cx: &mut Context<Self>) -> AnyElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let words = catalogue.add_server();
        let note: Option<&'static str> = if !self.may_create {
            Some(words.creation_reserved_to_administrators())
        } else if self.tab == AddServerTab::Create && !self.is_created_without_icon {
            Some(words.owner_note())
        } else {
            None
        };
        let is_member = self
            .preview
            .as_ref()
            .is_some_and(|(symbols, preview)| *symbols == self.code && preview.is_member);
        let label = match (self.tab, is_busy) {
            (AddServerTab::Join, true) => words.joining(),
            (AddServerTab::Join, false) if is_member => words.open_server(),
            (AddServerTab::Join, false) => words.join(),
            (AddServerTab::Create, true) => words.creating(),
            (AddServerTab::Create, false) => words.create_server(),
        };
        let can_submit = self.can_submit(cx);
        let cancel_colours = ButtonColours {
            rest: color(tokens.component_add_server_cancel_background),
            hover: color(tokens.component_add_server_cancel_background_hover),
            pressed: color(tokens.component_add_server_cancel_background_hover),
            label: color(tokens.component_add_server_cancel_text),
            label_hover: color(tokens.component_add_server_cancel_text),
            lip: Some(color(tokens.component_add_server_cancel_lip)),
        };
        let body = cx.entity().downgrade();
        let cancel_body = body.clone();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(length(SPACE_XS))
            .pl(length(SPACE_SM))
            .pr(length(SPACE_2XS))
            .pt(length(COMPONENT_ADD_SERVER_FOOTER_PADDING_BLOCK))
            .pb(length(SPACE_2XS))
            .child(
                with_type(div(), TYPE_BODY)
                    .flex()
                    .flex_1()
                    .when(is_stacked, gpui::Styled::w_full)
                    .min_w(length(COMPONENT_ADD_SERVER_BUTTON_MIN_WIDTH))
                    .items_center()
                    .gap(length(SPACE_XS))
                    .text_color(color(tokens.color_text_muted))
                    .when_some(note, |row, note| {
                        row.child(icon(
                            IconName::Info,
                            COMPONENT_BUTTON_ICON_SIZE * 0.8,
                            color(tokens.color_text_muted),
                        ))
                        .child(div().flex_1().min_w_0().child(note))
                    }),
            )
            // Together: once they go under the note, they share the whole row, with no hole.
            .child(
                div()
                    .flex()
                    .gap(length(SPACE_XS))
                    .when(is_stacked, gpui::Styled::w_full)
                    .child(
                        div().when(is_stacked, gpui::Styled::flex_1).child(
                            Button::new(
                                "add-server-cancel",
                                if self.is_created_without_icon {
                                    catalogue.common().close()
                                } else {
                                    catalogue.common().cancel()
                                },
                            )
                            .size(ButtonSize::Large)
                            .colours(cancel_colours)
                            .disabled(is_busy)
                            .when(is_stacked, Button::full_width)
                            .on_click(move |window, cx| {
                                let _ = cancel_body.update(cx, |body, cx| body.close(window, cx));
                            }),
                        ),
                    )
                    .when(!self.is_created_without_icon, |buttons| {
                        buttons.child(
                            div().when(is_stacked, gpui::Styled::flex_1).child(
                                Button::new("add-server-submit", label)
                                    .variant(ButtonVariant::Primary)
                                    .size(ButtonSize::Large)
                                    .leading_icon(
                                        if self.tab == AddServerTab::Join {
                                            IconName::SignIn
                                        } else {
                                            IconName::Plus
                                        },
                                        COMPONENT_BUTTON_ICON_SIZE,
                                    )
                                    .icon_in_disk()
                                    .disabled(!can_submit)
                                    .when(is_stacked, Button::full_width)
                                    .on_click(move |_, cx| {
                                        let _ = body.update(cx, AddServerBody::submit);
                                    }),
                            ),
                        )
                    }),
            )
            .into_any_element()
    }
}
