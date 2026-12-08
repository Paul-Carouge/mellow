//! Headless behaviour of the composer: keys, sending, editing, suggestions and drafts.

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, TestAppContext, VisualTestContext, Window, WindowAppearance, div,
};
use std::path::PathBuf;

use mellow_protocol::{PublicUser, Snowflake};

use super::{
    Cancelled, ComposedMessage, Composer, ComposerEvent, DRAFT_WRITE_DELAY,
    MAXIMUM_ATTACHMENTS_PER_MESSAGE, PasteAction, ReplyTarget, SavedDraftsFile, TrayItemStatus,
    bind_composer_keys, paste_action, read_file_within, typing_sound,
};
use crate::components::bind_tab_navigation;
use crate::theme::ActiveTheme;

struct Harness {
    composer: Entity<Composer>,
    events: Vec<ComposerEvent>,
    _subscription: Subscription,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_end()
            .child(self.composer.clone())
    }
}

fn channel(id: u64) -> Snowflake {
    Snowflake::from_raw(id)
}

fn person(id: u64, username: &str) -> PublicUser {
    PublicUser {
        id: Snowflake::from_raw(id),
        username: username.to_owned(),
        display_name: String::new(),
        avatar: None,
        banner: None,
    }
}

/// A composer open on channel 1, focused, as the chat pane leaves it.
fn open_composer(cx: &mut TestAppContext) -> (Entity<Harness>, &mut VisualTestContext) {
    cx.update(|cx| {
        cx.set_global(ActiveTheme::for_appearance(WindowAppearance::Dark));
        gpui_component::init(cx);
        bind_tab_navigation(cx);
        bind_composer_keys(cx);
    });
    let (harness, cx) = cx.add_window_view(|window, cx| {
        let composer = cx.new(|cx| Composer::new(window, cx));
        let subscription = cx.subscribe(&composer, |harness: &mut Harness, _, event, _| {
            harness.events.push(event.clone());
        });
        Harness {
            composer,
            events: Vec::new(),
            _subscription: subscription,
        }
    });
    let composer = composer_of(&harness, cx);
    cx.update(|window, cx| {
        window.activate_window();
        composer.update(cx, |composer, cx| {
            composer.set_channel(Some(channel(1)), "Message #general".into(), window, cx);
            composer.focus(window, cx);
        });
    });
    cx.run_until_parked();
    (harness, cx)
}

fn composer_of(harness: &Entity<Harness>, cx: &mut VisualTestContext) -> Entity<Composer> {
    harness.read_with(cx, |harness, _| harness.composer.clone())
}

fn text(harness: &Entity<Harness>, cx: &mut VisualTestContext) -> String {
    let composer = composer_of(harness, cx);
    composer.read_with(cx, Composer::text)
}

fn take_events(harness: &Entity<Harness>, cx: &mut VisualTestContext) -> Vec<ComposerEvent> {
    harness.update(cx, |harness, _| std::mem::take(&mut harness.events))
}

fn without_typing(events: Vec<ComposerEvent>) -> Vec<ComposerEvent> {
    events
        .into_iter()
        .filter(|event| !matches!(event, ComposerEvent::Typing { .. }))
        .collect()
}

#[gpui::test]
fn an_empty_composer_is_as_tall_as_the_user_card(cx: &mut TestAppContext) {
    // ADR-0022 §4: the field's line is the text input's, so padding it to the message type's
    // line height made the box taller than the dock.
    let (_harness, cx) = open_composer(cx);
    let composer = cx
        .debug_bounds("composer")
        .expect("the composer's box is drawn");
    assert_eq!(
        composer.size.height,
        gpui::px(crate::theme::tokens::SIZE_DOCK_HEIGHT)
    );
}

#[gpui::test]
fn enter_sends_the_trimmed_text_and_shift_enter_writes_a_new_line(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    cx.simulate_input("hi");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("there");
    assert_eq!(text(&harness, cx), "hi\nthere");

    cx.simulate_keystrokes("enter");

    assert_eq!(
        without_typing(take_events(&harness, cx)),
        [ComposerEvent::Send(ComposedMessage {
            channel_id: channel(1),
            text: "hi\nthere".into(),
            reply_to: None,
            attachments: Vec::new(),
        })]
    );
    assert_eq!(text(&harness, cx), "");
    // An empty field sends nothing.
    cx.simulate_keystrokes("enter");
    assert_eq!(without_typing(take_events(&harness, cx)), []);
}

#[gpui::test]
fn typing_notices_are_throttled(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    cx.simulate_input("hello");
    let typing: Vec<_> = take_events(&harness, cx)
        .into_iter()
        .filter(|event| matches!(event, ComposerEvent::Typing { .. }))
        .collect();
    assert_eq!(
        typing,
        [ComposerEvent::Typing {
            channel_id: channel(1)
        }]
    );
}

#[gpui::test]
fn up_in_an_empty_field_asks_to_edit_the_last_message_and_moves_the_caret_otherwise(
    cx: &mut TestAppContext,
) {
    let (harness, cx) = open_composer(cx);
    cx.simulate_keystrokes("up");
    assert_eq!(take_events(&harness, cx), [ComposerEvent::EditLast]);

    cx.simulate_input("a");
    take_events(&harness, cx);
    cx.simulate_keystrokes("up");
    assert_eq!(take_events(&harness, cx), []);
}

#[gpui::test]
fn the_reply_goes_with_the_message_and_esc_closes_it(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let reply = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            composer.update(cx, |composer, cx| {
                composer.set_reply_target(
                    Some(ReplyTarget {
                        message_id: Snowflake::from_raw(77),
                        author_name: "Ana".into(),
                    }),
                    window,
                    cx,
                );
            });
        });
    };
    reply(cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(
        take_events(&harness, cx),
        [ComposerEvent::Cancel(Cancelled::Reply)]
    );
    cx.simulate_keystrokes("escape");
    assert_eq!(
        take_events(&harness, cx),
        [ComposerEvent::Cancel(Cancelled::Nothing)]
    );

    reply(cx);
    cx.simulate_input("yes");
    cx.simulate_keystrokes("enter");
    let sent = without_typing(take_events(&harness, cx));
    assert!(
        matches!(&sent[..], [ComposerEvent::Send(message)] if message.reply_to == Some(Snowflake::from_raw(77))),
        "{sent:?}"
    );
}

#[gpui::test]
fn enter_inserts_the_chosen_emoji_instead_of_sending(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    cx.simulate_input(":thumbs");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(&harness, cx), "👍 ");
    assert_eq!(without_typing(take_events(&harness, cx)), []);
}

#[gpui::test]
fn tab_inserts_a_mention_and_esc_hides_the_list_until_the_word_changes(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    cx.update(|_, cx| {
        composer.update(cx, |composer, cx| {
            composer.set_mention_candidates(
                vec![person(1, "paul"), person(2, "pauline")],
                Some(Snowflake::from_raw(1)),
                cx,
            );
        });
    });
    cx.simulate_input("@pau");
    cx.simulate_keystrokes("escape");
    // The list was there to hide: Esc meant nothing else.
    assert_eq!(without_typing(take_events(&harness, cx)), []);
    assert!(composer.read_with(cx, |composer, _| composer.suggestions.visible().is_empty()));

    cx.simulate_input(" @pau");
    cx.simulate_keystrokes("tab");
    assert_eq!(text(&harness, cx), "@pau @pauline ");
}

#[gpui::test]
fn a_picked_role_is_written_by_name_and_sent_as_its_markup(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let sound_team = mellow_protocol::Role {
        id: Snowflake::from_raw(70),
        name: "Équipe son".to_owned(),
        color: 0xF1_C40F,
        position: 1,
        permissions: mellow_protocol::Permissions::empty(),
        is_displayed_separately: false,
        is_mentionable: true,
        icon: None,
        unicode_emoji: None,
    };
    cx.update(|_, cx| {
        composer.update(cx, |composer, cx| {
            composer.set_mention_candidates(vec![person(2, "ana")], None, cx);
            composer.set_role_mentions(vec![sound_team], false, cx);
        });
    });
    cx.simulate_input("ce soir @équ");
    cx.simulate_keystrokes("tab");
    assert_eq!(text(&harness, cx), "ce soir @Équipe son ");

    cx.simulate_keystrokes("enter");
    assert_eq!(
        without_typing(take_events(&harness, cx)),
        [ComposerEvent::Send(ComposedMessage {
            channel_id: channel(1),
            text: "ce soir <@&70>".into(),
            reply_to: None,
            attachments: Vec::new(),
        })]
    );
}

#[gpui::test]
fn a_typed_server_emoji_name_is_sent_as_its_markup(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    cx.update(|_, cx| {
        composer.update(cx, |composer, _| {
            composer.set_server_emojis(vec![mellow_protocol::CustomEmoji {
                id: Snowflake::from_raw(501),
                name: "carterspinar".to_owned(),
                is_animated: true,
            }]);
        });
    });
    cx.simulate_input(":carterspinar: `:carterspinar:`");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        without_typing(take_events(&harness, cx)),
        [ComposerEvent::Send(ComposedMessage {
            channel_id: channel(1),
            text: "<a:carterspinar:501> `:carterspinar:`".into(),
            reply_to: None,
            attachments: Vec::new(),
        })]
    );
}

#[gpui::test]
fn an_edit_is_saved_with_enter_cancelled_with_esc_and_the_draft_comes_back(
    cx: &mut TestAppContext,
) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let message_id = Snowflake::from_raw(42);
    cx.simulate_input("draft");
    let edit = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            composer.update(cx, |composer, cx| {
                composer.start_editing(message_id, "helo", window, cx);
            });
        });
    };

    edit(cx);
    assert_eq!(text(&harness, cx), "helo");
    cx.simulate_keystrokes("escape");
    assert_eq!(
        without_typing(take_events(&harness, cx)),
        [ComposerEvent::Cancel(Cancelled::Editing { message_id })]
    );
    assert_eq!(text(&harness, cx), "draft");

    edit(cx);
    cx.simulate_input("x");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        take_events(&harness, cx),
        [ComposerEvent::Edit {
            message_id,
            text: "helox".into()
        }]
    );
    assert_eq!(text(&harness, cx), "draft");
}

#[gpui::test]
fn each_channel_keeps_its_own_draft(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let open = |id: u64, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            composer.update(cx, |composer, cx| {
                composer.set_channel(Some(channel(id)), "Message".into(), window, cx);
            });
        });
    };
    cx.simulate_input("first");
    open(2, cx);
    assert_eq!(text(&harness, cx), "");
    open(1, cx);
    assert_eq!(text(&harness, cx), "first");
}

#[gpui::test]
fn drafts_come_back_after_a_launch_and_leave_the_file_once_sent(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let file = SavedDraftsFile::at(directory.path().join("instance-1"));
    file.write(
        &[
            (channel(1), "kept one".to_owned()),
            (channel(2), "kept two".to_owned()),
        ],
        file.next_write(),
    );
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let keeping = file.clone();
    composer.update(cx, |composer, cx| {
        composer.keep_drafts_in(Some(keeping), cx);
    });
    cx.run_until_parked();
    assert_eq!(text(&harness, cx), "kept one");

    // Written once typing pauses, not on each keystroke.
    cx.simulate_input(" more");
    cx.run_until_parked();
    assert_eq!(file.read()[0], (channel(1), "kept one".to_owned()));
    cx.executor().advance_clock(DRAFT_WRITE_DELAY);
    cx.run_until_parked();
    assert_eq!(
        file.read(),
        [
            (channel(1), "kept one more".to_owned()),
            (channel(2), "kept two".to_owned()),
        ]
    );

    cx.simulate_keystrokes("enter");
    cx.executor().advance_clock(DRAFT_WRITE_DELAY);
    cx.run_until_parked();
    assert_eq!(file.read(), [(channel(2), "kept two".to_owned())]);
}

#[gpui::test]
fn typing_just_before_the_window_closes_is_written(cx: &mut TestAppContext) {
    // Closing the last window quits after the composer is gone: quit observers come too late.
    let directory = tempfile::tempdir().expect("a temporary directory");
    let file = SavedDraftsFile::at(directory.path().join("instance-1"));
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let keeping = file.clone();
    composer.update(cx, |composer, cx| {
        composer.keep_drafts_in(Some(keeping), cx);
    });
    cx.run_until_parked();
    cx.simulate_input("last words");
    drop((composer, harness));
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert_eq!(file.read(), [(channel(1), "last words".to_owned())]);
}

#[gpui::test]
fn a_message_over_the_limit_is_not_sent(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    cx.update(|window, cx| {
        composer.update(cx, |composer, cx| {
            composer.set_text("a".repeat(4_001), window, cx);
        });
    });
    cx.simulate_keystrokes("enter");
    assert_eq!(without_typing(take_events(&harness, cx)), []);
    assert!(composer.read_with(cx, |composer, _| composer.has_tried_sending_too_long));
}

#[gpui::test]
fn an_unchanged_edit_closes_without_saving_even_with_spaces_added(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let message_id = Snowflake::from_raw(42);
    cx.update(|window, cx| {
        composer.update(cx, |composer, cx| {
            composer.start_editing(message_id, "hello", window, cx);
        });
    });
    cx.simulate_input("  ");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        take_events(&harness, cx),
        [ComposerEvent::Cancel(Cancelled::Editing { message_id })]
    );
}

#[gpui::test]
fn a_refused_edit_waits_instead_of_taking_over_a_message_being_written(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let message_id = Snowflake::from_raw(42);
    cx.simulate_input("next message");
    cx.update(|window, cx| {
        composer.update(cx, |composer, cx| {
            composer.give_back_refused_edit(message_id, "edited".into(), true, window, cx);
        });
    });
    assert_eq!(text(&harness, cx), "next message");
    assert!(composer.read_with(cx, |composer, _| composer.edit_session.is_none()));

    // The typed edit comes back with the message's next edit.
    cx.update(|window, cx| {
        composer.update(cx, |composer, cx| {
            composer.start_editing(message_id, "original", window, cx);
        });
    });
    assert_eq!(text(&harness, cx), "edited");
}

fn temporary_file(directory: &tempfile::TempDir, name: &str, byte_count: usize) -> PathBuf {
    let path = directory.path().join(name);
    std::fs::write(&path, vec![b'x'; byte_count]).unwrap();
    path
}

fn tray_statuses(composer: &Entity<Composer>, cx: &mut VisualTestContext) -> Vec<TrayItemStatus> {
    composer.read_with(cx, |composer, _| {
        composer
            .drafts
            .tray()
            .iter()
            .map(|item| item.status.clone())
            .collect()
    })
}

fn attach(composer: &Entity<Composer>, paths: Vec<PathBuf>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        composer.update(cx, |composer, cx| composer.attach_files(paths, window, cx));
    });
}

#[gpui::test]
fn a_file_over_the_limit_fails_before_upload_and_retry_refuses_it_again(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let directory = tempfile::tempdir().unwrap();
    cx.update(|_, cx| composer.update(cx, |composer, cx| composer.set_uploads(None, Some(4), cx)));

    attach(
        &composer,
        vec![temporary_file(&directory, "big.bin", 5)],
        cx,
    );
    cx.run_until_parked();
    let statuses = tray_statuses(&composer, cx);
    assert!(
        matches!(&statuses[..], [TrayItemStatus::Failed(sentence)] if sentence.contains("big.bin") && sentence.contains("5 bytes, more than")),
        "{statuses:?}"
    );

    let key = composer.read_with(cx, |composer, _| composer.drafts.tray()[0].key);
    cx.update(|_, cx| composer.update(cx, |composer, cx| composer.retry_upload(key, cx)));
    cx.run_until_parked();
    assert_eq!(tray_statuses(&composer, cx), statuses);

    // A failed file is never sent and does not block the text.
    cx.simulate_input("hi");
    cx.simulate_keystrokes("enter");
    let sent = without_typing(take_events(&harness, cx));
    assert!(
        matches!(&sent[..], [ComposerEvent::Send(message)] if message.attachments.is_empty()),
        "{sent:?}"
    );
}

#[gpui::test]
fn send_waits_for_uploads_and_removing_a_file_stops_its_upload(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let directory = tempfile::tempdir().unwrap();
    cx.update(|_, cx| {
        composer.update(cx, |composer, cx| composer.set_uploads(None, Some(100), cx));
    });
    attach(&composer, vec![temporary_file(&directory, "a.txt", 1)], cx);
    cx.run_until_parked();
    let key = composer.read_with(cx, |composer, _| composer.drafts.tray()[0].key);
    // Holds the file as uploading, as a slow upload would.
    cx.update(|_, cx| {
        composer.update(cx, |composer, _| {
            composer.drafts.restart_upload(key);
        });
    });
    cx.simulate_input("hi");
    cx.simulate_keystrokes("enter");
    assert_eq!(without_typing(take_events(&harness, cx)), []);
    assert!(composer.read_with(cx, |composer, _| composer.notice
        == Some(super::ComposerNotice::UploadsRunning)));

    cx.update(|window, cx| {
        composer.update(cx, |composer, cx| {
            composer.remove_tray_item(key, window, cx);
        });
    });
    assert_eq!(tray_statuses(&composer, cx), []);
    cx.simulate_keystrokes("enter");
    assert!(matches!(
        &without_typing(take_events(&harness, cx))[..],
        [ComposerEvent::Send(_)]
    ));
}

#[gpui::test]
fn the_tray_never_holds_more_than_ten_files_even_from_two_quick_drops(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let directory = tempfile::tempdir().unwrap();
    let paths: Vec<PathBuf> = (0..6)
        .map(|index| temporary_file(&directory, &format!("{index}.txt"), 1))
        .collect();

    attach(&composer, paths.clone(), cx);
    attach(&composer, paths, cx);
    cx.run_until_parked();

    assert_eq!(
        tray_statuses(&composer, cx).len(),
        MAXIMUM_ATTACHMENTS_PER_MESSAGE
    );
    assert!(composer.read_with(cx, |composer, _| {
        composer.notice == Some(super::ComposerNotice::TooManyAttachments)
    }));
}

#[gpui::test]
fn files_chosen_for_a_channel_never_land_in_the_next_one(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let directory = tempfile::tempdir().unwrap();
    attach(&composer, vec![temporary_file(&directory, "a.txt", 1)], cx);
    cx.update(|window, cx| {
        composer.update(cx, |composer, cx| {
            composer.set_channel(Some(channel(2)), "Message".into(), window, cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(tray_statuses(&composer, cx), []);
}

#[test]
fn reads_a_file_only_up_to_the_limit() {
    let directory = tempfile::tempdir().unwrap();
    let path = temporary_file(&directory, "five.bin", 5);
    assert_eq!(read_file_within(&path, 5).unwrap(), Some(vec![b'x'; 5]));
    assert_eq!(read_file_within(&path, 4).unwrap(), None);
}

#[gpui::test]
fn the_gif_button_shows_with_gifs_and_a_gif_goes_out_with_the_reply_leaving_the_text(
    cx: &mut TestAppContext,
) {
    const GIF: &str = "https://static.klipy.com/ii/a/b/md.webp";
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let gif_button_bounds =
        |cx: &mut VisualTestContext| cx.update(|_, cx| composer.read(cx).gif_button_bounds(cx));
    assert_eq!(gif_button_bounds(cx), None, "no GIFs on this instance");

    cx.update(|_, cx| composer.update(cx, |composer, cx| composer.set_can_choose_gifs(true, cx)));
    cx.run_until_parked();
    let bounds = gif_button_bounds(cx).expect("the GIF button is drawn");
    cx.simulate_click(bounds.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(take_events(&harness, cx), [ComposerEvent::ToggleGifPicker]);

    cx.update(|window, cx| {
        composer.update(cx, |composer, cx| {
            composer.set_reply_target(
                Some(ReplyTarget {
                    message_id: Snowflake::from_raw(77),
                    author_name: "Ana".into(),
                }),
                window,
                cx,
            );
            composer.focus(window, cx);
        });
    });
    cx.simulate_input("still writing");
    take_events(&harness, cx);
    cx.update(|_, cx| composer.update(cx, |composer, cx| composer.send_gif(GIF.into(), cx)));
    assert_eq!(
        take_events(&harness, cx),
        [ComposerEvent::Send(ComposedMessage {
            channel_id: channel(1),
            text: GIF.into(),
            reply_to: Some(Snowflake::from_raw(77)),
            attachments: Vec::new(),
        })]
    );
    assert_eq!(text(&harness, cx), "still writing");
}

type QueuedCompressions = std::sync::Arc<std::sync::Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

/// A fake encoder whose threads wait until the test runs them: it reports 42 %, then gives a
/// three-byte MP4, or nothing when "Send the original" or a removal stopped it.
fn queue_video_compressions(
    composer: &Entity<Composer>,
    cx: &mut VisualTestContext,
) -> QueuedCompressions {
    let queued = QueuedCompressions::default();
    let queue = std::sync::Arc::clone(&queued);
    let compressor = super::video_compression::VideoCompressor {
        compress: std::sync::Arc::new(|_, _, on_progress, is_cancelled| {
            on_progress(0.42);
            if is_cancelled.load(std::sync::atomic::Ordering::Relaxed) {
                Err(mellow_media::VideoCompressionCancelled)
            } else {
                Ok(mellow_media::VideoCompressionOutcome::Compressed(vec![
                    0;
                    3
                ]))
            }
        }),
        start_thread: std::sync::Arc::new(move |work| {
            queue.lock().unwrap().push(work);
            Ok(())
        }),
    };
    cx.update(|_, cx| {
        composer.update(cx, |composer, _| {
            composer.video_compressor = Some(compressor);
        });
    });
    queued
}

#[gpui::test]
fn a_video_compresses_then_uploads_the_compressed_file_or_its_original_and_removal_stops_it(
    cx: &mut TestAppContext,
) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let queued = queue_video_compressions(&composer, cx);
    let directory = tempfile::tempdir().unwrap();
    // Four bytes: the five-byte originals are refused by size, the three-byte MP4 is not.
    cx.update(|_, cx| composer.update(cx, |composer, cx| composer.set_uploads(None, Some(4), cx)));

    attach(
        &composer,
        vec![
            temporary_file(&directory, "clip.mov", 5),
            temporary_file(&directory, "original.MOV", 5),
            temporary_file(&directory, "removed.webm", 5),
            temporary_file(&directory, "photo.png", 1),
        ],
        cx,
    );
    cx.run_until_parked();
    let statuses = tray_statuses(&composer, cx);
    assert!(
        matches!(
            &statuses[..],
            [
                TrayItemStatus::Compressing(0),
                TrayItemStatus::Compressing(0),
                TrayItemStatus::Compressing(0),
                // Pictures upload at once (the instance compresses them).
                TrayItemStatus::Failed(_),
            ]
        ),
        "{statuses:?}"
    );
    // Send waits for compressing files.
    assert!(composer.read_with(cx, |composer, _| composer.drafts.is_uploading()));

    let keys: Vec<u64> = composer.read_with(cx, |composer, _| {
        composer.drafts.tray().iter().map(|item| item.key).collect()
    });
    cx.update(|window, cx| {
        composer.update(cx, |composer, cx| {
            composer.send_original(keys[1], cx);
            composer.remove_tray_item(keys[2], window, cx);
        });
    });
    let works = std::mem::take(&mut *queued.lock().unwrap());
    for work in works {
        work();
    }
    cx.run_until_parked();

    let (names, statuses): (Vec<String>, Vec<TrayItemStatus>) =
        composer.read_with(cx, |composer, _| {
            composer
                .drafts
                .tray()
                .iter()
                .map(|item| (item.file_name.clone(), item.status.clone()))
                .unzip()
        });
    // The compressed file went to the upload under its MP4 name (refused here: no instance).
    assert_eq!(names, ["clip.mp4", "original.MOV", "photo.png"]);
    assert!(
        matches!(&statuses[1], TrayItemStatus::Failed(sentence) if sentence.contains("5 bytes, more than")),
        "the original uploads as it is: {statuses:?}"
    );
    assert!(
        matches!(&statuses[0], TrayItemStatus::Failed(sentence) if !sentence.contains("more than")),
        "the three-byte MP4 passes the size check: {statuses:?}"
    );
}

#[gpui::test]
fn send_the_original_wins_over_a_result_that_arrives_after_the_click(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let queued = queue_video_compressions(&composer, cx);
    let directory = tempfile::tempdir().unwrap();
    // Four bytes: the five-byte original is refused by size, the three-byte MP4 is not.
    cx.update(|_, cx| composer.update(cx, |composer, cx| composer.set_uploads(None, Some(4), cx)));
    attach(
        &composer,
        vec![temporary_file(&directory, "clip.mov", 5)],
        cx,
    );
    cx.run_until_parked();

    // The encode ends with its MP4, then the person asks for the original before the result is
    // applied.
    for work in std::mem::take(&mut *queued.lock().unwrap()) {
        work();
    }
    let key = composer.read_with(cx, |composer, _| composer.drafts.tray()[0].key);
    cx.update(|_, cx| composer.update(cx, |composer, cx| composer.send_original(key, cx)));
    cx.run_until_parked();

    let (name, status) = composer.read_with(cx, |composer, _| {
        let item = &composer.drafts.tray()[0];
        (item.file_name.clone(), item.status.clone())
    });
    assert_eq!(name, "clip.mov");
    assert!(
        matches!(&status, TrayItemStatus::Failed(sentence) if sentence.contains("5 bytes, more than")),
        "the original uploads as it is: {status:?}"
    );
}

#[test]
fn a_picker_opens_from_the_composers_top_edge_above_its_button() {
    use gpui::{Bounds, point, px, size};
    let button = Bounds::new(point(px(1368.0), px(840.0)), size(px(32.0), px(32.0)));
    let composer_box = Bounds::new(point(px(344.0), px(828.0)), size(px(1064.0), px(56.0)));

    let anchor = super::picker_anchor_on_composer_edge(button, Some(composer_box));

    assert_eq!(anchor.top(), px(828.0), "the composer's top edge");
    assert_eq!(anchor.bottom(), button.bottom());
    assert_eq!(
        (anchor.left(), anchor.right()),
        (button.left(), button.right())
    );
    assert_eq!(
        super::picker_anchor_on_composer_edge(button, None),
        button,
        "the button alone before the composer is drawn"
    );
}

#[gpui::test]
fn the_apricot_ring_shows_while_the_field_has_focus_and_goes_with_it(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let card = cx
        .update(|_, cx| *composer.read(cx).card_bounds.read(cx))
        .expect("the composer is drawn");
    cx.simulate_click(card.center(), gpui::Modifiers::none());
    cx.simulate_input("bonjour");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("composer-focus-ring").is_some(),
        "a clicked field shows the ring too (owner's mockup, 2026-12-07)"
    );

    cx.update(|window, cx| {
        let elsewhere = cx.focus_handle();
        window.focus(&elsewhere, cx);
    });
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(
        cx.debug_bounds("composer-focus-ring"),
        None,
        "the ring goes with focus"
    );
}

#[gpui::test]
fn several_lines_keep_the_fields_room_above_and_below(cx: &mut TestAppContext) {
    use crate::theme::tokens::{SIZE_DOCK_HEIGHT, TYPE_MESSAGE};
    let (_harness, cx) = open_composer(cx);
    cx.simulate_input("un");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("deux");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("trois");
    cx.run_until_parked();
    let composer = cx
        .debug_bounds("composer")
        .expect("the composer's box is drawn");
    let line_height = TYPE_MESSAGE.font_size * TYPE_MESSAGE.line_height;
    // The dock row's room around one line, and two more lines.
    assert_eq!(
        composer.size.height,
        gpui::px(SIZE_DOCK_HEIGHT + 2.0 * line_height)
    );
}

#[test]
fn a_shorter_text_sounds_as_a_deletion_and_a_longer_one_as_a_key() {
    use mellow_client_core::interface_sounds::InterfaceSound;
    assert_eq!(typing_sound(5, 4), InterfaceSound::Delete);
    assert_eq!(typing_sound(5, 0), InterfaceSound::Delete);
    assert_eq!(typing_sound(4, 5), InterfaceSound::Type);
    // Replacing a selection with as many characters is still typing.
    assert_eq!(typing_sound(5, 5), InterfaceSound::Type);
}

#[test]
fn copied_cells_paste_as_text_though_the_spreadsheet_adds_a_picture_of_them() {
    use gpui::{ClipboardEntry, ClipboardString, Image, ImageFormat};
    // Excel and LibreOffice put the cells as text and as a picture on the clipboard.
    let cells = [
        ClipboardEntry::Image(Image::from_bytes(ImageFormat::Png, vec![1, 2, 3])),
        ClipboardEntry::String(ClipboardString::new("12	34".to_owned())),
    ];
    assert_eq!(paste_action(&cells), PasteAction::Text);
    // A screenshot alone attaches.
    let screenshot = Image::from_bytes(ImageFormat::Png, vec![1, 2, 3]);
    assert_eq!(
        paste_action(&[ClipboardEntry::Image(screenshot.clone())]),
        PasteAction::Picture(screenshot)
    );
    // Empty text beside a screenshot does not stop it.
    let beside_empty_text = Image::from_bytes(ImageFormat::Png, vec![4]);
    assert_eq!(
        paste_action(&[
            ClipboardEntry::String(ClipboardString::new(String::new())),
            ClipboardEntry::Image(beside_empty_text.clone()),
        ]),
        PasteAction::Picture(beside_empty_text)
    );
    // A vector picture alone cannot be attached: the paste is not swallowed.
    let svg = Image::from_bytes(ImageFormat::Svg, b"<svg/>".to_vec());
    assert_eq!(
        paste_action(&[ClipboardEntry::Image(svg)]),
        PasteAction::Text
    );
}

#[gpui::test]
fn the_buttons_move_to_the_bubble_from_the_second_line_and_back(cx: &mut TestAppContext) {
    let (harness, cx) = open_composer(cx);
    let composer = composer_of(&harness, cx);
    let is_multiline = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.update(|_, cx| composer.read(cx).is_multiline)
    };
    cx.simulate_input("bonjour");
    assert!(!is_multiline(cx), "one line keeps the buttons on the row");

    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("deux");
    assert!(is_multiline(cx), "a line break moves them to the bubble");

    cx.update(|window, cx| {
        composer.update(cx, |composer, cx| {
            composer.set_text(String::new(), window, cx);
        });
    });
    assert!(!is_multiline(cx), "an empty field brings them home");

    cx.simulate_input(&"mot ".repeat(200));
    assert!(
        is_multiline(cx),
        "text wider than one line wraps, without a line break"
    );
    let card = cx
        .update(|_, cx| *composer.read(cx).card_bounds.read(cx))
        .expect("the composer is drawn");
    // The bubble grows on its spring, frame after frame.
    for _ in 0..60 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(16));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let room = cx.update(|_, cx| composer.read(cx).bubble_room());
    assert!(
        room > 0.0 && room < f32::from(card.size.width) / 2.0,
        "the typing line leaves the bubble room at its end, {room}"
    );
}

#[gpui::test]
fn a_mention_counts_as_its_chip_when_the_line_is_measured(cx: &mut TestAppContext) {
    let (_harness, cx) = open_composer(cx);
    let mut long_name = person(7, "al");
    long_name.display_name = "Alexandrine-Marguerite de la Roche".to_owned();
    let people = vec![long_name];
    let (typed, chip, without_mention, plain) = cx.update(|window, _| {
        let regular = super::FONT_WEIGHT_REGULAR_OF_MESSAGE;
        (
            super::single_line_text_width("hi @al", regular, window),
            super::single_line_message_width("hi @al", &people, window),
            super::single_line_message_width("hi al", &people, window),
            super::single_line_text_width("hi al", regular, window),
        )
    });
    // The chip shows the long name in bold with its face: far wider than "@al".
    assert!(chip > typed * 2.0, "chip {chip} against typed {typed}");
    assert!(
        (without_mention - plain).abs() < f32::EPSILON,
        "no chip, no change"
    );
}
