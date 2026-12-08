//! The framed look of `ModalDialog` (`ModalDialog.svelte` with `frameIcon`, owner's mockups of
//! 2026-12-08, "New message"): a dark band with the title on an apricot disc and the pebble close
//! cross, a starry panel holding the sentence, the body and the error, and a footer with a dark
//! Cancel pill and the action on its disc. "Add a server" draws the same frame with its tabs.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, Bounds, Context, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, PathBuilder, Pixels, Role, StatefulInteractiveElement as _,
    Styled as _, Window, canvas, div, point, prelude::FluentBuilder as _, px,
};

use super::ModalDialog;
use crate::components::button::lip_shadow;
use crate::components::{
    Button, ButtonSize, ButtonVariant, FocusNextControl, FocusPreviousControl, IconButton,
    LiveRegion as _, easing, focus_next_inside, focus_previous_inside, icon, shadow, with_type,
};
use crate::i18n::strings;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_BUTTON_HEIGHT_LARGE, COMPONENT_BUTTON_ICON_SIZE, COMPONENT_DIALOG_ERROR_GAP,
    COMPONENT_DIALOG_ERROR_ICON_SIZE, COMPONENT_DIALOG_FRAME_BAND_HEIGHT,
    COMPONENT_DIALOG_FRAME_BAND_PADDING_START, COMPONENT_DIALOG_FRAME_BUTTON_MIN_WIDTH,
    COMPONENT_DIALOG_FRAME_CLOSE_INSET, COMPONENT_DIALOG_FRAME_FOOTER_GAP,
    COMPONENT_DIALOG_FRAME_FOOTER_PADDING_BOTTOM, COMPONENT_DIALOG_FRAME_FOOTER_PADDING_INLINE,
    COMPONENT_DIALOG_FRAME_FOOTER_PADDING_TOP, COMPONENT_DIALOG_FRAME_FRAME_LIP_HEIGHT,
    COMPONENT_DIALOG_FRAME_FRAME_PADDING, COMPONENT_DIALOG_FRAME_FRAME_RADIUS,
    COMPONENT_DIALOG_FRAME_PANEL_GAP, COMPONENT_DIALOG_FRAME_PANEL_PADDING_BLOCK,
    COMPONENT_DIALOG_FRAME_PANEL_PADDING_INLINE, COMPONENT_DIALOG_FRAME_PANEL_RADIUS,
    COMPONENT_DIALOG_FRAME_SPARKLE_SIZE, COMPONENT_DIALOG_FRAME_SPARKLE_SMALL_SIZE,
    COMPONENT_DIALOG_FRAME_TITLE_DISC_ICON_SIZE, COMPONENT_DIALOG_FRAME_TITLE_DISC_LIP_HEIGHT,
    COMPONENT_DIALOG_FRAME_TITLE_DISC_SIZE, COMPONENT_DIALOG_FRAME_TITLE_GAP,
    COMPONENT_DIALOG_FRAME_WIDTH, COMPONENT_DIALOG_MARGIN, MOTION_EASING_SETTLE, TYPE_BODY,
    TYPE_HEADING_LG,
};
use crate::theme::{color, length, theme, window_width_at_default_zoom};

/// Below this footer width, Cancel and the action share the whole row (the web's `@max-[22rem]`).
const NARROW_FOOTER_WIDTH: f32 = 352.0;

impl ModalDialog {
    /// The card in the framed look, `dialog-frame.width` wide (narrower in a narrow window), with the plain card's keyboard and focus
    /// behaviour; the host wraps it in the scrim.
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    pub(super) fn framed_card(
        &self,
        frame_icon: IconName,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let viewport = crate::window_chrome::client_content_bounds(window).size;
        let width = COMPONENT_DIALOG_FRAME_WIDTH
            .min(window_width_at_default_zoom(window) - 2.0 * COMPONENT_DIALOG_MARGIN);
        let is_busy = self.is_busy;
        let submit_label = if is_busy {
            self.busy_submit_label.clone().or(self.submit_label.clone())
        } else {
            self.submit_label.clone()
        };
        let footer_width = width
            - 2.0 * COMPONENT_DIALOG_FRAME_FRAME_PADDING
            - 2.0 * COMPONENT_DIALOG_FRAME_FOOTER_PADDING_INLINE;
        let is_footer_narrow = footer_width < NARROW_FOOTER_WIDTH;
        let entity = cx.entity();
        let close_entity = entity.clone();
        let cancel_entity = entity.clone();
        let submit_entity = entity;
        let rem_size = window.rem_size();

        let disc = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(length(COMPONENT_DIALOG_FRAME_TITLE_DISC_SIZE))
            .rounded_full()
            .bg(color(tokens.component_dialog_frame_title_disc_background))
            .shadow(lip_shadow(
                color(tokens.component_dialog_frame_title_disc_lip),
                COMPONENT_DIALOG_FRAME_TITLE_DISC_LIP_HEIGHT,
                rem_size,
            ))
            .child(icon(
                frame_icon,
                COMPONENT_DIALOG_FRAME_TITLE_DISC_ICON_SIZE,
                color(tokens.component_dialog_frame_title_disc_icon),
            ));
        let band = div()
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .min_h(length(COMPONENT_DIALOG_FRAME_BAND_HEIGHT))
            .pl(length(COMPONENT_DIALOG_FRAME_BAND_PADDING_START))
            .pr(length(
                COMPONENT_BUTTON_HEIGHT_LARGE + 2.0 * COMPONENT_DIALOG_FRAME_CLOSE_INSET,
            ))
            .child(
                with_type(div(), TYPE_HEADING_LG)
                    .flex()
                    .items_center()
                    .gap(length(COMPONENT_DIALOG_FRAME_TITLE_GAP))
                    .text_color(color(tokens.component_dialog_frame_title_text))
                    .child(disc)
                    .child(div().min_w_0().child(self.title.clone())),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(length(COMPONENT_DIALOG_FRAME_CLOSE_INSET))
                    .flex()
                    .items_center()
                    .child(
                        IconButton::close("dialog-close", strings(cx).common().close())
                            .sizes(COMPONENT_BUTTON_HEIGHT_LARGE, COMPONENT_BUTTON_ICON_SIZE)
                            .disabled(is_busy)
                            .on_click(move |window, cx| {
                                close_entity
                                    .update(cx, |dialog, cx| dialog.request_close(window, cx));
                            }),
                    ),
            );

        let star = color(tokens.component_dialog_frame_panel_star);
        let content = div()
            .id("dialog-content")
            .relative()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_DIALOG_FRAME_PANEL_GAP))
            .px(length(COMPONENT_DIALOG_FRAME_PANEL_PADDING_INLINE))
            .py(length(COMPONENT_DIALOG_FRAME_PANEL_PADDING_BLOCK))
            .when_some(self.subtitle.clone(), |content, subtitle| {
                content.child(
                    with_type(div(), TYPE_BODY)
                        .text_color(color(tokens.component_dialog_frame_lead_text))
                        .child(subtitle),
                )
            })
            .when_some(self.body.clone(), gpui::ParentElement::child)
            .when_some(self.error_message.clone(), |content, error| {
                content.child(
                    with_type(div(), TYPE_BODY)
                        .id("dialog-error")
                        .live_assertive(error.clone())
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
            });
        let panel = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .rounded(length(COMPONENT_DIALOG_FRAME_PANEL_RADIUS))
            .bg(color(tokens.component_dialog_frame_panel_background))
            // Two faint stars in the panel's lower corners, as on "Add a server".
            .child(
                div()
                    .absolute()
                    .bottom(gpui::relative(0.12))
                    .left(gpui::relative(0.03))
                    .child(sparkle(COMPONENT_DIALOG_FRAME_SPARKLE_SIZE, star)),
            )
            .child(
                div()
                    .absolute()
                    .bottom(gpui::relative(0.28))
                    .right(gpui::relative(0.02))
                    .child(sparkle(COMPONENT_DIALOG_FRAME_SPARKLE_SMALL_SIZE, star)),
            )
            .child(content);

        let cancel = Button::new("dialog-cancel", self.cancel_label.clone())
            .debug_selector("dialog-frame-cancel")
            .variant(ButtonVariant::Dark)
            .size(ButtonSize::Large)
            .disabled(is_busy)
            .track_focus(&self.cancel_focus)
            .on_click(move |window, cx| {
                cancel_entity.update(cx, |dialog, cx| dialog.request_close(window, cx));
            });
        let submit = submit_label.map(|label| {
            Button::new("dialog-submit", label)
                .debug_selector("dialog-frame-submit")
                .variant(if self.is_submit_danger {
                    ButtonVariant::Danger
                } else {
                    ButtonVariant::Primary
                })
                .size(ButtonSize::Large)
                .when_some(self.submit_icon, |button, glyph| {
                    button
                        .leading_icon(glyph, COMPONENT_BUTTON_ICON_SIZE)
                        .icon_in_disk()
                })
                .min_width(COMPONENT_DIALOG_FRAME_BUTTON_MIN_WIDTH)
                .disabled(is_busy || !self.is_submit_enabled)
                .track_focus(&self.submit_focus)
                .on_click(move |_, cx| {
                    submit_entity.update(cx, ModalDialog::submit_now);
                })
        });
        // Narrow, Cancel and the action share the whole width, never leaving a gap beside one.
        let footer = div()
            .debug_selector(|| "dialog-footer".to_owned())
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(length(COMPONENT_DIALOG_FRAME_FOOTER_GAP))
            .px(length(COMPONENT_DIALOG_FRAME_FOOTER_PADDING_INLINE))
            .pt(length(COMPONENT_DIALOG_FRAME_FOOTER_PADDING_TOP))
            .pb(length(COMPONENT_DIALOG_FRAME_FOOTER_PADDING_BOTTOM))
            .map(|footer| {
                if is_footer_narrow {
                    // Columns stretch their button across: the share of the row each one takes.
                    footer
                        .child(div().flex_1().flex().flex_col().child(cancel))
                        .when_some(submit, |footer, submit| {
                            footer.child(div().flex_1().flex().flex_col().child(submit))
                        })
                } else {
                    footer
                        .child(cancel)
                        .when_some(submit, gpui::ParentElement::child)
                }
            });

        let mut frame_shadows = lip_shadow(
            color(tokens.component_dialog_frame_frame_lip),
            COMPONENT_DIALOG_FRAME_FRAME_LIP_HEIGHT,
            rem_size,
        );
        frame_shadows.extend(shadow(tokens.elevation_high));
        div()
            .id("modal-dialog")
            .role(Role::Dialog)
            .aria_label(self.title.clone())
            .when_some(self.subtitle.clone(), |card, subtitle| {
                card.aria_description(subtitle)
            })
            .track_focus(&self.container_focus)
            .tab_group()
            .key_context("ModalDialog")
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(|dialog, _: &FocusNextControl, window, cx| {
                focus_next_inside(&dialog.container_focus, window, cx);
            }))
            .on_action(cx.listener(|dialog, _: &FocusPreviousControl, window, cx| {
                focus_previous_inside(&dialog.container_focus, window, cx);
            }))
            // Clicks on the card stay on the card; only the scrim closes.
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .w(length(width))
            .max_h(length(
                f32::from(viewport.height) - 2.0 * COMPONENT_DIALOG_MARGIN,
            ))
            .rounded(length(COMPONENT_DIALOG_FRAME_FRAME_RADIUS))
            .bg(color(tokens.component_dialog_frame_frame_background))
            .text_color(color(tokens.component_dialog_body_text))
            .shadow(frame_shadows)
            .px(length(COMPONENT_DIALOG_FRAME_FRAME_PADDING))
            .pb(length(COMPONENT_DIALOG_FRAME_FRAME_PADDING))
            .child(band)
            .child(panel)
            .child(footer)
            // GPUI cannot scale a box yet, so the card settles in by fading only (documented gap).
            .with_animation(
                "modal-dialog-enter",
                Animation::new(Duration::from_millis(
                    crate::theme::tokens::COMPONENT_DIALOG_ENTER_DURATION.0,
                ))
                .with_easing(|progress| easing(MOTION_EASING_SETTLE).sample(progress)),
                |card, progress| card.opacity(progress.min(1.0)),
            )
            .into_any_element()
    }
}

/// A four-point sparkle (the web's `SPARKLE_PATH`, on a 20-unit grid), `size` wide.
fn sparkle(size: f32, fill: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            // A malformed path cannot come from these constants; drawing nothing is the harmless
            // outcome if lyon ever refused one.
            if let Ok(path) = sparkle_path(bounds).build() {
                window.paint_path(path, fill);
            }
        },
    )
    .flex_none()
    .size(length(size))
}

fn sparkle_path(bounds: Bounds<Pixels>) -> PathBuilder {
    let scale = f32::from(bounds.size.width) / 20.0;
    let at = |x: f32, y: f32| bounds.origin + point(px(x * scale), px(y * scale));
    let mut builder = PathBuilder::fill();
    builder.move_to(at(10.0, 0.0));
    builder.cubic_bezier_to(at(20.0, 10.0), at(11.0, 6.0), at(14.0, 9.0));
    builder.cubic_bezier_to(at(10.0, 20.0), at(14.0, 11.0), at(11.0, 14.0));
    builder.cubic_bezier_to(at(0.0, 10.0), at(9.0, 14.0), at(6.0, 11.0));
    builder.cubic_bezier_to(at(10.0, 0.0), at(6.0, 9.0), at(9.0, 6.0));
    builder.close();
    builder
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    #[test]
    fn the_sparkle_tessellates_into_a_shape() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(18.0), px(18.0)));
        assert!(sparkle_path(bounds).build().is_ok());
    }
}
