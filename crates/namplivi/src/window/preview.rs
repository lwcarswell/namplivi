//! The preview of a browser (`namplivi_core::preview`): the trial chain played on the tab that was
//! in front when the browser opened, by the path of every change of the chain, and the project's
//! chain given back once the browser closes. A refusal of the engine silences the block instead
//! of being said.

use namplivi_core::chain::NodeId;
use namplivi_core::preview::{Preview, Trial, alone_hindrance, journal_text};

use super::*;
use crate::file_browser::{FileKind, Previewer};

/// What a browser hears through: the block it was opened for, on the tab then in front, a remote
/// tab by its instance.
pub(super) struct WindowPreview {
    pub(super) tab: Option<InstanceId>,
    pub(super) block: NodeId,
    /// For a block being added: the project with the block where adding puts it.
    pub(super) placed: Option<Chain>,
    pub(super) kind: FileKind,
}

impl Previewer for WindowPreview {
    fn hear(&self, trial: Option<Trial>, file: &str, alone: bool) {
        let preview = trial.map(|trial| {
            let preview = Preview::new(self.block, alone, trial);
            match &self.placed {
                Some(placed) => preview.in_chain(placed.clone()),
                None => preview,
            }
        });
        crate::with_window(|w| w.hear(&self.tab, preview, file));
    }

    fn alone_hindrance(&self) -> Option<String> {
        if !self.kind.description().alone_needs_a_model {
            return None;
        }
        let chain = match &self.placed {
            Some(placed) => placed.clone(),
            None => crate::with_window(|w| w.session.borrow().chain().clone())?,
        };
        alone_hindrance(&chain, self.block)
    }

    fn gone(&self) -> bool {
        let Some(instance) = &self.tab else {
            return false;
        };
        // A new link of the same instance takes the tab over: the tab stays.
        crate::with_window(|w| {
            !w.remotes
                .borrow()
                .get(instance)
                .is_some_and(|worker| worker.remote().is_open())
        })
        .unwrap_or(true)
    }

    fn in_force(&self) -> Option<Trial> {
        crate::with_window(|w| {
            w.in_front(&self.tab)
                .then(|| w.session.borrow().preview().map(|p| p.trial().clone()))
                .flatten()
        })
        .flatten()
    }
}

/// The name of the file at `path`, as the Journal names it.
fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map_or_else(|| path.to_string(), |f| f.to_string_lossy().into_owned())
}

impl MainWindow {
    /// Whether the tab in front is `tab`, the local tab for `None`.
    pub(super) fn in_front(&self, tab: &Option<InstanceId>) -> bool {
        self.current_instance() == *tab
    }

    /// Plays `preview` on the tab in front, or the project's chain for `None`. Another tab in
    /// front than the browser's, after an instance linked meanwhile, hears nothing of it.
    /// `file` is the path of the file tried, which the Journal names.
    fn hear(&self, tab: &Option<InstanceId>, preview: Option<Preview>, file: &str) {
        if !self.in_front(tab) {
            return;
        }
        // The same trial asked again, as the list is filled again, is not written twice.
        let changed = self.session.borrow().preview().map(Preview::trial)
            != preview.as_ref().map(Preview::trial);
        if changed && let Some(preview) = &preview {
            self.journal(&journal_text(&file_name(file), preview.trial()));
        }
        let plan = engine::snapshot(&self.session.borrow().heard());
        self.session.borrow_mut().set_preview(preview);
        self.reload_if_changed(&plan);
    }

    /// Ends the preview of the tab `tab`: its project's chain is heard again. On the tab in front,
    /// by the path of every change; on another, its instance gets its chain.
    pub(super) fn end_preview(&self, tab: &Option<InstanceId>) {
        if self.in_front(tab) {
            self.hear(tab, None, "");
            return;
        }
        let chain = {
            let mut tabs = self.session.tabs().borrow_mut();
            let index = match tab {
                Some(instance) => tabs.find_remote(instance),
                None => Some(0),
            };
            let Some(session) = index.and_then(|i| tabs.get_mut(i)).map(|t| t.session_mut()) else {
                return;
            };
            if session.preview().is_none() {
                return;
            }
            session.set_preview(None);
            session.chain().clone()
        };
        if let Some(instance) = tab
            && let Some(worker) = self.remotes.borrow().get(instance)
        {
            worker.publish(chain);
        }
    }

    /// The engine refused the chain published under `generation`: when it is the preview's trial
    /// of a file, the block falls silent with the engine's reason, and the device opens again,
    /// unsaid. `false` when the refusal is not the preview's.
    pub(super) fn preview_refused(&self, generation: u64, error: &str) -> bool {
        let silenced = match self.session.borrow().preview() {
            Some(preview) if preview.trial().is_file() => {
                (preview.trial().clone(), preview.silenced(error.to_string()))
            }
            _ => return false,
        };
        let outcome = self.transport.borrow_mut().trial_refused(generation);
        if outcome.work.is_none() {
            return false;
        }
        let (refused, silenced) = silenced;
        self.journal_refusal(&refused, &silenced);
        self.session.borrow_mut().set_preview(Some(silenced));
        self.follow(outcome);
        true
    }

    /// The instance `instance` refused a chain: when its tab is in front and previews a file,
    /// the block falls silent with the plugin's reason. `false` when the refusal is not the
    /// preview's.
    pub(super) fn remote_preview_refused(&self, instance: &InstanceId, error: &str) -> bool {
        if !self.in_front(&Some(instance.clone())) {
            return false;
        }
        let silenced = match self.session.borrow().preview() {
            Some(preview) if preview.trial().is_file() => {
                (preview.trial().clone(), preview.silenced(error.to_string()))
            }
            _ => return false,
        };
        let (refused, silenced) = silenced;
        self.journal_refusal(&refused, &silenced);
        let plan = engine::snapshot(&self.session.borrow().heard());
        self.session.borrow_mut().set_preview(Some(silenced));
        self.reload_if_changed(&plan);
        true
    }

    fn journal_refusal(&self, refused: &Trial, silenced: &Preview) {
        let path = match refused {
            Trial::Model { asset, .. } => &asset.path,
            Trial::Response { asset } => &asset.path,
            Trial::Silent { .. } => return,
        };
        app_log::write(
            LogKind::Error,
            &format!("preview refused by the engine: {path}"),
        );
        self.journal(&journal_text(&file_name(path), silenced.trial()));
    }

    /// Before the application closes: no instance keeps a trial chain. Each remote tab that
    /// previews gets its project's chain, sent at once.
    pub(super) fn end_remote_previews(&self) {
        let mut tabs = self.session.tabs().borrow_mut();
        for index in 0..tabs.len() {
            let Some(tab) = tabs.get_mut(index) else {
                continue;
            };
            let TabKind::Remote(instance) = tab.kind().clone() else {
                continue;
            };
            if tab.session().preview().is_none() {
                continue;
            }
            tab.session_mut().set_preview(None);
            let chain = tab.session().chain().clone();
            if let Some(worker) = self.remotes.borrow().get(&instance)
                && let Err(error) = worker.remote().publish(&chain)
            {
                app_log::write(LogKind::Error, &format!("instance: {error:?}"));
            }
        }
    }
}
