//! Home headless: the Friends space, the people picker and a group's side sheet.

use gpui::{
    AppContext as _, Entity, InputEvent as _, KeyUpEvent, Keystroke, TestAppContext,
    VisualTestContext, WindowAppearance, px, size,
};
use mellow_client_core::shared_logic::context_menus_people::{GroupMenuAction, PersonMenuAction};
use mellow_client_core::shared_logic::friends::FriendsTab;
use mellow_client_core::state::ClientState;
use mellow_protocol::{DirectMessageChannel, Relationship, RelationshipKind, Snowflake};

use super::{FriendsPane, FriendsPaneEvent, PersonMenuRequest};
use crate::components::{MenuOrigin, bind_tab_navigation};
use crate::navigation::Place;
use crate::session::Session;
use crate::shell::{DuskShell, bind_shell_keys};
use crate::shell_fixtures::{ANA, ME, ZOE, person, sample_state};
use crate::strings_pending_i18n::{ActiveStrings, ENGLISH};
use crate::theme::ActiveTheme;
use crate::theme::tokens::BREAKPOINT_NAVIGATOR;

const LEA: Snowflake = Snowflake::from_raw(1003);
const GROUP: Snowflake = Snowflake::from_raw(60);

/// The sample world with two friends, a request waiting and a group the reader owns.
fn home_state() -> ClientState {
    let mut state = sample_state();
    for (user, kind) in [
        (person(ANA, "ana", "Ana"), RelationshipKind::Friend),
        (person(ZOE, "zoe", "Zoé"), RelationshipKind::Friend),
        (person(LEA, "lea", "Léa"), RelationshipKind::IncomingRequest),
    ] {
        state.apply_relationship(Relationship {
            user,
            kind,
            since_unix_milliseconds: 0,
        });
    }
    state.upsert_direct_message_channel(DirectMessageChannel {
        id: GROUP,
        recipients: vec![person(ANA, "ana", "Ana"), person(ZOE, "zoe", "Zoé")],
        last_message_id: None,
        owner_id: Some(ME),
        name: "Book club".to_owned(),
        is_archived: false,
    });
    state
}

/// A shell at Home over `home_state`, in a window of `width` × 800.
fn open_home(cx: &mut TestAppContext, width: f32) -> (Entity<DuskShell>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_global(ActiveStrings(&ENGLISH));
        cx.set_global(ActiveTheme::for_appearance(WindowAppearance::Dark));
        bind_tab_navigation(cx);
        bind_shell_keys(cx);
    });
    let session = cx.new(|_| Session::signed_out_kept_in_memory_only());
    session.update(cx, |session, _| *session.state_mut() = home_state());
    let (shell, cx) = cx.add_window_view(|window, cx| DuskShell::new(session, window, cx));
    cx.simulate_resize(size(px(width), px(800.0)));
    cx.update(|window, _| window.activate_window());
    shell.update_in(cx, |shell, window, cx| {
        shell.open_place(None, None, window, cx);
    });
    cx.run_until_parked();
    (shell, cx)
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

fn friends_tab(shell: &Entity<DuskShell>, cx: &mut VisualTestContext) -> FriendsTab {
    shell.read_with(cx, |shell, cx| {
        shell.home().read(cx).friends_pane().read(cx).tab()
    })
}

#[gpui::test]
fn home_opens_on_the_friends_space_in_both_layouts(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.navigation().place()),
        Some(Place::Home {
            conversation_id: None
        })
    );
    assert!(cx.debug_bounds("friends-pane").is_some());
    assert_eq!(friends_tab(&shell, cx), FriendsTab::Online);

    // In the drawer layout the tabs move under the header; the pane stays.
    cx.simulate_resize(size(px(BREAKPOINT_NAVIGATOR - 1.0), px(800.0)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("friends-pane").is_some());
}

#[gpui::test]
fn the_friends_tabs_move_with_arrows_home_and_end(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    let pane = shell.read_with(cx, |shell, cx| shell.home().read(cx).friends_pane().clone());
    pane.update_in(cx, FriendsPane::focus_start);
    press(cx, "right");
    assert_eq!(friends_tab(&shell, cx), FriendsTab::All);
    press(cx, "end");
    assert_eq!(friends_tab(&shell, cx), FriendsTab::Add);
    press(cx, "right");
    assert_eq!(friends_tab(&shell, cx), FriendsTab::Online);
    press(cx, "left");
    press(cx, "home");
    assert_eq!(friends_tab(&shell, cx), FriendsTab::Online);
}

#[gpui::test]
fn the_people_picker_picks_by_search_and_takes_back_with_backspace(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    shell.update_in(cx, DuskShell::open_new_message);
    cx.run_until_parked();
    let picker = shell
        .read_with(cx, |shell, cx| {
            shell
                .home()
                .read(cx)
                .picker
                .as_ref()
                .map(|(picker, _)| picker.clone())
        })
        .expect("the picker opens");
    assert!(cx.debug_bounds("people-picker").is_some());
    let picked_ids =
        |cx: &mut VisualTestContext| picker.read_with(cx, |picker, _| picker.picked_ids().to_vec());

    // The search has focus: Enter picks the first friend found and clears it.
    cx.simulate_input("zo");
    press(cx, "enter");
    assert_eq!(picked_ids(cx), vec![ZOE]);
    cx.simulate_input("an");
    press(cx, "enter");
    assert_eq!(picked_ids(cx), vec![ZOE, ANA]);
    // Backspace in the empty search takes back the last friend picked.
    press(cx, "backspace");
    assert_eq!(picked_ids(cx), vec![ZOE]);
}

#[gpui::test]
fn the_new_message_footer_shares_a_narrow_window_s_width(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 360.0);
    shell.update_in(cx, DuskShell::open_new_message);
    cx.run_until_parked();
    let footer = cx.debug_bounds("dialog-footer").expect("the framed footer");
    let cancel = cx.debug_bounds("dialog-frame-cancel").expect("Cancel");
    let submit = cx.debug_bounds("dialog-frame-submit").expect("the action");
    // Cancel and the action fill the row between them: no gap left beside either.
    let filled = submit.right() - cancel.left();
    let room = footer.size.width
        - px(2.0 * crate::theme::tokens::COMPONENT_DIALOG_FRAME_FOOTER_PADDING_INLINE);
    assert!(
        (filled - room).abs() < px(1.0),
        "filled {filled:?} of {room:?} (Cancel {cancel:?}, action {submit:?})"
    );
}

#[gpui::test]
fn a_group_shows_its_members_in_the_side_sheet(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    shell.update_in(cx, |shell, window, cx| {
        shell.open_channel(GROUP, window, cx);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("side-sheet").is_none());
    let modifier = if cfg!(target_os = "macos") {
        "cmd-u"
    } else {
        "ctrl-u"
    };
    press(cx, modifier);
    assert!(cx.debug_bounds("side-sheet").is_some());

    // A one-to-one conversation has no member sheet.
    shell.update_in(cx, |shell, window, cx| {
        shell.open_channel(crate::shell_fixtures::CONVERSATION_ANA, window, cx);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("side-sheet").is_none());
}

fn is_group_dialog_open(shell: &Entity<DuskShell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |shell, cx| shell.home().read(cx).group_dialog.is_some())
}

#[gpui::test]
fn renaming_a_group_to_its_own_name_closes_without_asking_the_instance(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    let home = shell.read_with(cx, |shell, _| shell.home().clone());
    home.update_in(cx, |home, window, cx| {
        home.ask_to_rename_group(GROUP, window, cx);
    });
    cx.run_until_parked();
    assert!(is_group_dialog_open(&shell, cx));
    // The field starts with "Book club"; the session is signed out, so a request would hang.
    press(cx, "enter");
    assert!(!is_group_dialog_open(&shell, cx));
}

#[gpui::test]
fn a_remove_dialog_closes_when_its_person_left_the_group_meanwhile(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    let home = shell.read_with(cx, |shell, _| shell.home().clone());
    home.update_in(cx, |home, window, cx| {
        home.ask_to_remove_from_group(GROUP, person(ZOE, "zoe", "Zoé"), window, cx);
    });
    cx.run_until_parked();
    assert!(is_group_dialog_open(&shell, cx));

    // Someone else's change: Ana leaves, the dialog about Zoé stays.
    let session = home.read_with(cx, |home, _| home.session.clone());
    let keep_only = |recipients: Vec<_>, cx: &mut VisualTestContext| {
        session.update(cx, |session, cx| {
            session
                .state_mut()
                .upsert_direct_message_channel(DirectMessageChannel {
                    id: GROUP,
                    recipients,
                    last_message_id: None,
                    owner_id: Some(ME),
                    name: "Book club".to_owned(),
                    is_archived: false,
                });
            cx.notify();
        });
        cx.run_until_parked();
    };
    keep_only(vec![person(ZOE, "zoe", "Zoé")], cx);
    assert!(is_group_dialog_open(&shell, cx));
    // Zoé leaves too: there is no one to remove any more.
    keep_only(vec![person(LEA, "lea", "Léa")], cx);
    assert!(!is_group_dialog_open(&shell, cx));
}

// ---- Context menus ----

fn is_menu_open(shell: &Entity<DuskShell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |shell, cx| shell.home().read(cx).menu.is_some())
}

fn clipboard_text(cx: &mut VisualTestContext) -> String {
    cx.read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default()
}

const SOMEWHERE: MenuOrigin = MenuOrigin::Point { x: 40.0, y: 40.0 };

#[gpui::test]
fn shift_f10_or_the_menu_key_on_a_friend_row_opens_their_menu_and_esc_closes_it(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = open_home(cx, 1280.0);
    let pane = shell.read_with(cx, |shell, cx| shell.home().read(cx).friends_pane().clone());
    for key in ["shift-f10", "menu"] {
        pane.update_in(cx, |pane, window, cx| pane.focus_row_at(0, window, cx));
        cx.run_until_parked();
        assert!(!is_menu_open(&shell, cx));
        press(cx, key);
        assert!(is_menu_open(&shell, cx), "{key} opens the person's menu");
        press(cx, "escape");
        assert!(!is_menu_open(&shell, cx));
    }
}

#[gpui::test]
fn a_persons_menu_copies_their_id_and_says_so(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    let home = shell.read_with(cx, |shell, _| shell.home().clone());
    let request = PersonMenuRequest::new(person(ANA, "ana", "Ana"), SOMEWHERE);
    home.update_in(cx, |home, window, cx| {
        home.open_person_menu(request.clone(), window, cx);
    });
    assert!(is_menu_open(&shell, cx));
    home.update_in(cx, |home, window, cx| {
        home.run_person_action(PersonMenuAction::CopyUserId, &request, window, cx);
    });
    assert_eq!(clipboard_text(cx), ANA.raw().to_string());
    assert_eq!(
        home.read_with(cx, |home, _| home.announcement.clone()),
        "User ID copied."
    );
}

#[gpui::test]
fn block_from_a_persons_menu_asks_first_in_a_dialog_drawn_over_the_window(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    let home = shell.read_with(cx, |shell, _| shell.home().clone());
    let request = PersonMenuRequest::new(person(ZOE, "zoe", "Zoé"), SOMEWHERE);
    home.update_in(cx, |home, window, cx| {
        home.run_person_action(PersonMenuAction::Block, &request, window, cx);
    });
    cx.run_until_parked();
    let is_asking = home.read_with(cx, |home, cx| {
        home.friends_pane.read(cx).confirmation_dialog().is_some()
    });
    assert!(is_asking);
    press(cx, "escape");
    let is_asking = home.read_with(cx, |home, cx| {
        home.friends_pane.read(cx).confirmation_dialog().is_some()
    });
    assert!(!is_asking, "Esc cancels: nothing was blocked");
}

#[gpui::test]
fn a_groups_menu_renames_it_and_copies_its_id(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    let home = shell.read_with(cx, |shell, _| shell.home().clone());
    home.update_in(cx, |home, window, cx| {
        home.open_group_menu(GROUP, SOMEWHERE, None, window, cx);
    });
    assert!(is_menu_open(&shell, cx));
    home.update_in(cx, |home, window, cx| {
        home.run_group_action(GroupMenuAction::CopyChannelId, GROUP, window, cx);
    });
    assert_eq!(clipboard_text(cx), GROUP.raw().to_string());
    home.update_in(cx, |home, window, cx| {
        home.run_group_action(GroupMenuAction::RenameGroup, GROUP, window, cx);
    });
    cx.run_until_parked();
    assert!(is_group_dialog_open(&shell, cx));
}

#[gpui::test]
fn a_menu_change_that_fails_is_said_in_the_notice_bar(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    let home = shell.read_with(cx, |shell, _| shell.home().clone());
    // Signed out: the instance cannot be asked, as when it is unreachable.
    let request = PersonMenuRequest::new(person(LEA, "lea", "Léa"), SOMEWHERE);
    home.update_in(cx, |home, window, cx| {
        home.run_person_action(PersonMenuAction::AcceptRequest, &request, window, cx);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("shell-notice-bar").is_some());
}

#[gpui::test]
fn a_friend_rows_menu_knows_its_row_so_focus_can_land_in_its_place(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    let pane = shell.read_with(cx, |shell, cx| shell.home().read(cx).friends_pane().clone());
    let opened = std::rc::Rc::new(std::cell::RefCell::new(None));
    let seen = opened.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&pane, move |_, event: &FriendsPaneEvent, _| {
            if let FriendsPaneEvent::OpenPersonMenu(request) = event {
                *seen.borrow_mut() = Some(request.friends_row_index);
            }
        })
    });
    pane.update_in(cx, |pane, window, cx| pane.focus_row_at(0, window, cx));
    cx.run_until_parked();
    press(cx, "shift-f10");
    assert_eq!(*opened.borrow(), Some(Some(0)));
}

#[gpui::test]
fn an_item_the_menu_no_longer_offers_does_nothing(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    let home = shell.read_with(cx, |shell, _| shell.home().clone());
    let lea = person(LEA, "lea", "Léa");
    let request = PersonMenuRequest::new(lea.clone(), SOMEWHERE);
    home.update_in(cx, |home, window, cx| {
        home.open_person_menu(request.clone(), window, cx);
    });
    // Léa's request is accepted elsewhere while her menu shows Accept and Ignore.
    let session = home.read_with(cx, |home, _| home.session.clone());
    session.update(cx, |session, _| {
        session.state_mut().apply_relationship(Relationship {
            user: lea,
            kind: RelationshipKind::Friend,
            since_unix_milliseconds: 0,
        });
    });
    home.update_in(cx, |home, window, cx| {
        home.run_person_action(PersonMenuAction::IgnoreRequest, &request, window, cx);
    });
    cx.run_until_parked();
    // Signed out, a change that ran would fail into the notice bar.
    assert!(cx.debug_bounds("shell-notice-bar").is_none());
}

// ---- Archiving and deleting conversations (ADR-0070) ----

/// The pointer over the pebble at the conversation row's end (shown on hover), then a click.
fn click_pebble(cx: &mut VisualTestContext, selector: &'static str, modifiers: gpui::Modifiers) {
    let centre = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("`{selector}` was not drawn"))
        .center();
    cx.simulate_mouse_move(centre, None, gpui::Modifiers::none());
    cx.run_until_parked();
    cx.simulate_click(centre, modifiers);
    cx.run_until_parked();
}

fn conversation_error(shell: &Entity<DuskShell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |shell, _| {
        shell.conversation_error().unwrap_or_default().to_owned()
    })
}

#[gpui::test]
fn the_pebble_archives_and_shift_click_deletes_without_asking(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    // Signed out, the instance cannot answer: what was asked shows in the notice bar's reason.
    click_pebble(cx, "conversation-pebble", gpui::Modifiers::none());
    let after_click = conversation_error(&shell, cx);
    click_pebble(cx, "conversation-pebble", gpui::Modifiers::shift());
    let after_shift_click = conversation_error(&shell, cx);

    assert!(
        after_click.starts_with("Couldn't archive the conversation"),
        "{after_click}"
    );
    assert!(
        after_shift_click.starts_with("Couldn't delete the conversation"),
        "{after_shift_click}"
    );
    assert!(
        !is_group_dialog_open(&shell, cx),
        "Shift+click deletes without the dialog"
    );
}

#[gpui::test]
fn archived_conversations_fold_under_their_own_header(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    assert!(cx.debug_bounds("archived-conversations-header").is_none());
    let session = shell.read_with(cx, |shell, cx| shell.home().read(cx).session.clone());
    session.update(cx, |session, cx| {
        session
            .state_mut()
            .set_conversation_archived(GROUP, true, None);
        cx.notify();
    });
    cx.run_until_parked();
    // Folded at first: the header, not the row.
    assert!(cx.debug_bounds("archived-conversations-header").is_some());
    assert!(cx.debug_bounds("archived-conversation-pebble").is_none());

    let header = cx
        .debug_bounds("archived-conversations-header")
        .expect("drawn")
        .center();
    cx.simulate_click(header, gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("archived-conversation-pebble").is_some());
    // Its pebble brings it back; signed out, the instance's refusal says so.
    click_pebble(cx, "archived-conversation-pebble", gpui::Modifiers::none());
    let error = conversation_error(&shell, cx);
    assert!(
        error.starts_with("Couldn't unarchive the conversation"),
        "{error}"
    );
}

#[gpui::test]
fn deleting_from_a_groups_menu_asks_first_in_the_danger_dialog(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    let home = shell.read_with(cx, |shell, _| shell.home().clone());
    home.update_in(cx, |home, window, cx| {
        home.open_group_menu(GROUP, SOMEWHERE, None, window, cx);
    });
    home.update_in(cx, |home, window, cx| {
        home.run_group_action(GroupMenuAction::DeleteConversation, GROUP, window, cx);
    });
    cx.run_until_parked();
    assert!(
        is_group_dialog_open(&shell, cx),
        "the danger dialog asks first"
    );
}

#[gpui::test]
fn a_double_click_on_the_pebble_does_nothing_more_than_its_first_click(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    let centre = cx
        .debug_bounds("conversation-pebble")
        .expect("drawn")
        .center();
    cx.simulate_mouse_move(centre, None, gpui::Modifiers::none());
    cx.run_until_parked();
    // Only the second click of a Shift+double click: it would land on the row moved up.
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: centre,
        modifiers: gpui::Modifiers::shift(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        button: gpui::MouseButton::Left,
        position: centre,
        modifiers: gpui::Modifiers::shift(),
        click_count: 2,
    });
    cx.run_until_parked();
    assert_eq!(conversation_error(&shell, cx), "", "nothing was asked");
}

#[gpui::test]
fn focus_leaves_a_row_the_pebble_took_away_for_its_neighbour(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    // The first row's pebble: its change is asked (refused here, signed out)...
    click_pebble(cx, "conversation-pebble", gpui::Modifiers::none());
    let pending = shell.read_with(cx, |shell, _| shell.pending_pebble_focus_for_tests());
    let (acted_id, neighbour) = pending.expect("the pebble remembers where focus goes");
    let neighbour = neighbour.expect("another row is there");
    // ...and once the instance agrees, focus goes to the row beside it.
    let home = shell.read_with(cx, |shell, _| shell.home().clone());
    home.update(cx, |_, cx| cx.emit(super::HomeEvent::PebbleDone(acted_id)));
    cx.run_until_parked();
    let target = shell
        .read_with(cx, |shell, _| shell.pebble_focus_target())
        .unwrap_or_else(|| panic!("focus was not moved to {neighbour:?}"));
    let is_focused = cx.update(|window, _| target.is_focused(window));
    assert!(is_focused, "focus is on {neighbour:?}");
    // The row's own handle: its menu key opens the conversation's menu.
    press(cx, "shift-f10");
    assert!(is_menu_open(&shell, cx), "the neighbour row has focus");
}

#[gpui::test]
fn the_open_conversation_deleted_by_someone_else_is_said_deleted(cx: &mut TestAppContext) {
    let (shell, cx) = open_home(cx, 1280.0);
    shell.update_in(cx, |shell, window, cx| {
        shell.open_place(None, Some(GROUP), window, cx);
    });
    cx.run_until_parked();
    let session = shell.read_with(cx, |shell, cx| shell.home().read(cx).session.clone());
    session.update(cx, |session, cx| {
        let change = session.state_mut().apply_event(
            mellow_protocol::GatewayEvent::DirectMessageChannelDelete {
                id: GROUP,
                is_deleted_for_everyone: true,
            },
            0,
        );
        cx.emit(crate::session::StateChanged(vec![change]));
    });
    cx.run_until_parked();
    let announcement = shell.read_with(cx, |shell, cx| shell.home().read(cx).announcement.clone());
    assert_eq!(announcement, "The conversation “Book club” was deleted.");
}
