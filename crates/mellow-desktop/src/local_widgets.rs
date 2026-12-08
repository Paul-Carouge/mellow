//! The few pieces the sign-in screens and the connection banner need, drawn from the tokens.
//! shortcut: kept small and local until the primitives track lands Mellow's shared components;
//! swap these for those then.

use gpui::{FontWeight, IntoElement, ParentElement as _, SharedString, Styled, div, relative, svg};
use gpui_base::Button;

use crate::theme::icons::IconName;
use crate::theme::tokens::{SIZE_HIT_DESKTOP_MIN, SPACE_2XS, TYPE_BODY, ThemeTokens, TypeToken};
use crate::theme::{color, length};

/// A type token's size, weight and line height on any element.
pub fn text_style<E: Styled>(element: E, token: TypeToken) -> E {
    element
        .font_family(token.font_family[0])
        .text_size(length(token.font_size))
        .font_weight(FontWeight(f32::from(token.font_weight)))
        .line_height(relative(token.line_height))
}

/// An icon and a sentence in one colour, as the web's field and form errors.
pub fn error_line(text: impl Into<SharedString>, ink: u32, icon_size: f32) -> impl IntoElement {
    text_style(div(), TYPE_BODY)
        .flex()
        .gap(length(SPACE_2XS))
        .text_color(color(ink))
        .child(
            svg()
                .path(IconName::WarningCircle.asset_path())
                .flex_none()
                .size(length(icon_size))
                .text_color(color(ink)),
        )
        .child(div().flex_1().min_w_0().child(text.into()))
}

/// A text button in the link colour, as the card's "Create an account".
pub fn link_button(id: &'static str, label: &'static str, tokens: &ThemeTokens) -> Button {
    text_style(Button::new(id), TYPE_BODY)
        .min_h(length(SIZE_HIT_DESKTOP_MIN))
        .flex()
        .items_center()
        .text_color(color(tokens.component_auth_card_link_text))
        .child(label)
}
