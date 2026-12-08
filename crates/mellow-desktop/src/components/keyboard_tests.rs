//! Headless keyboard behaviour of the primitives: what a keyboard-only person relies on.

use gpui::{
    AppContext as _, Context, DismissEvent, Entity, FocusHandle, InputEvent as _,
    InteractiveElement as _, IntoElement, KeyUpEvent, Keystroke, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, TestAppContext, VisualTestContext, Window,
    WindowAppearance, div,
};

use super::{
    Button, ChoiceGroup, ChoiceLegend, ChoiceOption, ContextMenu, MenuAlignment, MenuAnchor,
    MenuEntry, MenuItem, MenuKey, MenuKeys, MenuOrigin, ModalDialog, ModalDialogEvent, RangeBounds,
    RangeField, SettingsNavEntry, SettingsNavItem, SettingsSheet, SettingsSheetLabels, Switch,
    Tabs, bind_tab_navigation, with_tab_navigation,
};
use crate::theme::ActiveTheme;
use crate::theme::icons::IconName;

fn set_up(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.set_global(ActiveTheme::for_appearance(WindowAppearance::Dark));
        bind_tab_navigation(cx);
    });
}

/// The window takes key focus with its root focused, as the app's windows do when they open.
fn activate(cx: &mut VisualTestContext, root: &FocusHandle) {
    cx.update(|window, cx| {
        window.activate_window();
        window.focus(root, cx);
    });
    cx.run_until_parked();
}

/// A full key press: GPUI activates a focused control on the release, as browsers do.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    let keystroke = Keystroke::parse(key).expect("a valid keystroke in a test");
    cx.update(|window, cx| {
        window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
    });
    cx.run_until_parked();
}

struct SwitchHarness {
    root: FocusHandle,
    is_on: bool,
    is_locked: bool,
}

impl Render for SwitchHarness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        with_tab_navigation(div().size_full(), &self.root).child(
            Switch::new("switch", self.is_on, "Notifications")
                .locked(self.is_locked)
                .on_change(move |is_on, _, cx| {
                    entity.update(cx, |harness, cx| {
                        harness.is_on = is_on;
                        cx.notify();
                    });
                }),
        )
    }
}

#[gpui::test]
fn space_and_enter_flip_a_switch_and_a_locked_one_stays(cx: &mut TestAppContext) {
    set_up(cx);
    let (harness, cx) = cx.add_window_view(|_, cx| SwitchHarness {
        root: cx.focus_handle(),
        is_on: true,
        is_locked: false,
    });
    let root = harness.read_with(cx, |harness, _| harness.root.clone());
    activate(cx, &root);
    press(cx, "tab");
    press(cx, "space");
    assert!(!harness.read_with(cx, |harness, _| harness.is_on));
    press(cx, "enter");
    assert!(harness.read_with(cx, |harness, _| harness.is_on));

    harness.update(cx, |harness, cx| {
        harness.is_locked = true;
        cx.notify();
    });
    cx.run_until_parked();
    press(cx, "space");
    assert!(
        harness.read_with(cx, |harness, _| harness.is_on),
        "a locked switch keeps its state"
    );
}

#[gpui::test]
fn the_whole_switch_row_is_labelled_and_a_click_on_its_label_flips_it(cx: &mut TestAppContext) {
    set_up(cx);
    let (harness, cx) = cx.add_window_view(|_, cx| SwitchHarness {
        root: cx.focus_handle(),
        is_on: false,
        is_locked: false,
    });
    cx.run_until_parked();
    let row = cx
        .debug_bounds("switch-row-switch")
        .expect("the switch draws its labelled row");
    assert!(
        row.size.width > gpui::px(200.0),
        "the row spans its host, the label at the leading end"
    );
    // The leading end of the row is the label, far from the track at the trailing end.
    cx.simulate_click(
        row.origin + gpui::point(gpui::px(4.0), row.size.height / 2.0),
        gpui::Modifiers::default(),
    );
    cx.run_until_parked();
    assert!(harness.read_with(cx, |harness, _| harness.is_on));
}

struct ChoiceLegendHarness {
    legend: ChoiceLegend,
}

impl Render for ChoiceLegendHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            ChoiceGroup::new(
                "theme",
                "Theme",
                vec![ChoiceOption::new("Light"), ChoiceOption::new("Dark")],
                0,
            )
            .legend(self.legend),
        )
    }
}

#[gpui::test]
fn a_choice_group_shows_its_legend_unless_the_host_draws_it(cx: &mut TestAppContext) {
    set_up(cx);
    let (harness, cx) = cx.add_window_view(|_, _| ChoiceLegendHarness {
        legend: ChoiceLegend::default(),
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("choice-legend-theme").is_some(),
        "two groups of the same options must be told apart by sight"
    );
    harness.update(cx, |harness, cx| {
        harness.legend = ChoiceLegend::Hidden;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("choice-legend-theme").is_none());
}

struct TabsHarness {
    root: FocusHandle,
    selected_index: usize,
}

impl Render for TabsHarness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        with_tab_navigation(div().size_full(), &self.root).child(
            Tabs::new(
                "tabs",
                "Friends",
                vec!["Online".into(), "All".into(), "Pending".into()],
                self.selected_index,
            )
            .on_select(move |index, _, cx| {
                entity.update(cx, |harness, cx| {
                    harness.selected_index = index;
                    cx.notify();
                });
            }),
        )
    }
}

#[gpui::test]
fn arrows_choose_tabs_wrapping_and_home_end_jump(cx: &mut TestAppContext) {
    set_up(cx);
    let (harness, cx) = cx.add_window_view(|_, cx| TabsHarness {
        root: cx.focus_handle(),
        selected_index: 0,
    });
    let root = harness.read_with(cx, |harness, _| harness.root.clone());
    activate(cx, &root);
    let selected = |cx: &mut VisualTestContext| harness.read_with(cx, |h, _| h.selected_index);

    press(cx, "tab");
    press(cx, "right");
    assert_eq!(selected(cx), 1);
    press(cx, "right");
    press(cx, "right");
    assert_eq!(selected(cx), 0, "Right wraps to the first tab");
    press(cx, "left");
    assert_eq!(selected(cx), 2, "Left wraps to the last tab");
    press(cx, "home");
    assert_eq!(selected(cx), 0);
    press(cx, "end");
    assert_eq!(selected(cx), 2);
}

struct MenuHarness {
    root: FocusHandle,
    opener: FocusHandle,
    menu: Option<(Entity<ContextMenu>, Subscription)>,
    chosen: Vec<SharedString>,
    /// Quick reaction keys above the items.
    key_glyphs: Vec<&'static str>,
}

impl MenuHarness {
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entity = cx.entity();
        let entries = ["Copier", "Épingler", "Éditer", "Supprimer"]
            .into_iter()
            .map(|label| {
                let entity = entity.clone();
                MenuEntry::Item(MenuItem::new(label, IconName::Copy, move |_, cx| {
                    entity.update(cx, |harness, _| harness.chosen.push(label.into()));
                }))
            })
            .collect();
        let origin = MenuOrigin::Anchor {
            bounds: MenuAnchor {
                top: 10.0,
                bottom: 40.0,
                left: 10.0,
                right: 100.0,
            },
            alignment: MenuAlignment::Start,
        };
        let keys = self
            .key_glyphs
            .iter()
            .map(|&glyph| {
                let entity = entity.clone();
                MenuKey {
                    glyph: glyph.into(),
                    label: format!("React with {glyph}").into(),
                    is_checked: false,
                    on_select: std::sync::Arc::new(move |_, cx| {
                        entity.update(cx, |harness, _| harness.chosen.push(glyph.into()));
                    }),
                }
            })
            .collect();
        let opener = Some(self.opener.clone());
        let menu = cx.new(|cx| {
            ContextMenu::open_with_quick_keys(
                "Message",
                MenuKeys {
                    label: "Add reaction".into(),
                    keys,
                },
                entries,
                origin,
                opener,
                window,
                cx,
            )
        });
        let subscription = cx.subscribe(&menu, |harness, _, _: &DismissEvent, cx| {
            harness.menu = None;
            cx.notify();
        });
        self.menu = Some((menu, subscription));
        cx.notify();
    }

    fn highlighted(&self, cx: &gpui::App) -> Option<usize> {
        self.menu
            .as_ref()
            .and_then(|(menu, _)| menu.read(cx).highlighted_index())
    }

    fn highlighted_key(&self, cx: &gpui::App) -> Option<usize> {
        self.menu
            .as_ref()
            .and_then(|(menu, _)| menu.read(cx).highlighted_key())
    }
}

impl Render for MenuHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        with_tab_navigation(div().size_full(), &self.root)
            .child(div().id("opener").track_focus(&self.opener).size_10())
            .children(self.menu.iter().map(|(menu, _)| menu.clone()))
    }
}

#[gpui::test]
fn a_menu_wraps_jumps_types_ahead_chooses_and_gives_focus_back(cx: &mut TestAppContext) {
    set_up(cx);
    let (harness, cx) = cx.add_window_view(|_, cx| MenuHarness {
        root: cx.focus_handle(),
        opener: cx.focus_handle(),
        menu: None,
        chosen: Vec::new(),
        key_glyphs: Vec::new(),
    });
    let opener = harness.read_with(cx, |harness, _| harness.opener.clone());
    cx.update(|window, cx| window.focus(&opener, cx));
    cx.update(|window, cx| harness.update(cx, |harness, cx| harness.open(window, cx)));
    cx.run_until_parked();
    let highlighted = |cx: &mut VisualTestContext| harness.read_with(cx, MenuHarness::highlighted);

    assert_eq!(
        highlighted(cx),
        Some(0),
        "opened from a button: the first item"
    );
    press(cx, "up");
    assert_eq!(highlighted(cx), Some(3), "Up wraps to the last item");
    press(cx, "down");
    assert_eq!(highlighted(cx), Some(0), "Down wraps to the first item");
    press(cx, "end");
    assert_eq!(highlighted(cx), Some(3));
    press(cx, "home");
    assert_eq!(highlighted(cx), Some(0));
    press(cx, "e");
    assert_eq!(highlighted(cx), Some(1), "type-ahead ignores the accent");
    press(cx, "e");
    assert_eq!(highlighted(cx), Some(2), "typing it again cycles");

    press(cx, "enter");
    harness.read_with(cx, |harness, _| {
        assert!(harness.menu.is_none(), "choosing closes the menu");
        assert_eq!(harness.chosen, vec![SharedString::from("Éditer")]);
    });
    assert!(cx.update(|window, _| opener.is_focused(window)));

    cx.update(|window, cx| harness.update(cx, |harness, cx| harness.open(window, cx)));
    cx.run_until_parked();
    press(cx, "escape");
    harness.read_with(cx, |harness, _| {
        assert!(harness.menu.is_none(), "Esc closes the menu");
        assert_eq!(harness.chosen.len(), 1, "without choosing");
    });
    assert!(cx.update(|window, _| opener.is_focused(window)));

    // Tab is bound to focus navigation, so the menu must close on the action, not the raw key.
    for key in ["tab", "shift-tab"] {
        cx.update(|window, cx| harness.update(cx, |harness, cx| harness.open(window, cx)));
        cx.run_until_parked();
        press(cx, key);
        harness.read_with(cx, |harness, _| {
            assert!(harness.menu.is_none(), "{key} closes the menu");
            assert_eq!(harness.chosen.len(), 1, "without choosing");
        });
        assert!(
            cx.update(|window, _| opener.is_focused(window)),
            "{key} gives focus back to the opener"
        );
    }
}

#[gpui::test]
fn the_row_of_quick_keys_takes_left_right_and_down_and_chooses_with_enter(cx: &mut TestAppContext) {
    set_up(cx);
    let (harness, cx) = cx.add_window_view(|_, cx| MenuHarness {
        root: cx.focus_handle(),
        opener: cx.focus_handle(),
        menu: None,
        chosen: Vec::new(),
        key_glyphs: vec!["👍", "❤️", "😂"],
    });
    let opener = harness.read_with(cx, |harness, _| harness.opener.clone());
    cx.update(|window, cx| window.focus(&opener, cx));
    cx.update(|window, cx| harness.update(cx, |harness, cx| harness.open(window, cx)));
    cx.run_until_parked();
    let focus = |cx: &mut VisualTestContext| {
        harness.read_with(cx, |harness, cx| {
            (harness.highlighted_key(cx), harness.highlighted(cx))
        })
    };

    assert_eq!(
        focus(cx),
        (None, Some(0)),
        "the first item, as without keys"
    );
    press(cx, "up");
    assert_eq!(
        focus(cx),
        (Some(0), None),
        "Up from the first item reaches the keys"
    );
    press(cx, "right");
    press(cx, "right");
    assert_eq!(focus(cx), (Some(2), None));
    press(cx, "right");
    assert_eq!(focus(cx), (Some(0), None), "Right wraps");
    press(cx, "left");
    assert_eq!(focus(cx), (Some(2), None), "Left wraps");
    press(cx, "down");
    assert_eq!(focus(cx), (None, Some(0)), "Down goes to the first item");
    press(cx, "up");
    press(cx, "s");
    assert_eq!(
        focus(cx),
        (None, Some(3)),
        "a letter typed on the keys moves to its item"
    );
    press(cx, "home");
    press(cx, "up");
    press(cx, "right");
    press(cx, "enter");
    harness.read_with(cx, |harness, _| {
        assert!(harness.menu.is_none(), "a key closes the menu");
        assert_eq!(harness.chosen, vec![SharedString::from("❤️")]);
    });
    assert!(cx.update(|window, _| opener.is_focused(window)));
}

struct DialogHarness {
    root: FocusHandle,
    opener: FocusHandle,
    dialog: Option<(Entity<ModalDialog>, Subscription)>,
    submissions: usize,
}

impl DialogHarness {
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = cx.new(|cx| {
            ModalDialog::new("Delete #general?", "Cancel", window, cx).submit(
                "Delete channel",
                "Deleting…",
                true,
            )
        });
        let subscription =
            cx.subscribe(
                &dialog,
                |harness, _, event: &ModalDialogEvent, cx| match event {
                    ModalDialogEvent::Closed => {
                        harness.dialog = None;
                        cx.notify();
                    }
                    ModalDialogEvent::Submitted => harness.submissions += 1,
                },
            );
        self.dialog = Some((dialog, subscription));
        cx.notify();
    }
}

impl Render for DialogHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        with_tab_navigation(div().size_full(), &self.root)
            .child(Button::new("opener", "Delete").track_focus(&self.opener))
            .child(Button::new("outside", "Outside"))
            .children(self.dialog.iter().map(|(dialog, _)| dialog.clone()))
    }
}

#[gpui::test]
fn a_dialog_traps_tab_closes_on_esc_unless_busy_and_gives_focus_back(cx: &mut TestAppContext) {
    set_up(cx);
    let (harness, cx) = cx.add_window_view(|_, cx| DialogHarness {
        root: cx.focus_handle(),
        opener: cx.focus_handle(),
        dialog: None,
        submissions: 0,
    });
    cx.run_until_parked();
    let opener = harness.read_with(cx, |harness, _| harness.opener.clone());
    cx.update(|window, cx| window.focus(&opener, cx));
    cx.update(|window, cx| harness.update(cx, |harness, cx| harness.open(window, cx)));
    cx.run_until_parked();
    let dialog = harness.read_with(cx, |harness, _| {
        harness.dialog.as_ref().map(|(dialog, _)| dialog.clone())
    });
    let Some(dialog) = dialog else {
        panic!("the dialog opened");
    };
    let is_inside = |cx: &mut VisualTestContext| {
        let container = dialog.read_with(cx, gpui::Focusable::focus_handle);
        cx.update(|window, cx| container.contains_focused(window, cx))
    };

    assert!(is_inside(cx), "a destructive dialog starts on Cancel");
    for _ in 0..5 {
        press(cx, "tab");
        assert!(is_inside(cx), "Tab never leaves the dialog");
    }
    for _ in 0..5 {
        press(cx, "shift-tab");
        assert!(is_inside(cx), "Shift+Tab never leaves the dialog");
    }

    dialog.update(cx, |dialog, cx| dialog.set_busy(true, cx));
    press(cx, "escape");
    assert!(
        harness.read_with(cx, |harness, _| harness.dialog.is_some()),
        "a busy dialog stays open"
    );
    dialog.update(cx, |dialog, cx| dialog.set_busy(false, cx));
    press(cx, "escape");
    assert!(harness.read_with(cx, |harness, _| harness.dialog.is_none()));
    assert!(
        cx.update(|window, _| opener.is_focused(window)),
        "focus is back on the opener"
    );
}

#[gpui::test]
fn enter_on_the_dialogs_action_submits_it_once(cx: &mut TestAppContext) {
    set_up(cx);
    let (harness, cx) = cx.add_window_view(|_, cx| DialogHarness {
        root: cx.focus_handle(),
        opener: cx.focus_handle(),
        dialog: None,
        submissions: 0,
    });
    cx.run_until_parked();
    cx.update(|window, cx| harness.update(cx, |harness, cx| harness.open(window, cx)));
    cx.run_until_parked();
    // Cancel holds focus first; Tab reaches the action.
    press(cx, "tab");
    press(cx, "enter");
    assert_eq!(harness.read_with(cx, |harness, _| harness.submissions), 1);
}

struct TallBody;

impl Render for TallBody {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().h(gpui::px(TALL_BODY_HEIGHT))
    }
}

/// Far taller than any window, so only a scrolling body keeps the footer on screen.
const TALL_BODY_HEIGHT: f32 = 4000.0;
const SMALL_WINDOW_HEIGHT: f32 = 480.0;

#[gpui::test]
fn a_tall_dialog_scrolls_its_body_and_keeps_its_buttons_visible(cx: &mut TestAppContext) {
    set_up(cx);
    let (_dialog, cx) = cx.add_window_view(|window, cx| {
        let body = cx.new(|_| TallBody);
        ModalDialog::new("Create a poll", "Cancel", window, cx)
            .submit("Create", "Creating…", false)
            .body(body.into())
    });
    cx.simulate_resize(gpui::size(gpui::px(800.0), gpui::px(SMALL_WINDOW_HEIGHT)));
    cx.run_until_parked();

    let footer = cx
        .debug_bounds("dialog-footer")
        .unwrap_or_else(|| panic!("the footer was not drawn"));
    assert!(
        footer.size.height > gpui::px(0.0),
        "the footer keeps its height"
    );
    assert!(
        footer.bottom() <= gpui::px(SMALL_WINDOW_HEIGHT),
        "the footer stays inside the window, at {:?}",
        footer.bottom()
    );
}

const VOLUME_BOUNDS: RangeBounds = RangeBounds {
    minimum: 0.0,
    maximum: 200.0,
    step: 1.0,
};
const RANGE_WINDOW_WIDTH: f32 = 400.0;
/// Narrower than the window, so the pointer can leave the track sideways.
const RANGE_FIELD_WIDTH: f32 = 200.0;

struct RangeHarness {
    value: f32,
}

impl Render for RangeHarness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        div().p(gpui::px(RANGE_FIELD_WIDTH / 4.0)).child(
            div()
                .debug_selector(|| "range-field".to_owned())
                .w(gpui::px(RANGE_FIELD_WIDTH))
                .child(
                    RangeField::new("volume", "Volume", self.value, VOLUME_BOUNDS, |value| {
                        SharedString::from(format!("{value} %"))
                    })
                    .on_change(move |value, _, cx| {
                        entity.update(cx, |harness, cx| {
                            harness.value = value;
                            cx.notify();
                        });
                    }),
                ),
        )
    }
}

#[gpui::test]
fn a_slider_drag_follows_the_pointer_outside_the_track_until_release(cx: &mut TestAppContext) {
    set_up(cx);
    let (harness, cx) = cx.add_window_view(|_, _| RangeHarness { value: 0.0 });
    cx.simulate_resize(gpui::size(gpui::px(RANGE_WINDOW_WIDTH), gpui::px(300.0)));
    cx.run_until_parked();
    let field = cx
        .debug_bounds("range-field")
        .unwrap_or_else(|| panic!("the range field was not drawn"));
    // The track is the field's bottom row.
    let on_track = gpui::point(field.center().x, field.bottom() - gpui::px(2.0));
    let value = |cx: &mut VisualTestContext| harness.read_with(cx, |harness, _| harness.value);

    cx.simulate_mouse_down(on_track, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(value(cx), 100.0, "a press in the middle picks the middle");

    let past_the_end_and_below = gpui::point(
        gpui::px(RANGE_WINDOW_WIDTH - 1.0),
        field.bottom() + gpui::px(80.0),
    );
    cx.simulate_mouse_move(
        past_the_end_and_below,
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(
        value(cx),
        200.0,
        "the drag follows the pointer off the track"
    );

    cx.simulate_mouse_up(
        past_the_end_and_below,
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    cx.simulate_mouse_move(
        gpui::point(gpui::px(1.0), on_track.y),
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(value(cx), 200.0, "a release ends the drag");
}

struct SettingsSheetHarness {
    root: FocusHandle,
    container: FocusHandle,
    page: FocusHandle,
    items: [FocusHandle; 3],
    chosen: Option<usize>,
    close_requests: usize,
}

impl Render for SettingsSheetHarness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let choose_entity = cx.entity();
        let close_entity = cx.entity();
        let entries = ["Overview", "Roles", "Delete server"]
            .into_iter()
            .zip(&self.items)
            .enumerate()
            .map(|(index, (label, focus_handle))| {
                SettingsNavEntry::Item(SettingsNavItem {
                    icon: None,
                    label: label.into(),
                    focus_handle: focus_handle.clone(),
                    is_selected: Some(index) == self.chosen,
                    is_danger: index == 2,
                })
            })
            .collect();
        with_tab_navigation(div().size_full(), &self.root).child(
            SettingsSheet::new(
                "sheet",
                SettingsSheetLabels {
                    label: "Server settings, Club".into(),
                    title: "Server settings".into(),
                    back: "Back".into(),
                    close: "Close settings".into(),
                    escape_key: "Esc".into(),
                },
                self.container.clone(),
                self.page.clone(),
            )
            .entries(entries)
            .page("Overview", div().into_any_element())
            .on_choose(move |index, _, cx| {
                choose_entity.update(cx, |harness, cx| {
                    harness.chosen = Some(index);
                    cx.notify();
                });
            })
            .on_request_close(move |_, cx| {
                close_entity.update(cx, |harness, _| harness.close_requests += 1);
            }),
        )
    }
}

#[gpui::test]
fn arrows_move_between_settings_sections_enter_chooses_and_escape_asks_to_close(
    cx: &mut TestAppContext,
) {
    set_up(cx);
    let (harness, cx) = cx.add_window_view(|_, cx| SettingsSheetHarness {
        root: cx.focus_handle(),
        container: cx.focus_handle(),
        page: cx.focus_handle(),
        items: std::array::from_fn(|_| cx.focus_handle()),
        chosen: None,
        close_requests: 0,
    });
    let first = harness.read_with(cx, |harness, _| harness.items[0].clone());
    activate(cx, &first);
    press(cx, "down");
    press(cx, "enter");
    assert_eq!(harness.read_with(cx, |harness, _| harness.chosen), Some(1));
    press(cx, "up");
    press(cx, "up");
    press(cx, "space");
    assert_eq!(
        harness.read_with(cx, |harness, _| harness.chosen),
        Some(2),
        "Up wraps from the first section to the last item"
    );
    press(cx, "escape");
    assert_eq!(
        harness.read_with(cx, |harness, _| harness.close_requests),
        1
    );
}
