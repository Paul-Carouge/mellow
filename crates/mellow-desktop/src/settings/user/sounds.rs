//! User settings, Sounds (`SoundSettings.svelte`, DESIGN.md 2.11): the interface sounds all at
//! once, then one group at a time, each with a key to hear it first. Kept in the preferences
//! file, on this computer.

use gpui::{
    Context, EventEmitter, IntoElement, ParentElement as _, Render, Styled as _, Subscription,
    Window, div, prelude::FluentBuilder as _,
};
use mellow_client_core::interface_sounds::{
    DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT, INTERFACE_SOUND_VOLUME_STEP_PERCENT,
    InterfaceSoundGroup,
};

use super::parts::body_text;
use crate::components::{IconButton, RangeBounds, RangeField, Switch};
use crate::i18n::catalogue::SoundsStrings;
use crate::i18n::strings;
use crate::interface_sounds::preview_interface_sound;
use crate::preferences::{PreferencesStore, change_preferences, preferences};
use crate::settings::{SettingsPage, SettingsPageEvent};
use crate::theme::icons::IconName;
use crate::theme::length;
use crate::theme::tokens::{COMPONENT_SETTINGS_SECTION_GAP, SPACE_2XS, SPACE_SM};

/// The page's switches; they follow the preferences, so a change elsewhere shows at once.
pub struct SoundsPage {
    _preferences_subscription: Subscription,
}

impl std::fmt::Debug for SoundsPage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("SoundsPage").finish_non_exhaustive()
    }
}

impl EventEmitter<SettingsPageEvent> for SoundsPage {}

impl SettingsPage for SoundsPage {
    fn set_attention(&mut self, _: u32, _: &mut Context<Self>) {}
}

impl SoundsPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            _preferences_subscription: cx.observe_global::<PreferencesStore>(|_, cx| cx.notify()),
        }
    }
}

/// A group's name and what it answers.
fn group_words(group: InterfaceSoundGroup, words: SoundsStrings) -> (&'static str, &'static str) {
    match group {
        InterfaceSoundGroup::Clicks => (words.clicks(), words.clicks_description()),
        InterfaceSoundGroup::Typing => (words.typing(), words.typing_description()),
        InterfaceSoundGroup::Send => (words.send(), words.send_description()),
        InterfaceSoundGroup::Attach => (words.attach(), words.attach_description()),
        InterfaceSoundGroup::Reactions => (words.reactions(), words.reactions_description()),
        InterfaceSoundGroup::Navigation => (words.navigation(), words.navigation_description()),
        InterfaceSoundGroup::Menus => (words.menus(), words.menus_description()),
        InterfaceSoundGroup::Switches => (words.switches(), words.switches_description()),
        InterfaceSoundGroup::Errors => (words.errors(), words.errors_description()),
        InterfaceSoundGroup::ScreenShare => {
            (words.screen_share(), words.screen_share_description())
        }
    }
}

impl Render for SoundsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let words = strings(cx).sounds();
        let (are_all_off, muted, volume_percent) = preferences(cx).map_or(
            (false, Vec::new(), DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT),
            |preferences| {
                (
                    preferences.are_interface_sounds_off,
                    preferences.muted_interface_sound_groups.clone(),
                    preferences.interface_sound_volume_percent,
                )
            },
        );
        let all = Switch::new("sounds-all", !are_all_off, words.all())
            .description(words.all_description())
            .on_change(move |is_on, _, cx| {
                change_preferences(cx, move |preferences| {
                    preferences.are_interface_sounds_off = !is_on;
                });
            });
        let catalogue = strings(cx);
        // Percentages up to 100: exact in `f32`.
        #[allow(clippy::cast_precision_loss)]
        let volume = div()
            .flex()
            .flex_col()
            .gap(length(SPACE_2XS))
            .py(length(SPACE_SM))
            .child(
                RangeField::new(
                    "sounds-volume",
                    words.volume(),
                    volume_percent as f32,
                    RangeBounds {
                        minimum: 0.0,
                        maximum: 100.0,
                        step: INTERFACE_SOUND_VOLUME_STEP_PERCENT as f32,
                    },
                    move |value| {
                        // Snapped to whole steps from 0 to 100.
                        #[allow(clippy::cast_possible_truncation)]
                        let percent = value.round() as i64;
                        catalogue.voice_settings().percent(percent).into()
                    },
                )
                .on_change(|value, _, cx| {
                    // Snapped to whole steps from 0 to 100.
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let percent = value.round().clamp(0.0, 100.0) as u32;
                    change_preferences(cx, move |preferences| {
                        preferences.interface_sound_volume_percent = percent;
                    });
                }),
            )
            .child(body_text(words.volume_description(), cx));
        let groups = InterfaceSoundGroup::ALL.into_iter().map(|group| {
            let (name, description) = group_words(group, words);
            let is_on = !muted.contains(&group);
            div()
                .flex()
                .items_center()
                .gap(length(SPACE_SM))
                .child(
                    IconButton::new(
                        format!("sounds-listen-{}", group.key()),
                        IconName::Play,
                        words.listen(name),
                    )
                    .on_click(move |_, cx| preview_interface_sound(group.sample(), cx)),
                )
                .child(
                    div().flex_1().min_w_0().child(
                        Switch::new(format!("sounds-{}", group.key()), is_on, name)
                            .description(description)
                            .locked(are_all_off)
                            .on_change(move |is_on, _, cx| {
                                change_preferences(cx, move |preferences| {
                                    let muted = &mut preferences.muted_interface_sound_groups;
                                    muted.retain(|muted_group| *muted_group != group);
                                    if !is_on {
                                        muted.push(group);
                                    }
                                });
                            }),
                    ),
                )
        });
        div()
            .flex()
            .flex_col()
            .child(div().child(body_text(words.intro(), cx)))
            .child(
                div()
                    .mt(length(COMPONENT_SETTINGS_SECTION_GAP))
                    .flex()
                    .flex_col()
                    .child(all)
                    .when(!are_all_off, |list| list.child(volume).children(groups)),
            )
    }
}
