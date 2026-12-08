//! The pieces of the settings pages in the owner's validated mockup (`server_da3`, 2026-12-08), as
//! the web's `.mw-settings-card`, `.mw-pill-row`, `.mw-settings-rule`, `.mw-disk` and `.mw-gem`:
//! cards and pill rows standing on their lip, dotted rules, icons in round disks, colour gems with
//! their shine, and the empty list with Melli.

use gpui::{
    App, Bounds, ElementId, Hsla, ParentElement as _, Styled as _, Window, canvas, div, fill,
    point, prelude::FluentBuilder as _, px, size,
};

use super::{Melli, MelliState, icon, lip_shadow, with_type};
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_SERVER_SETTINGS_CARD_LIP_HEIGHT, COMPONENT_SERVER_SETTINGS_CARD_RADIUS,
    COMPONENT_SERVER_SETTINGS_DISK_LIP_HEIGHT, COMPONENT_SERVER_SETTINGS_EMPTY_GAP,
    COMPONENT_SERVER_SETTINGS_EMPTY_MELLI_SIZE, COMPONENT_SERVER_SETTINGS_EMPTY_PADDING,
    COMPONENT_SERVER_SETTINGS_GEM_SHADE_RATIO, COMPONENT_SERVER_SETTINGS_GEM_SHINE_HEIGHT_RATIO,
    COMPONENT_SERVER_SETTINGS_GEM_SHINE_LEFT_RATIO, COMPONENT_SERVER_SETTINGS_GEM_SHINE_TOP_RATIO,
    COMPONENT_SERVER_SETTINGS_GEM_SHINE_WIDTH_RATIO, COMPONENT_SERVER_SETTINGS_PILL_PADDING_END,
    COMPONENT_SERVER_SETTINGS_PILL_PADDING_START, COMPONENT_SERVER_SETTINGS_PILL_RADIUS,
    COMPONENT_SERVER_SETTINGS_RULE_DOT_SIZE, COMPONENT_SERVER_SETTINGS_RULE_SPACING, TYPE_BODY_LG,
};
use crate::theme::{color, length, theme, token_pixel_scale};

/// A card on the settings page: the role's head, a permission group, an empty list.
pub fn settings_card(window: &Window, cx: &App) -> gpui::Div {
    let tokens = theme(cx);
    div()
        .rounded(length(COMPONENT_SERVER_SETTINGS_CARD_RADIUS))
        .bg(color(tokens.component_server_settings_card_background))
        .shadow(lip_shadow(
            color(tokens.component_server_settings_card_lip),
            COMPONENT_SERVER_SETTINGS_CARD_LIP_HEIGHT,
            window.rem_size(),
        ))
}

/// A row of a settings list as a filled pill on its lip.
pub fn pill_row(window: &Window, cx: &App) -> gpui::Div {
    let tokens = theme(cx);
    div()
        .rounded(length(COMPONENT_SERVER_SETTINGS_PILL_RADIUS))
        .bg(color(tokens.component_server_settings_pill_background))
        .pl(length(COMPONENT_SERVER_SETTINGS_PILL_PADDING_START))
        .pr(length(COMPONENT_SERVER_SETTINGS_PILL_PADDING_END))
        .shadow(lip_shadow(
            color(tokens.component_server_settings_card_lip),
            COMPONENT_SERVER_SETTINGS_CARD_LIP_HEIGHT,
            window.rem_size(),
        ))
}

/// Small round dots across the row (`.mw-settings-rule`).
pub fn settings_rule(cx: &App) -> gpui::Canvas<()> {
    let dot = color(theme(cx).component_server_settings_rule);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            // In token pixels, scaled to the window's text size where painted.
            let scale = token_pixel_scale(window);
            let diameter = COMPONENT_SERVER_SETTINGS_RULE_DOT_SIZE * scale;
            let spacing = COMPONENT_SERVER_SETTINGS_RULE_SPACING * scale;
            let top = bounds.origin.y + (bounds.size.height - px(diameter)) / 2.0;
            // The web's repeating gradient centres each dot in its spacing.
            let mut x = (spacing - diameter) / 2.0;
            while x + diameter <= f32::from(bounds.size.width) {
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(bounds.origin.x + px(x), top),
                            size(px(diameter), px(diameter)),
                        ),
                        dot,
                    )
                    .corner_radii(px(diameter / 2.0)),
                );
                x += spacing;
            }
        },
    )
}

/// How an icon's disk is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskTone {
    /// The quiet round behind a row's icon.
    Plain,
    /// The open section's and the page title's: apricot on its lip.
    Accent,
    /// A granted permission: apricot-washed.
    Tint,
    /// "Delete server": the plain round with a red icon.
    Danger,
}

/// An icon in a round disk (`.mw-disk`).
pub fn icon_disk(
    name: IconName,
    disk_size: f32,
    icon_size: f32,
    tone: DiskTone,
    lip_height: Option<f32>,
    window: &Window,
    cx: &App,
) -> gpui::Div {
    let tokens = theme(cx);
    let (background, ink) = match tone {
        DiskTone::Plain => (
            tokens.component_server_settings_disk_background,
            tokens.component_server_settings_disk_icon,
        ),
        DiskTone::Accent => (
            tokens.component_server_settings_disk_accent_background,
            tokens.component_server_settings_disk_accent_icon,
        ),
        DiskTone::Tint => (
            tokens.component_server_settings_disk_tint_background,
            tokens.component_server_settings_disk_tint_icon,
        ),
        DiskTone::Danger => (
            tokens.component_server_settings_disk_background,
            tokens.component_server_settings_danger_icon,
        ),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(length(disk_size))
        .rounded_full()
        .bg(color(background))
        .when(tone == DiskTone::Accent, |disk| {
            disk.shadow(lip_shadow(
                color(tokens.component_server_settings_disk_accent_lip),
                lip_height.unwrap_or(COMPONENT_SERVER_SETTINGS_DISK_LIP_HEIGHT),
                window.rem_size(),
            ))
        })
        .child(icon(name, icon_size, color(ink)))
}

/// A role's colour as a round gem (`.mw-gem`): a shaded rim at the bottom and a small shine.
pub fn gem(fill_colour: Hsla, gem_size: f32, cx: &App) -> gpui::Div {
    let tokens = theme(cx);
    let shade = color(tokens.component_server_settings_gem_shade);
    let rim = gem_size * COMPONENT_SERVER_SETTINGS_GEM_SHADE_RATIO;
    div()
        .relative()
        .flex_none()
        .size(length(gem_size))
        .rounded_full()
        .bg(fill_colour)
        // The rim: the gem's lower edge darkened, drawn as a shaded disc under a lifted one.
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size(length(gem_size))
                .rounded_full()
                .bg(shade),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left(length(rim / 2.0))
                .w(length(gem_size - rim))
                .h(length(gem_size - rim))
                .rounded_full()
                .bg(fill_colour),
        )
        .child(
            div()
                .absolute()
                .left(length(
                    gem_size * COMPONENT_SERVER_SETTINGS_GEM_SHINE_LEFT_RATIO,
                ))
                .top(length(
                    gem_size * COMPONENT_SERVER_SETTINGS_GEM_SHINE_TOP_RATIO,
                ))
                .w(length(
                    gem_size * COMPONENT_SERVER_SETTINGS_GEM_SHINE_WIDTH_RATIO,
                ))
                .h(length(
                    gem_size * COMPONENT_SERVER_SETTINGS_GEM_SHINE_HEIGHT_RATIO,
                ))
                .rounded_full()
                .bg(color(tokens.component_server_settings_gem_shine)),
        )
}

/// An empty list: Melli above the sentence, in a card (`SettingsEmpty.svelte`).
pub fn settings_empty(
    id: impl Into<ElementId>,
    text: impl Into<gpui::SharedString>,
    window: &Window,
    cx: &App,
) -> gpui::Div {
    let tokens = theme(cx);
    settings_card(window, cx)
        .flex()
        .flex_col()
        .items_center()
        .gap(length(COMPONENT_SERVER_SETTINGS_EMPTY_GAP))
        .p(length(COMPONENT_SERVER_SETTINGS_EMPTY_PADDING))
        .child(Melli::new(
            id,
            MelliState::Idle,
            COMPONENT_SERVER_SETTINGS_EMPTY_MELLI_SIZE,
        ))
        .child(
            with_type(div(), TYPE_BODY_LG)
                .text_center()
                .text_color(color(tokens.component_settings_body_text))
                .child(text.into()),
        )
}
