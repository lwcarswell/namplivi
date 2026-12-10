//! Projects: open (Ctrl+O), save (Ctrl+S), save as (Ctrl+Shift+S), and the question asked
//! before changes would be lost. The file format is the core's (`project`).

use std::path::{Path, PathBuf};

use namplivi_core::project::{self, Document, Project};

use super::*;

impl MainWindow {
    /// The local tab's chain as it is now: what a save writes, and what closing protects. The
    /// audio configuration is the machine's, in the settings: no part of it. A remote tab's chain
    /// lives in its instance.
    pub(super) fn current_project(&self) -> Project {
        Project {
            chain: self
                .session
                .tabs()
                .borrow_mut()
                .local_mut()
                .session()
                .chain()
                .clone(),
        }
    }

    pub(super) fn is_modified(&self) -> bool {
        self.document.borrow().is_modified(&self.current_project())
    }

    /// The folder the file dialogs start in: the open project's, otherwise the last one a
    /// project was opened from or saved in, otherwise the projects folder.
    fn project_folder(&self) -> String {
        let own = self
            .document
            .borrow()
            .path()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        self.start_folder(folders::Kind::Project, own.as_deref())
            .display()
            .to_string()
    }

    /// Ctrl+O. The chosen file is read and validated in full first: a refused one leaves the
    /// open chain as it was. Then the changes are protected, and the project replaces the chain,
    /// its history and the internal clipboard. Sound that plays goes on with the new chain;
    /// stopped, it stays stopped. The audio configuration stays as it was.
    pub(super) fn open_project(&self) {
        let origin = self.origin();
        let folder = self.project_folder();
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
        let project = match project::load(&path) {
            Ok(project) => project,
            Err(error) => {
                app_log::write(
                    LogKind::Error,
                    &format!("project {} refused: {error:?}", path.display()),
                );
                self.warn(&project::refused_text(&error));
                self.restore(origin);
                return;
            }
        };
        if !self.protect_changes() {
            self.restore(origin);
            return;
        }
        self.close_meter(false);
        *self.session.borrow_mut() = Session::new(project.chain.clone());
        *self.document.borrow_mut() = Document::opened(path.clone(), project);
        if let Some(dir) = path.parent() {
            self.remember_folder(folders::Kind::Project, dir);
        }
        self.name_local_tab();
        app_log::write(
            LogKind::Event,
            &format!("project {} opened", path.display()),
        );
        self.show_chain();
        self.page().chain.tree.set_focus();
        // After the session: the work takes the chain it holds now.
        let outcome = self.transport.borrow_mut().project_opened();
        let reloading = outcome.work.is_some();
        self.announce(
            Announcement::ProjectOpened,
            &project::opened_text(reloading),
            Priority::Ordinary,
        );
        self.follow(outcome);
    }

    /// Ctrl+N. Once the changes are protected, an empty chain replaces the chain, its history and
    /// the internal clipboard, and the project's file is forgotten: the next Ctrl+S asks where.
    /// The sound goes on, through the empty chain.
    pub(super) fn new_chain(&self) {
        let origin = self.origin();
        if !self.protect_changes() {
            self.restore(origin);
            return;
        }
        let plan = engine::snapshot(&self.session.borrow().heard());
        *self.session.borrow_mut() = Session::new(Chain::empty());
        *self.document.borrow_mut() = Document::default();
        self.name_local_tab();
        app_log::write(LogKind::Event, "new chain");
        self.show_chain();
        self.reload_if_changed(&plan);
        self.page().chain.tree.set_focus();
        self.announce(
            Announcement::NewChain,
            &project::new_chain_text(),
            Priority::Ordinary,
        );
    }

    /// Ctrl+S, or Ctrl+Shift+S with `choose`: writes the chain,
    /// keeping the previous save as `.bak`. A first save asks where, and so does the first save
    /// of a project opened from a name without an extension: the name with the project's
    /// extension is proposed, never written over unasked. Whether it was saved.
    pub(super) fn save_project(&self, choose: bool) -> bool {
        // Text typed in a setting is part of the chain to save; a refused one keeps the focus.
        if self.page().pane.has_focus() && !self.accept_draft() {
            return false;
        }
        let known = self.document.borrow().path().map(Path::to_path_buf);
        let path = match known {
            Some(path) if !choose && !project::needs_new_name(&path) => path,
            known => {
                let file = known
                    .map(|path| project::save_path(&path))
                    .as_deref()
                    .and_then(Path::file_name)
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let folder = self.project_folder();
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
                    return false;
                };
                let path = project::save_path(&chosen);
                // Under the project filter the dialog itself appends `.namplivi`; under "All
                // files" it does not, and it asked about the name typed, not this one.
                if path != chosen && path.exists() && !self.confirm_replace(&path) {
                    return false;
                }
                path
            }
        };
        let project = self.current_project();
        match project::save(&path, &project) {
            Ok(()) => {
                app_log::write(LogKind::Event, &format!("project {} saved", path.display()));
                self.announce(
                    Announcement::ProjectSaved,
                    &project::saved_text(&path),
                    Priority::Ordinary,
                );
                if let Some(dir) = path.parent() {
                    self.remember_folder(folders::Kind::Project, dir);
                }
                self.document.borrow_mut().saved(path, project);
                self.name_local_tab();
                true
            }
            Err(error) => {
                app_log::write(
                    LogKind::Error,
                    &format!("project {} not saved: {error:?}", path.display()),
                );
                self.warn(&error.text());
                false
            }
        }
    }

    /// Whether the user agrees to write over `path`. No is the default.
    pub(super) fn confirm_replace(&self, path: &Path) -> bool {
        let answer = self.modal(|| {
            MessageDialog::builder(&self.frame, &project::replace_question(path), "Namplivi")
                .with_style(
                    MessageDialogStyle::YesNo
                        | MessageDialogStyle::NoDefault
                        | MessageDialogStyle::IconQuestion,
                )
                .build()
                .show_modal()
        });
        app_log::write(
            LogKind::Event,
            &format!("replace {}: answer {answer}", path.display()),
        );
        answer == ID_YES
    }

    /// Before what would lose unsaved changes: asks whether to save them. `false` when the user
    /// cancels, or a save fails or is cancelled. Nothing is asked without changes.
    pub(super) fn protect_changes(&self) -> bool {
        if !self.is_modified() {
            return true;
        }
        app_log::write(LogKind::Event, "unsaved changes: asked");
        let answer = self.modal(|| {
            MessageDialog::builder(&self.frame, &project::unsaved_question(), "Namplivi")
                .with_style(
                    MessageDialogStyle::YesNo
                        | MessageDialogStyle::Cancel
                        | MessageDialogStyle::IconQuestion,
                )
                .build()
                .show_modal()
        });
        app_log::write(LogKind::Event, &format!("unsaved changes: answer {answer}"));
        match answer {
            ID_YES => self.save_project(false),
            ID_NO => true,
            _ => false,
        }
    }

    pub(super) fn warn(&self, text: &str) {
        self.modal(|| {
            MessageDialog::builder(&self.frame, text, "Namplivi")
                .with_style(MessageDialogStyle::OK | MessageDialogStyle::IconWarning)
                .build()
                .show_modal()
        });
    }
}
