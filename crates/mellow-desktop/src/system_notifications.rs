//! System notifications: GPUI's on macOS and Windows; on Linux, freedesktop notifications sent
//! here over the session bus, since GPUI 0.3.11 neither replaces nor takes them back there. A
//! channel's notification stayed in GNOME's list after the channel was read, and Ubuntu's dock
//! counts that list as Mellow's badge (bug report, 2026-11-16). Tests keep GPUI's test platform.

use gpui::{App, SystemNotification, SystemNotificationResponse};

/// Shows `notification`; one with the same tag replaces it.
pub fn show(notification: SystemNotification, cx: &mut App) {
    #[cfg(all(target_os = "linux", not(test)))]
    freedesktop::show(notification, cx);
    #[cfg(not(all(target_os = "linux", not(test))))]
    cx.show_system_notification(notification);
}

/// Takes back the notification with this tag, if it is still shown.
pub fn dismiss(tag: &str, cx: &mut App) {
    #[cfg(all(target_os = "linux", not(test)))]
    freedesktop::dismiss(tag, cx);
    #[cfg(not(all(target_os = "linux", not(test))))]
    cx.dismiss_system_notification(tag);
}

/// The one handler of clicks on notifications and their buttons.
pub fn on_response(handler: impl Fn(SystemNotificationResponse, &mut App) + 'static, cx: &mut App) {
    #[cfg(all(target_os = "linux", not(test)))]
    freedesktop::on_response(handler, cx);
    #[cfg(not(all(target_os = "linux", not(test))))]
    cx.on_system_notification_response(handler);
}

/// The freedesktop notification server (`org.freedesktop.Notifications`), on the zbus the portals
/// already use (`ashpd`'s).
#[cfg(all(target_os = "linux", not(test)))]
mod freedesktop {
    use std::collections::HashMap;
    use std::rc::Rc;

    use ashpd::zbus::{self, zvariant::Value};
    use futures_lite::StreamExt as _;
    use gpui::{App, Global, SharedString, SystemNotification, SystemNotificationResponse};
    use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

    use crate::tokio_bridge::spawn_on_network_runtime;

    const DESTINATION: &str = "org.freedesktop.Notifications";
    const PATH: &str = "/org/freedesktop/Notifications";
    const INTERFACE: &str = "org.freedesktop.Notifications";
    const APP_NAME: &str = "Mellow";
    /// `mellow.desktop` and its icon (`packaging/linux`): the shell and the dock file the
    /// notification under Mellow.
    const DESKTOP_ENTRY: &str = "mellow";
    const APP_ICON: &str = "mellow";
    /// The action a click on the notification itself invokes (the specification's).
    const DEFAULT_ACTION: &str = "default";
    /// The server's own expiry.
    const SERVER_DEFAULT_EXPIRY: i32 = -1;

    type ResponseHandler = Rc<dyn Fn(SystemNotificationResponse, &mut App)>;

    enum Command {
        Show(SystemNotification),
        Dismiss(SharedString),
    }

    #[derive(Default)]
    struct Freedesktop {
        /// Started with the first notification.
        commands: Option<UnboundedSender<Command>>,
        on_response: Option<ResponseHandler>,
    }

    impl Global for Freedesktop {}

    pub(super) fn show(notification: SystemNotification, cx: &mut App) {
        let commands = match cx.default_global::<Freedesktop>().commands.clone() {
            Some(commands) => commands,
            None => start(cx),
        };
        // Fails only once the bus task ended (no notification server): nothing can show then.
        let _ = commands.send(Command::Show(notification));
    }

    pub(super) fn dismiss(tag: &str, cx: &mut App) {
        // Before the first notification there is nothing to take back.
        if let Some(commands) = &cx.default_global::<Freedesktop>().commands {
            let _ = commands.send(Command::Dismiss(SharedString::from(tag.to_owned())));
        }
    }

    pub(super) fn on_response(
        handler: impl Fn(SystemNotificationResponse, &mut App) + 'static,
        cx: &mut App,
    ) {
        cx.default_global::<Freedesktop>().on_response = Some(Rc::new(handler));
    }

    fn start(cx: &mut App) -> UnboundedSender<Command> {
        let (commands, received) = unbounded_channel();
        let (responses, mut responded) = unbounded_channel();
        spawn_on_network_runtime(cx, talk_to_the_server(received, responses)).detach();
        cx.spawn(async move |cx| {
            while let Some(response) = responded.recv().await {
                cx.update(|cx| {
                    let handler = cx
                        .try_global::<Freedesktop>()
                        .and_then(|freedesktop| freedesktop.on_response.clone());
                    if let Some(handler) = handler {
                        handler(response, cx);
                    }
                });
            }
        })
        .detach();
        cx.default_global::<Freedesktop>().commands = Some(commands.clone());
        commands
    }

    /// What the server answered: its id for each shown tag, both ways.
    #[derive(Default)]
    struct Shown {
        id_by_tag: HashMap<SharedString, u32>,
        tag_by_id: HashMap<u32, SharedString>,
    }

    impl Shown {
        fn note(&mut self, tag: SharedString, id: u32) {
            if let Some(previous) = self.id_by_tag.insert(tag.clone(), id) {
                self.tag_by_id.remove(&previous);
            }
            self.tag_by_id.insert(id, tag);
        }

        fn forget_tag(&mut self, tag: &str) -> Option<u32> {
            let id = self.id_by_tag.remove(tag)?;
            self.tag_by_id.remove(&id);
            Some(id)
        }

        fn forget_id(&mut self, id: u32) {
            if let Some(tag) = self.tag_by_id.remove(&id) {
                self.id_by_tag.remove(&tag);
            }
        }
    }

    enum Event {
        Command(Command),
        ActionInvoked(zbus::Message),
        Closed(zbus::Message),
    }

    /// One task owns the connection: commands go in order, so a notification replaced or taken
    /// back right after it was sent finds its id.
    async fn talk_to_the_server(
        mut commands: UnboundedReceiver<Command>,
        responses: UnboundedSender<SystemNotificationResponse>,
    ) {
        let proxy = match connect().await {
            Ok(proxy) => proxy,
            Err(error) => {
                tracing::info!(%error, "no notification server: notifications are not shown");
                return;
            }
        };
        let (invoked, closed) = match (
            proxy.receive_signal("ActionInvoked").await,
            proxy.receive_signal("NotificationClosed").await,
        ) {
            (Ok(invoked), Ok(closed)) => (invoked, closed),
            (Err(error), _) | (_, Err(error)) => {
                tracing::warn!(%error, "cannot follow clicks on notifications");
                return;
            }
        };
        let mut signals = invoked
            .map(Event::ActionInvoked)
            .or(closed.map(Event::Closed));
        let mut shown = Shown::default();
        loop {
            let event = futures_lite::future::or(
                async { commands.recv().await.map(Event::Command) },
                signals.next(),
            )
            .await;
            match event {
                // The app quit, or the bus connection closed.
                None => return,
                Some(Event::Command(Command::Show(notification))) => {
                    let tag = notification.tag.clone();
                    match notify(&proxy, &notification, shown.id_by_tag.get(&tag).copied()).await {
                        Ok(id) => shown.note(tag, id),
                        Err(error) => tracing::warn!(%error, "the notification was not shown"),
                    }
                }
                Some(Event::Command(Command::Dismiss(tag))) => {
                    if let Some(id) = shown.forget_tag(&tag) {
                        let closed: zbus::Result<()> =
                            proxy.call("CloseNotification", &(id,)).await;
                        if let Err(error) = closed {
                            tracing::debug!(%error, "the notification was already gone");
                        }
                    }
                }
                Some(Event::ActionInvoked(message)) => {
                    let Ok((id, action)) = message.body().deserialize::<(u32, String)>() else {
                        continue;
                    };
                    // Other apps' notifications signal here too.
                    let Some(tag) = shown.tag_by_id.get(&id).cloned() else {
                        continue;
                    };
                    let action_id = (action != DEFAULT_ACTION).then(|| SharedString::from(action));
                    let _ = responses.send(SystemNotificationResponse { tag, action_id });
                }
                Some(Event::Closed(message)) => {
                    if let Ok((id, _reason)) = message.body().deserialize::<(u32, u32)>() {
                        shown.forget_id(id);
                    }
                }
            }
        }
    }

    async fn connect() -> zbus::Result<zbus::Proxy<'static>> {
        let connection = zbus::Connection::session().await?;
        zbus::Proxy::new(&connection, DESTINATION, PATH, INTERFACE).await
    }

    async fn notify(
        proxy: &zbus::Proxy<'static>,
        notification: &SystemNotification,
        replaces_id: Option<u32>,
    ) -> zbus::Result<u32> {
        // Keys and labels in pairs; "default" is the click on the notification, never a button.
        let mut actions = vec![DEFAULT_ACTION, ""];
        for action in &notification.actions {
            actions.push(action.id.as_ref());
            actions.push(action.label.as_ref());
        }
        let hints = HashMap::from([("desktop-entry", Value::from(DESKTOP_ENTRY))]);
        proxy
            .call(
                "Notify",
                &(
                    APP_NAME,
                    replaces_id.unwrap_or(0),
                    APP_ICON,
                    notification.title.as_ref(),
                    notification.body.as_ref(),
                    actions,
                    hints,
                    SERVER_DEFAULT_EXPIRY,
                ),
            )
            .await
    }
}
