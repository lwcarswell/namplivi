//! The commands that act otherwise in a remote tab (`namplivi_core::tabs`): Ctrl+S writes a copy of
//! the instance's chain, a new chain empties that chain and opening a project replaces it (`run` refuses the local audio's
//! commands), and an instance that disappears takes its tab with it.

use std::path::{Path, PathBuf};

use namplivi_core::project;
use namplivi_core::tabs::{CopyTarget, instance_closed_text, remote_opened_text};

use super::*;

impl MainWindow {
    /// Runs `id` as a remote tab means it, when the tab in front is one: whether it was taken.
    pub(super) fn run_in_remote(&self, id: CommandId) -> bool {
        if self.current_instance().is_none() {
            return false;
        }
        match id {
            CommandId::NewChain => self.new_chain_in_instance(),
            CommandId::OpenProject => self.open_into_instance(),
            CommandId::SaveProject => self.save_instance_copy(false),
            CommandId::SaveAs => self.save_instance_copy(true),
            _ => return false,
        }
        true
    }

    /// Ctrl+N in a remote tab: the instance's chain emptied as one undo step, without a question,
    /// as Ctrl+Z gives it back. The instance hears it at once.
    fn new_chain_in_instance(&self) {
        let plan = engine::snapshot(&self.session.borrow().heard());
        self.session.tabs().borrow_mut().current_mut().new_chain();
        app_log::write(LogKind::Event, "new chain in a remote tab");
        self.reload_if_changed(&plan);
        self.show_chain();
        self.page().chain.tree.set_focus();
        self.announce(
            Announcement::NewChain,
            &project::new_chain_text(),
            Priority::Ordinary,
        );
    }

    /// "Open a chain…" in a remote tab: the file, validated in full, replaces the instance's chain
    /// as one undo step, without a question, as Ctrl+Z gives it back. The instance hears it at
    /// once.
    fn open_into_instance(&self) {
        let origin = self.origin();
        let folder = self.copy_folder();
        let path = self.modal(|| {
            let picker = FileDialog::builder(&self.frame)
                .with_message(&plain(&command_label(CommandId::OpenProject)))
                .with_default_dir(&folder)
                .with_wildcard(&project::filter())
                .with_style(FileDialogStyle::Open | FileDialogStyle::FileMustExist)
                .build();
            (picker.show_modal() == ID_OK)
                .then(|| picker.get_path())
                .flatten()
        });
        let Some(path) = path.map(PathBuf::from) else {
            self.restore(origin);
            return;
        };
        let plan = engine::snapshot(&self.session.borrow().heard());
        let opened = self
            .session
            .tabs()
            .borrow_mut()
            .current_mut()
            .open_copy(&path);
        if let Err(error) = opened {
            app_log::write(
                LogKind::Error,
                &format!(
                    "project {} refused in a remote tab: {error:?}",
                    path.display()
                ),
            );
            self.warn(&project::refused_text(&error));
            self.restore(origin);
            return;
        }
        app_log::write(
            LogKind::Event,
            &format!("project {} opened in a remote tab", path.display()),
        );
        if let Some(dir) = path.parent() {
            self.remember_folder(folders::Kind::Project, dir);
        }
        self.reload_if_changed(&plan);
        self.show_chain();
        self.page().chain.tree.set_focus();
        self.announce(
            Announcement::InstanceChainOpened,
            &remote_opened_text(),
            Priority::Ordinary,
        );
    }

    /// Ctrl+S in a remote tab, or Ctrl+Shift+S with `choose`: a copy of the instance's chain in a
    /// project file. The first one asks where; the next ones rewrite the same file.
    fn save_instance_copy(&self, choose: bool) {
        // Text typed in a setting is part of the chain to save; a refused one keeps the focus.
        if self.page().pane.has_focus() && !self.accept_draft() {
            return;
        }
        let target = self.session.tabs().borrow().current().copy_target(choose);
        let path = match target {
            CopyTarget::Write(path) => path,
            CopyTarget::Ask { proposed } => {
                let file = proposed
                    .as_deref()
                    .map(project::save_path)
                    .as_deref()
                    .and_then(Path::file_name)
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let folder = self.copy_folder();
                let chosen = self.modal(|| {
                    let picker = FileDialog::builder(&self.frame)
                        .with_message(&plain(&command_label(CommandId::SaveAs)))
                        .with_default_dir(&folder)
                        .with_default_file(&file)
                        .with_wildcard(&project::filter())
                        .with_style(FileDialogStyle::Save | FileDialogStyle::OverwritePrompt)
                        .build();
                    (picker.show_modal() == ID_OK)
                        .then(|| picker.get_path())
                        .flatten()
                });
                let Some(chosen) = chosen.map(PathBuf::from) else {
                    return;
                };
                let path = project::save_path(&chosen);
                // As for the local tab: the dialog asked about the name typed, not this one.
                if path != chosen && path.exists() && !self.confirm_replace(&path) {
                    return;
                }
                path
            }
        };
        let saved = self
            .session
            .tabs()
            .borrow_mut()
            .current_mut()
            .save_copy(&path);
        match saved {
            Ok(()) => {
                app_log::write(
                    LogKind::Event,
                    &format!("remote tab's copy {} saved", path.display()),
                );
                if let Some(dir) = path.parent() {
                    self.remember_folder(folders::Kind::Project, dir);
                }
                self.announce(
                    Announcement::ProjectSaved,
                    &project::saved_text(&path),
                    Priority::Ordinary,
                );
            }
            Err(error) => {
                app_log::write(
                    LogKind::Error,
                    &format!("remote tab's copy {} not saved: {error:?}", path.display()),
                );
                self.warn(&error.text());
            }
        }
    }

    /// The folder a remote tab's file dialogs start in: that of the file its copy goes to or its
    /// chain came from, otherwise the local project's, otherwise as for the local tab.
    fn copy_folder(&self) -> String {
        let tabs = self.session.tabs().borrow();
        let CopyTarget::Ask { proposed } = tabs.current().copy_target(true) else {
            unreachable!("a chosen copy always asks");
        };
        let own = proposed
            .or_else(|| self.document.borrow().path().map(Path::to_path_buf))
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        drop(tabs);
        self.start_folder(folders::Kind::Project, own.as_deref())
            .display()
            .to_string()
    }

    /// The link of `instance` closed: the host closed, the track or the plugin went. Its tab
    /// closes and says so, unless a new link of the same instance took it over meanwhile.
    pub(super) fn instance_gone(&self, instance: &InstanceId) {
        let relinked = self
            .remotes
            .borrow()
            .get(instance)
            .is_some_and(|worker| worker.remote().is_open());
        if relinked {
            return;
        }
        self.remotes.borrow_mut().remove(instance);
        let closed = {
            let mut tabs = self.session.tabs().borrow_mut();
            tabs.find_remote(instance)
                .and_then(|index| tabs.close(index).ok().map(|closed| (index, closed)))
        };
        // Its tab was already closed by Ctrl+F4.
        let Some((index, closed)) = closed else {
            return;
        };
        let name = closed.tab.name().to_string();
        app_log::write(
            LogKind::Event,
            &format!("instance {instance:?} gone: tab {name:?} closed"),
        );
        self.notebook.remove_page(index);
        let page = self.pages.borrow_mut().remove(index);
        page.panel.destroy();
        if closed.was_current {
            self.notebook.change_selection(closed.switched.to);
            self.show_chain();
            self.restore(closed.switched.focus.unwrap_or(Origin::Chain));
        } else {
            // Another tab was in front: it stays, and so does the focus in it.
            self.notebook.change_selection(closed.switched.to);
        }
        self.show_title();
        self.announce(
            Announcement::InstanceClosed,
            &instance_closed_text(&name),
            Priority::Ordinary,
        );
    }
}
