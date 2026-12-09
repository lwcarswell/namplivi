//! The tabs of the window (`namplivi_core::tabs`): Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+1 to Ctrl+9 and
//! Ctrl+F4, the local tab named after the project, and the window's title naming the tab in front.
//! Changing tabs says the tab's name only, and nothing when the tab asked for is the one shown.

use std::cell::{Ref, RefCell, RefMut};

use namplivi_core::tabs::{Switched, TabError, Tabs, project_name, window_title};

use super::*;

/// The window's tabs. `borrow` and `borrow_mut` reach the current tab's session, as every command
/// that edits the chain acts on the tab in front.
pub(super) struct TabbedSession(RefCell<Tabs<Origin>>);

impl TabbedSession {
    /// The local tab alone, on an empty chain, before any project.
    pub(super) fn new() -> Self {
        TabbedSession(RefCell::new(Tabs::new(
            &project_name(None),
            Session::new(Chain::empty()),
        )))
    }

    pub(super) fn borrow(&self) -> Ref<'_, Session> {
        Ref::map(self.0.borrow(), |tabs| tabs.current().session())
    }

    pub(super) fn borrow_mut(&self) -> RefMut<'_, Session> {
        RefMut::map(self.0.borrow_mut(), |tabs| tabs.current_mut().session_mut())
    }

    pub(super) fn tabs(&self) -> &RefCell<Tabs<Origin>> {
        &self.0
    }
}

impl MainWindow {
    /// Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+digit and Ctrl+F4.
    pub(super) fn tab_command(&self, id: CommandId) {
        let origin = Some(self.origin());
        let result = {
            let mut tabs = self.session.tabs().borrow_mut();
            match id {
                CommandId::NextTab => Ok(tabs.next(origin)),
                CommandId::PreviousTab => Ok(tabs.previous(origin)),
                CommandId::GoToTab(number) => tabs.go_to(usize::from(number), origin),
                CommandId::CloseTab => tabs.close_current().map(|closed| {
                    app_log::write(
                        LogKind::Event,
                        &format!("tab {:?} closed", closed.tab.name()),
                    );
                    if let TabKind::Remote(instance) = closed.tab.kind() {
                        // The instance goes on playing what it has.
                        self.remotes.borrow_mut().remove(instance);
                    }
                    self.notebook.remove_page(closed.switched.from);
                    let page = self.pages.borrow_mut().remove(closed.switched.from);
                    page.panel.destroy();
                    closed.switched
                }),
                _ => unreachable!("not a tab command: {id:?}"),
            }
        };
        match result {
            // A change of tab that designates the tab shown changes nothing and says nothing.
            // A closing whose next tab takes the same place is a change all the same.
            Ok(switched) if id != CommandId::CloseTab && !switched.moved() => {
                app_log::write(LogKind::Event, "tab command: the tab is already shown");
            }
            Ok(switched) => self.show_tab(switched, id == CommandId::CloseTab),
            Err(error) => self.refuse_tab(&error),
        }
    }

    /// The tab now in front, the focus where it was left there, and its name said. `replaced`: the
    /// page in front was removed, so the next one is shown even in the same place.
    fn show_tab(&self, switched: Switched<Origin>, replaced: bool) {
        if switched.moved() || replaced {
            self.notebook.change_selection(switched.to);
            self.show_chain();
            self.restore(switched.focus.unwrap_or(Origin::Chain));
        }
        self.show_title();
        let name = self.session.tabs().borrow().current().name().to_string();
        self.announce(Announcement::TabShown, &name, Priority::Ordinary);
    }

    /// The window's title names the tab in front. It is set only when it changes: the title is
    /// what the screen reader reads of the window, and nothing else touches it.
    pub(super) fn show_title(&self) {
        let title = window_title(self.session.tabs().borrow().current().name());
        if self.frame.get_title() != title {
            self.frame.set_title(&title);
        }
    }

    fn refuse_tab(&self, error: &TabError) {
        app_log::write(LogKind::Event, &format!("tab command refused: {error:?}"));
        self.announce(Announcement::TabRefused, &error.text(), Priority::Ordinary);
    }

    /// A tab chosen on the strip: the session follows, the focus stays on the strip, and nothing is
    /// said, as the strip says the tab's name.
    pub(super) fn tab_chosen_on_strip(&self, index: usize) {
        let origin = Some(self.origin());
        let switched = self.session.tabs().borrow_mut().show(index, origin);
        if switched.is_some_and(|s| s.moved()) {
            self.show_chain();
            self.show_title();
        }
    }

    /// The instance of the tab in front, when it is a remote tab.
    pub(super) fn current_instance(&self) -> Option<InstanceId> {
        match self.session.tabs().borrow().current().kind() {
            TabKind::Remote(instance) => Some(instance.clone()),
            TabKind::Local => None,
        }
    }

    /// What reached the channel since the last pulse: instances to open, refusals, another copy
    /// of the application asking for this one; what linked instances sent; what they refused.
    pub(super) fn pulse_channel(&self) {
        loop {
            let incoming = self.listener.borrow().as_ref().and_then(Listener::try_next);
            let Some(incoming) = incoming else { break };
            match incoming {
                Incoming::Show => {
                    app_log::write(LogKind::Event, "channel: another copy asked for this one");
                    self.come_to_front();
                }
                Incoming::Quit(stream) => self.quit_asked(stream),
                Incoming::Refused { theirs } => {
                    app_log::write(
                        LogKind::Event,
                        &format!("channel: instance of protocol {theirs} refused"),
                    );
                    self.announce(
                        Announcement::LinkRefused,
                        &channel::refusal_text(theirs),
                        Priority::Ordinary,
                    );
                }
                Incoming::Instance {
                    stream,
                    hello,
                    package,
                    muted,
                } => self.open_remote(stream, &hello, &package, muted),
            }
        }
        if !self.front_held() {
            let held = self.held_fronts.take();
            for instance in held {
                if self
                    .session
                    .tabs()
                    .borrow()
                    .find_remote(&instance)
                    .is_some()
                {
                    self.show_instance(&instance);
                }
            }
        }
        // Over a dialog, they wait: a tab closing under it would leave the dialog acting on another.
        while self.modal_depth.get() == 0
            && let Ok(event) = self.remote_events.try_recv()
        {
            app_log::write(LogKind::Event, &format!("channel: {event:?}"));
            match event {
                RemoteEvent::Edit(instance) => self.show_instance(&instance),
                RemoteEvent::Renamed {
                    instance,
                    track,
                    host,
                } => self.rename_remote(&instance, track.as_deref(), host.as_deref()),
                RemoteEvent::Closed(instance) => self.instance_gone(&instance),
            }
        }
        let errors: Vec<(InstanceId, String)> = self
            .remotes
            .borrow()
            .iter()
            .filter_map(|(instance, worker)| Some((instance.clone(), worker.try_error()?)))
            .collect();
        for (instance, error) in errors {
            app_log::write(LogKind::Error, &format!("instance: {error}"));
            // A model the instance's engine refuses while it is tried silences its block.
            if self.remote_preview_refused(&instance, &error) {
                continue;
            }
            self.announce(
                Announcement::InstanceKeptItsChain,
                &channel::instance_error_text(),
                Priority::Ordinary,
            );
        }
    }

    /// Opens the remote tab of an instance just admitted and goes to it (`Tabs::link`). An
    /// identifier another linked instance holds is a copy's: it gets a fresh identifier, which its
    /// package carries from the publication that follows. An instance that has a tab, its previous
    /// link closed, gets its new link there, with the chain its package brings.
    ///
    /// `welcomed_muted`: what its welcome said of the emergency mute, which may have changed since.
    fn open_remote(
        &self,
        stream: std::net::TcpStream,
        hello: &channel::Hello,
        package: &[u8],
        welcomed_muted: bool,
    ) {
        let (track, host) = (hello.track.as_deref(), hello.host.as_deref());
        let name = self
            .session
            .tabs()
            .borrow()
            .remote_tab_name(track, host, None);
        let opening = match channel::opening(hello, package, name) {
            Ok(opening) => opening,
            Err(error) => {
                app_log::write(LogKind::Error, &format!("channel: {error:?}"));
                self.announce(
                    Announcement::InstanceChainUnreadable,
                    &channel::unreadable_text(),
                    Priority::Ordinary,
                );
                return;
            }
        };
        let (live, renamed) =
            self.remotes
                .borrow()
                .get(&opening.instance)
                .map_or((false, false), |worker| {
                    let remote = worker.remote();
                    (remote.is_open(), remote.names().track != hello.track)
                });
        let chain = opening.project.chain.clone();
        let linked = self.session.tabs().borrow_mut().link(
            opening.instance.clone(),
            live,
            &opening.name,
            Session::new(opening.project.chain).with_input_mode(opening.input_mode),
        );
        let name = self
            .session
            .tabs()
            .borrow()
            .get(linked.index)
            .map(|tab| tab.name().to_string())
            .unwrap_or_default();
        // The chain keeps the name its package gives it; a new one takes the tab's.
        let package_name = if opening.package_name.is_empty() {
            &name
        } else {
            &opening.package_name
        };
        let hello = channel::Hello {
            instance: linked.instance.clone(),
            ..hello.clone()
        };
        let remote = match Remote::start(
            stream,
            &hello,
            package_name,
            opening.input_mode,
            opening.files,
            self.remote_sender.clone(),
        ) {
            Ok(remote) => remote,
            Err(error) => {
                app_log::write(LogKind::Error, &format!("channel: {error}"));
                if linked.opened {
                    self.session.tabs().borrow_mut().close(linked.index).ok();
                }
                return;
            }
        };
        app_log::write(
            LogKind::Event,
            &format!(
                "channel: instance {:?} linked as {name:?}, identifier {:?}{}",
                opening.instance,
                linked.instance,
                if live {
                    ", a copy of a linked instance"
                } else {
                    ""
                }
            ),
        );
        let muted = self.emergency.borrow().is_on();
        if muted != welcomed_muted {
            remote.set_muted(muted);
        }
        let worker = RemoteWorker::start(remote);
        if live {
            worker.publish(chain);
        }
        self.remotes
            .borrow_mut()
            .insert(linked.instance.clone(), worker);
        if linked.opened {
            let page = Page::add(&self.notebook, &name, true, self.compact.get());
            if let Some(window) = self.me.borrow().upgrade() {
                MainWindow::bind_page(&window, &page);
            }
            self.pages.borrow_mut().push(page);
            debug_assert_eq!(linked.index + 1, self.pages.borrow().len());
        } else {
            // An instance linking again whose track was renamed meanwhile renames its tab.
            if renamed {
                self.rename_remote(&linked.instance, track, host);
            }
            if self.session.tabs().borrow().current_index() == linked.index {
                self.show_chain();
            }
        }
        if self.front_held() {
            app_log::write(
                LogKind::Event,
                &format!("channel: tab {name:?} comes to the front once the dialog closes"),
            );
            self.held_fronts.borrow_mut().push(linked.instance);
        } else {
            self.show_instance(&linked.instance);
        }
    }

    /// The tab of `instance` takes the name of its track as the host now gives it. Nothing is
    /// said: the tab strip shows the new name, and the Journal of events holds none of it.
    fn rename_remote(&self, instance: &InstanceId, track: Option<&str>, host: Option<&str>) {
        let mut tabs = self.session.tabs().borrow_mut();
        let Some(index) = tabs.find_remote(instance) else {
            return;
        };
        let name = tabs.remote_tab_name(track, host, Some(index));
        let old = tabs.get(index).map(|t| t.name()).unwrap_or_default();
        if old == name {
            return;
        }
        app_log::write(LogKind::Event, &format!("tab {old:?} renamed {name:?}"));
        tabs.rename(index, &name);
        drop(tabs);
        self.notebook.set_page_text(index, &name);
        self.show_title();
    }

    /// Goes to the tab of `instance`, the window brought to the front.
    fn show_instance(&self, instance: &InstanceId) {
        self.come_to_front();
        let origin = Some(self.origin());
        let switched = {
            let mut tabs = self.session.tabs().borrow_mut();
            tabs.find_remote(instance)
                .and_then(|index| tabs.show(index, origin))
        };
        if let Some(switched) = switched {
            self.show_tab(switched, false);
        }
    }

    /// `namplivi.exe --quit` asks this copy to close, as the installer does: over a dialog it
    /// stays, as that dialog waits for its user, and that dialog comes to the front, as for a
    /// close of the window; otherwise it closes as Quit does, asking first about unsaved changes,
    /// in front so that the question is read. The asker learns which.
    fn quit_asked(&self, mut stream: std::net::TcpStream) {
        app_log::write(LogKind::Event, "channel: asked to quit");
        let answer = if self.dialog_open() {
            self.come_to_front();
            channel::kind::DIALOG_OPEN
        } else {
            if self.is_modified() {
                self.come_to_front();
            }
            // The window's own close, which says whether the close event was vetoed; the
            // frame's shadows it and says nothing.
            if WxWidget::close(&self.frame, false) {
                channel::kind::CLOSING
            } else {
                channel::kind::KEPT
            }
        };
        app_log::write(LogKind::Event, &format!("channel: quit answered {answer}"));
        let message = channel::Message::new(serde_json::json!({ "type": answer }));
        let _ = channel::write(&mut stream, &message);
    }

    /// Whether a dialog waits for its user, before which the application does not close: its
    /// modal loop would outlive the window and keep the process running.
    pub(super) fn dialog_open(&self) -> bool {
        // ship-shape's dialogs are not Namplivi's: a flow that runs counts as a dialog open.
        self.modal_depth.get() > 0
            || self.update_state() == namplivi_core::updates::UpdateState::Running
    }

    /// Whether the tab in front stays there: a dialog acts on it, or a file browser's command does
    /// until its file is applied, past the browser itself.
    fn front_held(&self) -> bool {
        self.modal_depth.get() > 0 || self.browsing.get() > 0
    }

    pub(super) fn come_to_front(&self) {
        platform::bring_to_front(self.frame.get_handle());
    }

    /// Every tab named again in the language in use: the words Namplivi puts in a tab's name
    /// follow it, the project's and the track's own words stay.
    pub(super) fn rename_tabs(&self) {
        if self.session.tabs().borrow().local().name()
            != project_name(self.document.borrow().path())
        {
            self.name_local_tab();
        }
        let remotes: Vec<_> = self
            .remotes
            .borrow()
            .iter()
            .map(|(instance, worker)| (instance.clone(), worker.remote().names()))
            .collect();
        for (instance, names) in remotes {
            self.rename_remote(&instance, names.track.as_deref(), names.host.as_deref());
        }
        self.show_title();
    }

    /// The local tab takes the name of the project open, after an opening or a save.
    pub(super) fn name_local_tab(&self) {
        let name = project_name(self.document.borrow().path());
        self.session.tabs().borrow_mut().rename(0, &name);
        self.notebook.set_page_text(0, &name);
        self.show_title();
    }
}
