//! "Folders…" of the Options menu: the models folder and the impulse responses folder, each in a
//! field that shows its path, with a button that chooses another. Nothing is written before OK.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use namplivi_core::folders::UserFolders;
use namplivi_core::text::{plain, t};
use wxdragon::prelude::*;

use crate::window::answer_emergency_mute;

pub fn title() -> String {
    t("Folders")
}

pub fn models_label() -> String {
    t("&Models folder")
}

pub fn impulse_responses_label() -> String {
    t("&Impulse responses folder")
}

/// What F1 says in the window, on a control without a help of its own.
fn help() -> String {
    t(
        "The models folder and the impulse responses folder: each field shows a path, and the button after it chooses another. OK keeps them; Cancel changes nothing.",
    )
}

fn models_help() -> String {
    t(
        "The folder where choosing a NAM model starts by default, and where the models downloaded from TONE3000 go.",
    )
}

fn impulse_responses_help() -> String {
    t(
        "The folder where choosing an impulse response starts by default, and where the impulse responses downloaded from TONE3000 go.",
    )
}

fn browse_help() -> String {
    t("Chooses another folder for the field before it. Nothing is kept before OK.")
}

fn ok_help() -> String {
    t("Keeps these folders and closes the window.")
}

/// A folder's field, after its caption, and the button that chooses another.
#[derive(Clone, Copy)]
struct Row {
    field: TextCtrl,
    browse: Button,
}

impl Row {
    fn new(panel: &Panel, sizer: &BoxSizer, label: &str, folder: &std::path::Path) -> Row {
        let caption = StaticText::builder(panel).with_label(label).build();
        let field = TextCtrl::builder(panel)
            .with_value(&folder.display().to_string())
            .with_style(TextCtrlStyle::ReadOnly)
            .build();
        // wxWidgets leaves a single-line read-only field out of Tab's round.
        field.enable_focus_from_keyboard();
        // TRANSLATORS: The button that chooses another folder, after the field that shows one.
        let browse = Button::builder(panel).with_label(&t("Browse")).build();
        sizer.add(
            &caption,
            0,
            SizerFlag::Left | SizerFlag::Right | SizerFlag::Top,
            8,
        );
        let line = BoxSizer::builder(Orientation::Horizontal).build();
        line.add(&field, 1, SizerFlag::All | SizerFlag::Expand, 4);
        line.add(&browse, 0, SizerFlag::All, 4);
        sizer.add_sizer(
            &line,
            0,
            SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right,
            4,
        );
        let picker_title = plain(label);
        let (dialog_field, parent) = (field, *panel);
        browse.on_click(move |_| {
            let picker =
                DirDialog::builder(&parent, &picker_title, &dialog_field.get_value()).build();
            if picker.show_modal() == ID_OK
                && let Some(path) = picker.get_path()
            {
                dialog_field.set_value(&path);
            }
        });
        Row { field, browse }
    }

    fn folder(&self) -> PathBuf {
        PathBuf::from(self.field.get_value())
    }
}

/// Shows the dialog over `parent` on `folders`: the folders chosen once OK is pressed, `None` on
/// Cancel. The projects folder is not one of them.
pub fn show(parent: &dyn WxWidget, folders: &UserFolders) -> Option<UserFolders> {
    let dialog = Dialog::builder(parent, &title()).build();
    answer_emergency_mute(&dialog);
    let panel = Panel::builder(&dialog).build();
    panel.set_label("");
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let models = Row::new(&panel, &sizer, &models_label(), &folders.models);
    let impulse_responses = Row::new(
        &panel,
        &sizer,
        &impulse_responses_label(),
        &folders.impulse_responses,
    );
    let ok = Button::builder(&panel)
        .with_id(ID_OK)
        .with_label(&t("&OK"))
        .build();
    let cancel = Button::builder(&panel)
        .with_id(ID_CANCEL)
        .with_label(&t("&Cancel"))
        .build();
    ok.set_default();
    dialog.set_escape_id(ID_CANCEL);
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add(&ok, 0, SizerFlag::All, 8);
    buttons.add(&cancel, 0, SizerFlag::All, 8);
    sizer.add_sizer(&buttons, 0, SizerFlag::AlignRight, 0);
    panel.set_sizer(sizer, true);
    let dialog_sizer = BoxSizer::builder(Orientation::Vertical).build();
    dialog_sizer.add(&panel, 1, SizerFlag::Expand, 0);
    dialog.set_sizer_and_fit(dialog_sizer, true);
    dialog.set_size(Size::new(640, dialog.get_size().height));
    dialog.centre();
    models.field.set_focus();

    let accepted = Rc::new(RefCell::new(None));
    let chosen = accepted.clone();
    let projects = folders.projects.clone();
    ok.on_click(move |event| {
        event.event.skip(false);
        *chosen.borrow_mut() = Some(UserFolders {
            models: models.folder(),
            impulse_responses: impulse_responses.folder(),
            projects: projects.clone(),
        });
        dialog.end_modal(ID_OK);
    });
    let (models_field, impulse_responses_field) = (models.field, impulse_responses.field);
    let browse = [models.browse, impulse_responses.browse];
    let _help = crate::help_keys::register(dialog, move || {
        crate::help_keys::of_focused(
            &[
                (&models_field, models_help),
                (&impulse_responses_field, impulse_responses_help),
                (&browse[0], browse_help),
                (&browse[1], browse_help),
                (&ok, ok_help),
            ],
            help,
        )
    });
    dialog.show_modal();
    dialog.destroy();
    accepted.borrow_mut().take()
}
