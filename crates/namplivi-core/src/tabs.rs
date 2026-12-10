//! The tabs of the window. The local tab, the standalone application with its project and its
//! device, is always there, first, and never closes. A remote tab edits one instance of the
//! plugin, which it names by a stable identifier. Each tab has its own session (chain, history,
//! selection) and remembers where the focus was in it, so that coming back puts it there again.
//!
//! `F` is where the focus was, as the window knows its controls.

use std::path::{Path, PathBuf};

use crate::chain::{Chain, same_name};
use crate::commands::CommandId;
use crate::project::{self, Project, ProjectError};
use crate::session::Session;
use crate::text::{fill, t};

/// The most tabs Ctrl+1 to Ctrl+9 reach.
pub const NUMBERED_TABS: usize = 9;

/// The stable identifier of one instance of the plugin: it survives saves of the host's session,
/// and one instance never has two tabs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InstanceId(pub String);

impl InstanceId {
    /// An identifier no instance holds yet, a GUID as the plugin makes its own.
    pub fn fresh() -> InstanceId {
        InstanceId(crate::chain::NodeId::new().to_string())
    }
}

/// Where an instance that links goes ([`Tabs::link`]): the tab at `index`, which names the
/// instance by `instance`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linked {
    pub index: usize,
    pub instance: InstanceId,
    /// Whether the tab is new; otherwise it is the instance's own, its chain replaced.
    pub opened: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabKind {
    Local,
    Remote(InstanceId),
}

#[derive(Debug)]
pub struct Tab<F> {
    kind: TabKind,
    name: String,
    session: Session,
    /// Where the focus was when the tab was left; `None` until it is left once.
    focus: Option<F>,
    /// A remote tab's copy: the file Ctrl+S writes without asking, once it has written it.
    copy: Option<PathBuf>,
    /// The file a remote tab's chain was opened from, which the next Ctrl+S proposes.
    opened: Option<PathBuf>,
}

/// Where Ctrl+S writes a remote tab's copy of its instance's chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopyTarget {
    /// The file written before, rewritten without a question.
    Write(PathBuf),
    /// The user is asked where, `proposed` offered first.
    Ask { proposed: Option<PathBuf> },
}

impl<F> Tab<F> {
    fn new(kind: TabKind, name: &str, session: Session) -> Self {
        Tab {
            kind,
            name: name.to_string(),
            session,
            focus: None,
            copy: None,
            opened: None,
        }
    }

    pub fn kind(&self) -> &TabKind {
        &self.kind
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    /// Ctrl+S in a remote tab, or Ctrl+Shift+S with `choose`: the first copy asks where, proposing
    /// the file the chain was opened from in this tab; the next ones rewrite the same file.
    pub fn copy_target(&self, choose: bool) -> CopyTarget {
        match (&self.copy, choose) {
            (Some(path), false) => CopyTarget::Write(path.clone()),
            (copy, _) => CopyTarget::Ask {
                proposed: self.opened.clone().or_else(|| copy.clone()),
            },
        }
    }

    /// Writes a copy of the tab's chain to `path` as a project. Ctrl+S rewrites that file from
    /// then on.
    pub fn save_copy(&mut self, path: &Path) -> Result<(), ProjectError> {
        let copy = Project {
            chain: self.session.chain().clone(),
        };
        project::save(path, &copy)?;
        self.copy = Some(path.to_path_buf());
        self.opened = None;
        Ok(())
    }

    /// Replaces the tab's chain by the project at `path`, read and validated in full first, as one
    /// undo step: a refused file leaves the chain as it was. The next Ctrl+S proposes that file.
    pub fn open_copy(&mut self, path: &Path) -> Result<(), ProjectError> {
        let opened = project::load(path)?;
        self.session.replace(opened.chain);
        self.copy = None;
        self.opened = Some(path.to_path_buf());
        Ok(())
    }

    /// Empties the tab's chain as one undo step, and forgets the files its copy went to or came
    /// from: the next Ctrl+S asks where. An empty chain stays as it is, with no step.
    pub fn new_chain(&mut self) {
        if !self.session.chain().is_empty() {
            self.session.replace(Chain::empty());
        }
        self.copy = None;
        self.opened = None;
    }
}

/// Why a command of the local audio is refused in a remote tab: the DAW holds that instance's
/// sound. `None` for any other command.
pub fn remote_refusal(id: CommandId) -> Option<String> {
    held_by_the_daw(id).then(remote_refusal_text)
}

/// Whether `id` is a command of the local audio, which a remote tab refuses.
pub fn held_by_the_daw(id: CommandId) -> bool {
    matches!(id, CommandId::AudioSettings | CommandId::AudioToggle)
}

/// What a command of the local audio says in a remote tab.
pub fn remote_refusal_text() -> String {
    t(
        "The DAW holds this instance's sound: starting, stopping and audio devices are set in the DAW.",
    )
}

/// What the application says when a project opened in a remote tab replaced its instance's chain.
pub fn remote_opened_text() -> String {
    t("Chain opened in the instance.")
}

/// What the application says when an instance disappears and its tab closes.
pub fn instance_closed_text(name: &str) -> String {
    fill(&t("Instance closed: {0}."), &[name])
}

/// A change of tab: the tab left, the tab now current, and where the focus goes in it, `None`
/// for the window's first control. Leaving a tab for itself moves nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Switched<F> {
    pub from: usize,
    pub to: usize,
    pub focus: Option<F>,
}

impl<F> Switched<F> {
    pub fn moved(&self) -> bool {
        self.from != self.to
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabError {
    /// Ctrl+digit beyond the tabs open: the number asked for, from 1.
    NoSuchTab(usize),
    /// The local tab does not close.
    LocalTab,
}

impl TabError {
    /// What the application says of the refusal.
    pub fn text(&self) -> String {
        match self {
            TabError::NoSuchTab(number) => fill(&t("There is no tab {0}."), &[&number.to_string()]),
            TabError::LocalTab => t("The local tab does not close."),
        }
    }
}

/// A tab closed, and the change of tab that followed.
#[derive(Debug)]
pub struct Closed<F> {
    pub tab: Tab<F>,
    pub switched: Switched<F>,
    /// The tab closed was the one in front: another is shown, even when it takes the same place.
    pub was_current: bool,
}

#[derive(Debug)]
pub struct Tabs<F> {
    tabs: Vec<Tab<F>>,
    current: usize,
}

impl<F: Clone> Tabs<F> {
    /// The local tab alone, named `name`, on `session`.
    pub fn new(name: &str, session: Session) -> Self {
        Tabs {
            tabs: vec![Tab::new(TabKind::Local, name, session)],
            current: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    /// Never: the local tab is always there.
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn current_index(&self) -> usize {
        self.current
    }

    pub fn current(&self) -> &Tab<F> {
        &self.tabs[self.current]
    }

    pub fn current_mut(&mut self) -> &mut Tab<F> {
        &mut self.tabs[self.current]
    }

    pub fn get(&self, index: usize) -> Option<&Tab<F>> {
        self.tabs.get(index)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut Tab<F>> {
        self.tabs.get_mut(index)
    }

    pub fn tabs(&self) -> impl Iterator<Item = &Tab<F>> {
        self.tabs.iter()
    }

    /// The local tab: always the first.
    pub fn local(&self) -> &Tab<F> {
        &self.tabs[0]
    }

    /// The local tab: always the first.
    pub fn local_mut(&mut self) -> &mut Tab<F> {
        &mut self.tabs[0]
    }

    pub fn rename(&mut self, index: usize, name: &str) {
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.name = name.to_string();
        }
    }

    /// Adds a remote tab for `instance` after the others, without going to it: its index. An
    /// instance that has a tab already keeps it, and no second one opens.
    pub fn open_remote(&mut self, instance: InstanceId, name: &str, session: Session) -> usize {
        if let Some(index) = self.find_remote(&instance) {
            return index;
        }
        self.tabs
            .push(Tab::new(TabKind::Remote(instance), name, session));
        self.tabs.len() - 1
    }

    /// An instance links with the identifier `instance`, its chain in `session`. `live`: another
    /// instance linked now holds that identifier, so this one is a copy of it (a duplicated track
    /// or plugin, a session opened twice): it gets a fresh identifier and a tab of its own, named
    /// `name`. Otherwise an instance that has a tab is the same one linking again, its previous
    /// link closed: its tab keeps its name and takes `session`, the version the host restored,
    /// with a history of its own, so that no undo brings back a chain the instance no longer has.
    /// An instance without a tab gets one named `name`. Nothing changes the tab in front.
    pub fn link(
        &mut self,
        instance: InstanceId,
        live: bool,
        name: &str,
        session: Session,
    ) -> Linked {
        let instance = if live { InstanceId::fresh() } else { instance };
        if let Some(index) = self.find_remote(&instance) {
            let tab = &mut self.tabs[index];
            let mut session = session;
            session.set_clipboard(tab.session.take_clipboard());
            tab.session = session;
            return Linked {
                index,
                instance,
                opened: false,
            };
        }
        self.tabs
            .push(Tab::new(TabKind::Remote(instance.clone()), name, session));
        Linked {
            index: self.tabs.len() - 1,
            instance,
            opened: true,
        }
    }

    /// The name a remote tab takes, as [`remote_name`] makes it, never the name of another tab:
    /// "Instance <n>" takes the first number free, and a track's name taken already gets the first
    /// number free after it, " (2)", " (3)"... `except` is the tab being renamed, whose own name
    /// counts as free.
    pub fn remote_tab_name(
        &self,
        track: Option<&str>,
        host: Option<&str>,
        except: Option<usize>,
    ) -> String {
        let taken = |name: &str| {
            self.tabs
                .iter()
                .enumerate()
                .any(|(i, tab)| Some(i) != except && same_name(&tab.name, name))
        };
        if track.is_none() {
            return (1..)
                .map(|n| remote_name(None, host, n))
                .find(|name| !taken(name))
                .expect("a free number exists");
        }
        let desired = remote_name(track, host, 0);
        if !taken(&desired) {
            return desired;
        }
        (2..)
            .map(|n| format!("{desired} ({n})"))
            .find(|name| !taken(name))
            .expect("a free number exists")
    }

    /// The tab of `instance`, if it has one.
    pub fn find_remote(&self, instance: &InstanceId) -> Option<usize> {
        self.tabs
            .iter()
            .position(|tab| tab.kind == TabKind::Remote(instance.clone()))
    }

    /// Goes to the tab at `index`, from 0, as Ctrl+digit would. `None` beyond the tabs.
    pub fn show(&mut self, index: usize, focus: Option<F>) -> Option<Switched<F>> {
        (index < self.tabs.len()).then(|| self.switch(index, focus))
    }

    /// Ctrl+Tab: the next tab, the first after the last. `focus` is where the focus is now.
    pub fn next(&mut self, focus: Option<F>) -> Switched<F> {
        let to = (self.current + 1) % self.tabs.len();
        self.switch(to, focus)
    }

    /// Ctrl+Shift+Tab: the previous tab, the last before the first.
    pub fn previous(&mut self, focus: Option<F>) -> Switched<F> {
        let to = (self.current + self.tabs.len() - 1) % self.tabs.len();
        self.switch(to, focus)
    }

    /// Ctrl+`number`: the tab at that place, from 1. A number beyond the tabs changes nothing.
    pub fn go_to(&mut self, number: usize, focus: Option<F>) -> Result<Switched<F>, TabError> {
        let to = self.index_of(number)?;
        Ok(self.switch(to, focus))
    }

    /// The index of the tab at place `number`, from 1.
    fn index_of(&self, number: usize) -> Result<usize, TabError> {
        number
            .checked_sub(1)
            .filter(|&i| i < self.tabs.len())
            .ok_or(TabError::NoSuchTab(number))
    }

    /// Why the tab command `id` cannot act on these tabs now; `None` for one that can, and for
    /// any other command.
    pub fn refusal(&self, id: CommandId) -> Option<TabError> {
        match id {
            CommandId::GoToTab(number) => self.index_of(usize::from(number)).err(),
            CommandId::CloseTab => (self.current == 0).then_some(TabError::LocalTab),
            _ => None,
        }
    }

    /// Ctrl+F4: closes the current tab, refused on the local tab. The focus goes to the next tab,
    /// otherwise the previous one, as after a deletion.
    pub fn close_current(&mut self) -> Result<Closed<F>, TabError> {
        if let Some(error) = self.refusal(CommandId::CloseTab) {
            return Err(error);
        }
        self.close(self.current)
    }

    /// The tab of an instance that disappeared closes, as [`Tabs::close`] closes it. `None` when
    /// the instance has no tab.
    pub fn close_instance(&mut self, instance: &InstanceId) -> Option<Closed<F>> {
        let index = self.find_remote(instance)?;
        self.close(index).ok()
    }

    /// Closes the tab at `index`, refused on the local tab. Closing another tab than the current
    /// one keeps the current tab and its focus.
    pub fn close(&mut self, index: usize) -> Result<Closed<F>, TabError> {
        if index == 0 {
            return Err(TabError::LocalTab);
        }
        if index >= self.tabs.len() {
            return Err(TabError::NoSuchTab(index + 1));
        }
        let was_current = index == self.current;
        let mut tab = self.tabs.remove(index);
        if was_current {
            let clipboard = tab.session.take_clipboard();
            let to = index.min(self.tabs.len() - 1);
            self.tabs[to].session.set_clipboard(clipboard);
        }
        let switched = if was_current {
            self.current = index.min(self.tabs.len() - 1);
            Switched {
                from: index,
                to: self.current,
                focus: self.current().focus.clone(),
            }
        } else {
            if index < self.current {
                self.current -= 1;
            }
            Switched {
                from: self.current,
                to: self.current,
                focus: None,
            }
        };
        Ok(Closed {
            tab,
            switched,
            was_current,
        })
    }

    fn switch(&mut self, to: usize, focus: Option<F>) -> Switched<F> {
        let from = self.current;
        if to == from {
            return Switched {
                from,
                to,
                focus: None,
            };
        }
        self.tabs[from].focus = focus;
        let clipboard = self.tabs[from].session.take_clipboard();
        self.tabs[to].session.set_clipboard(clipboard);
        self.current = to;
        Switched {
            from,
            to,
            focus: self.tabs[to].focus.clone(),
        }
    }
}

/// The local tab's name: "Local" before the project is saved or opened, then the project's file
/// name without its extension followed by "(local)", which tells it from a track of the same name.
pub fn project_name(path: Option<&Path>) -> String {
    path.and_then(Path::file_stem)
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|stem| !stem.is_empty())
        .map_or_else(|| t("Local"), |stem| fill(&t("{0} (local)"), &[&stem]))
}

/// The main window's title: the name of the tab in front, then the application's, as Windows
/// titles a window after its document.
pub fn window_title(tab: &str) -> String {
    format!("{tab} - Namplivi")
}

/// A remote tab's name: the host's name for the track, with the host's own name if it gives it;
/// "Instance <number>" when it names no track.
pub fn remote_name(track: Option<&str>, host: Option<&str>, number: usize) -> String {
    match (track, host) {
        (Some(track), Some(host)) => fill(&t("{0} ({1})"), &[track, host]),
        (Some(track), None) => track.to_string(),
        (None, _) => fill(&t("Instance {0}"), &[&number.to_string()]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::{Chain, Node};
    use crate::state_package::InputMode;
    use crate::text::with_locale;

    /// Where the focus was, as a window would say it.
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Focus {
        Chain,
        Setting(&'static str),
    }

    fn instance(id: &str) -> InstanceId {
        InstanceId(id.to_string())
    }

    /// The local tab "Song" and two remote tabs, "Rhythm" and "Lead", the local one current.
    fn three_tabs() -> Tabs<Focus> {
        let mut tabs = Tabs::new("Song", Session::new(Chain::empty()));
        tabs.open_remote(instance("a"), "Rhythm", Session::new(Chain::empty()));
        tabs.open_remote(instance("b"), "Lead", Session::new(Chain::empty()));
        tabs
    }

    fn names(tabs: &Tabs<Focus>) -> Vec<&str> {
        tabs.tabs().map(Tab::name).collect()
    }

    #[test]
    fn the_window_opens_on_the_local_tab_alone() {
        let tabs: Tabs<Focus> = Tabs::new("Song", Session::new(Chain::empty()));
        assert_eq!(names(&tabs), ["Song"]);
        assert_eq!(tabs.current_index(), 0);
        assert_eq!(tabs.current().kind(), &TabKind::Local);
    }

    #[test]
    fn a_remote_tab_opens_after_the_others_without_being_gone_to() {
        let tabs = three_tabs();
        assert_eq!(names(&tabs), ["Song", "Rhythm", "Lead"]);
        assert_eq!(tabs.current_index(), 0);
        assert_eq!(
            tabs.get(2).map(Tab::kind),
            Some(&TabKind::Remote(instance("b")))
        );
    }

    #[test]
    fn next_and_previous_go_round_the_tabs() {
        let mut tabs = three_tabs();
        let order: Vec<usize> = (0..4).map(|_| tabs.next(None).to).collect();
        assert_eq!(order, [1, 2, 0, 1]);
        let order: Vec<usize> = (0..3).map(|_| tabs.previous(None).to).collect();
        assert_eq!(order, [0, 2, 1]);
    }

    #[test]
    fn next_with_the_local_tab_alone_stays_on_it_and_moves_no_focus() {
        let mut tabs = Tabs::new("Song", Session::new(Chain::empty()));
        let switched = tabs.next(Some(Focus::Setting("gain")));
        assert_eq!(
            switched,
            Switched {
                from: 0,
                to: 0,
                focus: None
            }
        );
        assert!(!switched.moved());
        assert_eq!(tabs.previous(Some(Focus::Chain)).to, 0);
    }

    #[test]
    fn ctrl_digit_goes_to_its_tab_and_beyond_the_tabs_changes_nothing() {
        let mut tabs = three_tabs();
        assert_eq!(tabs.go_to(3, None).map(|s| s.to), Ok(2));
        assert_eq!(tabs.go_to(4, None), Err(TabError::NoSuchTab(4)));
        assert_eq!(tabs.go_to(9, None), Err(TabError::NoSuchTab(9)));
        assert_eq!(tabs.current_index(), 2);
        assert_eq!(tabs.go_to(1, None).map(|s| s.to), Ok(0));
    }

    #[test]
    fn coming_back_to_a_tab_gives_the_focus_left_there() {
        let mut tabs = three_tabs();
        // First visit of "Rhythm": no focus of its own yet.
        assert_eq!(tabs.next(Some(Focus::Setting("gain"))).focus, None);
        // Back to "Song": the setting it was left on.
        let back = tabs.go_to(1, Some(Focus::Chain)).unwrap();
        assert_eq!(back.focus, Some(Focus::Setting("gain")));
        // And "Rhythm" kept its own.
        assert_eq!(tabs.next(None).focus, Some(Focus::Chain));
    }

    #[test]
    fn each_tab_has_its_own_chain_history_and_selection() {
        let mut tabs = three_tabs();
        tabs.current_mut().session_mut().add("Amp").unwrap();
        tabs.next(None);
        tabs.current_mut().session_mut().add("Drive").unwrap();
        tabs.current_mut().session_mut().add("Reverb").unwrap();
        let rhythm = tabs.current().session();
        assert_eq!(rhythm.selected().map(|n| n.name.as_str()), Some("Reverb"));

        // Undo in "Rhythm" takes back its last block only.
        assert!(tabs.current_mut().session_mut().undo());
        tabs.previous(None);
        let song = tabs.current_mut().session_mut();
        assert_eq!(song.chain().roots().len(), 1);
        assert_eq!(song.selected().map(|n| n.name.as_str()), Some("Amp"));
        assert!(song.undo());
        assert!(!song.undo(), "Song's history holds its own block only");
        tabs.next(None);
        assert_eq!(tabs.current().session().chain().roots().len(), 1);
        tabs.next(None);
        assert!(
            !tabs
                .current()
                .session()
                .available(crate::commands::CommandId::Undo)
        );
    }

    #[test]
    fn the_local_tab_does_not_close() {
        let mut tabs = three_tabs();
        assert_eq!(tabs.close_current().err(), Some(TabError::LocalTab));
        assert_eq!(tabs.close(0).err(), Some(TabError::LocalTab));
        assert_eq!(names(&tabs), ["Song", "Rhythm", "Lead"]);
        assert_eq!(tabs.current_index(), 0);
    }

    #[test]
    fn closing_a_tab_goes_to_the_next_otherwise_the_previous_with_its_focus() {
        let mut tabs = three_tabs();
        tabs.next(Some(Focus::Setting("gain")));
        tabs.next(None);
        tabs.go_to(2, Some(Focus::Chain)).unwrap();
        // "Rhythm" closes: "Lead", next, takes its place, with the focus left there.
        let closed = tabs.close_current().unwrap();
        assert_eq!(closed.tab.name(), "Rhythm");
        assert!(closed.was_current, "another tab is shown in the same place");
        assert_eq!(
            closed.switched,
            Switched {
                from: 1,
                to: 1,
                focus: Some(Focus::Chain)
            }
        );
        assert_eq!(names(&tabs), ["Song", "Lead"]);
        // "Lead", the last, closes: "Song", previous, with its own focus.
        let closed = tabs.close_current().unwrap();
        assert_eq!(closed.switched.to, 0);
        assert_eq!(closed.switched.focus, Some(Focus::Setting("gain")));
        assert_eq!(names(&tabs), ["Song"]);
    }

    #[test]
    fn closing_another_tab_keeps_the_current_one() {
        let mut tabs = three_tabs();
        tabs.go_to(3, None).unwrap();
        let closed = tabs.close(1).unwrap();
        assert_eq!(closed.tab.name(), "Rhythm");
        assert!(!closed.switched.moved());
        assert!(!closed.was_current);
        assert_eq!(tabs.current().name(), "Lead");
        assert_eq!(tabs.current_index(), 1);
    }

    // Windows paths and the Windows installer: Windows only.
    #[cfg(windows)]
    #[test]
    fn the_local_tab_is_named_local_with_the_project_s_name_before_it() {
        let (english, untitled) = with_locale("en", || {
            (
                project_name(Some(Path::new(r"C:\songs\Clean tone.namplivi"))),
                project_name(None),
            )
        });
        assert_eq!(english, "Clean tone (local)");
        assert_eq!(untitled, "Local");
        let (local, named) = with_locale("fr", || {
            (
                project_name(None),
                project_name(Some(Path::new(r"C:\songs\test1.namplivi"))),
            )
        });
        assert_eq!(local, "Local");
        assert_eq!(named, "test1 (local)");
        let mut tabs: Tabs<Focus> = Tabs::new(&local, Session::new(Chain::empty()));
        tabs.rename(0, &named);
        assert_eq!(names(&tabs), ["test1 (local)"]);
    }

    #[test]
    fn the_window_s_title_is_the_tab_s_name_then_the_application_s() {
        assert_eq!(window_title("test1 (local)"), "test1 (local) - Namplivi");
        assert_eq!(
            window_title("Guitare rythmique"),
            "Guitare rythmique - Namplivi"
        );
    }

    /// An empty folder of the test's own.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("namplivi-tabs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn roots(tab: &Tab<Focus>) -> Vec<String> {
        tab.session()
            .chain()
            .roots()
            .iter()
            .map(|n| n.name.clone())
            .collect()
    }

    #[test]
    fn ctrl_s_in_a_remote_tab_asks_where_the_first_time_then_rewrites_the_same_file() {
        let dir = scratch("copy");
        let mut tabs = three_tabs();
        tabs.next(None);
        let tab = tabs.current_mut();
        tab.session_mut().add("Amp").unwrap();
        assert_eq!(tab.copy_target(false), CopyTarget::Ask { proposed: None });

        let path = dir.join("Rhythm.namplivi");
        tab.save_copy(&path).unwrap();
        let written = project::load(&path).unwrap();
        assert_eq!(&written.chain, tab.session().chain(), "a copy of the chain");

        // Then no question: the same file, rewritten with the chain as it is now.
        tab.session_mut().add("Cab").unwrap();
        assert_eq!(tab.copy_target(false), CopyTarget::Write(path.clone()));
        tab.save_copy(&path).unwrap();
        assert_eq!(&project::load(&path).unwrap().chain, tab.session().chain());
        // Save as asks again, offering that file.
        assert_eq!(
            tab.copy_target(true),
            CopyTarget::Ask {
                proposed: Some(path.clone())
            }
        );
        // The local tab and the other remote tab write nothing of their own yet.
        assert_eq!(
            tabs.local().copy_target(false),
            CopyTarget::Ask { proposed: None }
        );
        assert_eq!(
            tabs.get(2).unwrap().copy_target(false),
            CopyTarget::Ask { proposed: None }
        );
    }

    #[test]
    fn opening_a_project_in_a_remote_tab_replaces_its_chain_in_one_undo_step() {
        let dir = scratch("open");
        let mut tabs = three_tabs();
        tabs.local_mut().session_mut().add("Clean").unwrap();
        let path = dir.join("Clean.namplivi");
        tabs.local_mut().save_copy(&path).unwrap();
        tabs.next(None);
        let tab = tabs.current_mut();
        tab.session_mut().add("Drive").unwrap();
        tab.session_mut().add("Fuzz").unwrap();

        tab.open_copy(&path).unwrap();
        assert_eq!(roots(tab), ["Clean"]);
        assert_eq!(
            with_locale("fr", remote_opened_text),
            "Chaîne ouverte dans l’instance."
        );
        assert_eq!(
            tab.session().selected().map(|n| n.name.as_str()),
            Some("Clean")
        );
        // The file opened is the one the next Ctrl+S proposes.
        assert_eq!(
            tab.copy_target(false),
            CopyTarget::Ask {
                proposed: Some(path.clone())
            }
        );

        // One undo gives back the instance's chain and its selection; one more takes back "Fuzz".
        assert!(tab.session_mut().undo());
        assert_eq!(roots(tab), ["Drive", "Fuzz"]);
        assert_eq!(
            tab.session().selected().map(|n| n.name.as_str()),
            Some("Fuzz")
        );
        assert!(tab.session_mut().redo());
        assert_eq!(roots(tab), ["Clean"]);
    }

    #[test]
    fn a_damaged_file_is_refused_and_the_remote_chain_stays_intact() {
        let dir = scratch("damaged");
        let damaged = dir.join("damaged.namplivi");
        std::fs::write(&damaged, b"{\"version\": 5, \"board\": ").unwrap();
        let mut tabs = three_tabs();
        tabs.next(None);
        let tab = tabs.current_mut();
        tab.session_mut().add("Drive").unwrap();
        let before = tab.session().chain().clone();

        assert!(matches!(
            tab.open_copy(&damaged),
            Err(ProjectError::Damaged(_))
        ));
        assert_eq!(tab.session().chain(), &before);
        assert!(tab.session_mut().undo(), "the history holds \"Drive\" only");
        assert!(tab.session().chain().roots().is_empty());
        assert!(!tab.session_mut().undo());
        assert_eq!(tab.copy_target(false), CopyTarget::Ask { proposed: None });
    }

    #[test]
    fn f4_and_f5_are_refused_in_a_remote_tab_as_the_daw_holds_the_sound() {
        let refused = [CommandId::AudioSettings, CommandId::AudioToggle];
        with_locale("fr", || {
            for id in refused {
                assert_eq!(
                    remote_refusal(id).as_deref(),
                    Some(
                        "Le DAW tient le son de cette instance : le démarrage, l’arrêt et les périphériques audio se règlent dans le DAW."
                    ),
                    "{id:?}"
                );
            }
        });
        for id in [
            CommandId::EmergencyMute,
            CommandId::SaveProject,
            CommandId::Undo,
        ] {
            assert_eq!(remote_refusal(id), None, "{id:?}");
        }
    }

    #[test]
    fn a_remote_tab_holds_nothing_that_closing_protects() {
        let mut tabs = three_tabs();
        let document = project::Document::default();
        let local = |tabs: &Tabs<Focus>| Project {
            chain: tabs.local().session().chain().clone(),
        };
        tabs.next(None);
        tabs.current_mut().session_mut().add("Drive").unwrap();
        assert!(
            !document.is_modified(&local(&tabs)),
            "the chain lives in the plugin"
        );
        // Closing the remote tab asks nothing either: it simply goes.
        assert!(tabs.close_current().is_ok());
        tabs.local_mut().session_mut().add("Amp").unwrap();
        assert!(document.is_modified(&local(&tabs)));
    }

    #[test]
    fn the_tab_of_an_instance_that_disappears_closes_and_is_said_by_name() {
        let mut tabs = three_tabs();
        tabs.next(Some(Focus::Setting("gain")));
        // "Lead" disappears while "Rhythm" is in front: "Rhythm" stays, with its focus.
        let closed = tabs.close_instance(&instance("b")).unwrap();
        assert_eq!(closed.tab.name(), "Lead");
        assert!(!closed.switched.moved());
        assert_eq!(names(&tabs), ["Song", "Rhythm"]);
        assert_eq!(tabs.current().name(), "Rhythm");
        // "Rhythm" disappears in front: the focus goes back to "Song" where it was left.
        let closed = tabs.close_instance(&instance("a")).unwrap();
        assert_eq!(closed.switched.to, 0);
        assert_eq!(closed.switched.focus, Some(Focus::Setting("gain")));
        assert_eq!(names(&tabs), ["Song"]);
        // An instance without a tab, its tab already closed by Ctrl+F4, closes nothing.
        assert!(tabs.close_instance(&instance("a")).is_none());
        let said = with_locale("fr", || instance_closed_text("Guitare solo (REAPER)"));
        assert_eq!(said, "Instance fermée : Guitare solo (REAPER).");
    }

    #[test]
    fn a_remote_tab_is_named_after_its_track_and_two_tracks_of_one_name_get_a_number() {
        with_locale("en", || {
            let mut tabs: Tabs<Focus> = Tabs::new("Song", Session::new(Chain::empty()));
            let first = tabs.remote_tab_name(Some("Lead"), Some("REAPER"), None);
            assert_eq!(first, "Lead (REAPER)");
            tabs.open_remote(instance("a"), &first, Session::new(Chain::empty()));
            let second = tabs.remote_tab_name(Some("lead"), Some("REAPER"), None);
            assert_eq!(second, "lead (REAPER) (2)");
            tabs.open_remote(instance("b"), &second, Session::new(Chain::empty()));
            assert_eq!(
                tabs.remote_tab_name(Some("Lead"), Some("REAPER"), None),
                "Lead (REAPER) (3)"
            );
            // A tab renamed keeps its own name free for itself.
            assert_eq!(
                tabs.remote_tab_name(Some("Lead"), Some("REAPER"), Some(2)),
                "Lead (REAPER) (2)"
            );
            assert_eq!(tabs.remote_tab_name(Some("Rhythm"), None, None), "Rhythm");
        });
    }

    #[test]
    fn an_unnamed_instance_takes_the_first_free_instance_number() {
        with_locale("en", || {
            let mut tabs: Tabs<Focus> = Tabs::new("Song", Session::new(Chain::empty()));
            let names: Vec<String> = ["a", "b", "c"]
                .iter()
                .map(|id| {
                    let name = tabs.remote_tab_name(None, Some("REAPER"), None);
                    tabs.open_remote(instance(id), &name, Session::new(Chain::empty()));
                    name
                })
                .collect();
            assert_eq!(names, ["Instance 1", "Instance 2", "Instance 3"]);
            tabs.close(1).unwrap();
            assert_eq!(tabs.remote_tab_name(None, None, None), "Instance 1");
            tabs.close(1).unwrap();
            // "Instance 3" is still open: the next takes 1, never a second 3.
            assert_eq!(tabs.remote_tab_name(None, None, None), "Instance 1");
            let name = tabs.remote_tab_name(None, None, None);
            tabs.open_remote(instance("d"), &name, Session::new(Chain::empty()));
            assert_eq!(tabs.remote_tab_name(None, None, None), "Instance 2");
        });
    }

    #[test]
    fn an_instance_that_has_a_tab_opens_no_second_one() {
        let mut tabs = three_tabs();
        let again = tabs.open_remote(instance("a"), "Rhythm again", Session::new(Chain::empty()));
        assert_eq!(again, 1);
        assert_eq!(names(&tabs), ["Song", "Rhythm", "Lead"]);
        assert_eq!(tabs.find_remote(&instance("b")), Some(2));
    }

    #[test]
    fn a_copy_of_an_instance_linked_now_gets_a_fresh_identifier_and_a_tab_of_its_own() {
        let mut tabs = three_tabs();
        let linked = tabs.link(
            instance("a"),
            true,
            "Rhythm (2)",
            Session::new(Chain::empty()),
        );
        assert!(linked.opened);
        assert_eq!(linked.index, 3);
        assert_ne!(linked.instance, instance("a"));
        assert_eq!(names(&tabs), ["Song", "Rhythm", "Lead", "Rhythm (2)"]);
        assert_eq!(tabs.find_remote(&instance("a")), Some(1));
        assert_eq!(tabs.find_remote(&linked.instance), Some(3));
        let other = tabs.link(
            instance("a"),
            true,
            "Rhythm (3)",
            Session::new(Chain::empty()),
        );
        assert_ne!(
            other.instance, linked.instance,
            "each copy its own identifier"
        );
        assert_eq!(tabs.current_index(), 0, "the tab in front stays");
    }

    #[test]
    fn an_instance_linking_again_takes_the_chain_its_host_restored_mode_included() {
        let mut tabs = three_tabs();
        tabs.show(1, None);
        tabs.current_mut().session_mut().add("Old amp").unwrap();
        assert!(tabs.current_mut().session_mut().copy());
        let restored = Chain::new(vec![Node::block("Restored amp")]).unwrap();
        let linked = tabs.link(
            instance("a"),
            false,
            "ignored",
            Session::new(restored).with_input_mode(InputMode::DualMono),
        );
        assert_eq!(
            linked,
            Linked {
                index: 1,
                instance: instance("a"),
                opened: false
            }
        );
        assert_eq!(
            names(&tabs),
            ["Song", "Rhythm", "Lead"],
            "its tab keeps its name"
        );
        let session = tabs.current_mut().session_mut();
        let roots: Vec<&str> = session
            .chain()
            .roots()
            .iter()
            .map(|n| n.name.as_str())
            .collect();
        assert_eq!(roots, ["Restored amp"]);
        assert_eq!(session.input_mode(), InputMode::DualMono);
        assert!(!session.undo(), "no undo brings the old chain back");
        assert!(session.paste(), "the clipboard stays with the tab in front");
    }

    #[test]
    fn a_block_copied_in_one_tab_pastes_in_another() {
        let mut tabs = three_tabs();
        tabs.current_mut().session_mut().add("Amp").unwrap();
        assert!(tabs.current_mut().session_mut().copy());
        // Local to remote.
        tabs.next(None);
        assert!(tabs.current_mut().session_mut().paste());
        let rhythm: Vec<String> = tabs
            .current()
            .session()
            .chain()
            .roots()
            .iter()
            .map(|n| n.name.clone())
            .collect();
        assert_eq!(rhythm, ["Amp"]);
        // Remote to remote, through Ctrl+digit, and the tab closed meanwhile keeps nothing back.
        tabs.current_mut().session_mut().add("Drive").unwrap();
        assert!(tabs.current_mut().session_mut().copy());
        tabs.close_current().unwrap();
        assert_eq!(tabs.current().name(), "Lead");
        assert!(tabs.current_mut().session_mut().paste());
        tabs.go_to(1, None).unwrap();
        assert!(tabs.current_mut().session_mut().paste());
        let song: Vec<String> = tabs
            .current()
            .session()
            .chain()
            .roots()
            .iter()
            .map(|n| n.name.clone())
            .collect();
        assert_eq!(song, ["Amp", "Drive"]);
        tabs.go_to(2, None).unwrap();
        let lead = tabs.current().session().chain().roots();
        assert_eq!(
            lead.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(),
            ["Drive"]
        );
    }

    #[test]
    fn the_refusals_are_said_in_the_interface_language() {
        with_locale("fr", || {
            assert_eq!(TabError::NoSuchTab(4).text(), "Il n’y a pas d’onglet 4.");
            assert_eq!(TabError::LocalTab.text(), "L’onglet local ne se ferme pas.");
        });
    }
}
