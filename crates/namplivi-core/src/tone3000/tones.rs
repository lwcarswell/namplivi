//! The lists of tones of TONE3000: which list, type and architecture the user chose, the request
//! that follows, the tones of each page as the service gives them, and what a row and a tone's
//! sheet say of a tone.
//!
//! The service does not filter every list by every parameter (`/tones/trending` ignores
//! `architecture`, and the lists other than the search take a single category of gear): each page
//! is filtered again here, by the same choices, so that a list never shows a tone of another type,
//! of a category not checked, or without a model of the chosen architecture.

use serde_json::Value;

use super::Error;
use crate::settings::Settings;
use crate::text::{fill, t};

/// How many tones a page of a paged list asks for. The free tier allows 100 requests a minute, and
/// a page is asked for only when the user reaches the end of the list.
pub const PAGE_SIZE: u32 = 25;

/// Defines a choice of the dialog: the setting that remembers it, if any, then its values in the
/// order the dialog offers them, the one marked `#[default]` being the default, each with its word.
macro_rules! choice {
    ($name:ident, $($setting:literal,)? [$($(#[$attr:meta])* $value:ident => $key:literal),+ $(,)?]) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum $name {
            $($(#[$attr])* $value),+
        }

        impl $name {
            pub const ALL: &[$name] = &[$($name::$value),+];
            $(
                /// The setting that remembers it.
                const SETTING: &str = $setting;
            )?

            pub fn key(self) -> &'static str {
                match self {
                    $($name::$value => $key),+
                }
            }

            pub fn from_key(key: &str) -> Option<$name> {
                $name::ALL.iter().copied().find(|v| v.key() == key)
            }

            /// Its place in [`Self::ALL`], as the dialog's drop-down list holds it.
            pub fn index(self) -> usize {
                $name::ALL.iter().position(|v| *v == self).unwrap_or(0)
            }
        }
    };
}

// Kept while the application runs, never in the settings: each launch starts on the search.
choice!(List, [
    #[default]
    Search => "search",
    Favorited => "favorited",
    Trending => "trending",
    Latest => "latest",
    Downloaded => "downloaded",
]);

choice!(Kind, "tone3000_kind", [#[default] Nam => "nam", Ir => "ir", All => "all"]);

choice!(Architecture, "tone3000_architecture", [
    #[default]
    A2 => "2",
    A1 => "1",
    Custom => "custom",
]);

// The settings word is the `sort` the service takes.
choice!(Sort, "tone3000_sort", [
    #[default]
    BestMatch => "best-match",
    Trending => "trending",
    Newest => "newest",
    Downloads => "downloads-all-time",
]);

impl List {
    pub fn label(self) -> String {
        match self {
            // TRANSLATORS: A list of TONE3000: the tones found by the text typed.
            List::Search => t("Search"),
            List::Favorited => t("Favorites"),
            List::Trending => t("Trending"),
            // TRANSLATORS: A list of TONE3000: the tones published last.
            List::Latest => t("New"),
            List::Downloaded => t("My downloads on TONE3000"),
        }
    }

    fn endpoint(self) -> &'static str {
        match self {
            List::Search => "/tones/search",
            List::Favorited => "/tones/favorited",
            List::Trending => "/tones/trending",
            List::Latest => "/tones/latest",
            List::Downloaded => "/tones/downloaded",
        }
    }

    /// Whether the service filters this list by text (`query`).
    pub fn filters_text(self) -> bool {
        matches!(self, List::Search | List::Favorited | List::Downloaded)
    }

    /// Whether the list is sorted as the user chooses (`sort`).
    pub fn sorts(self) -> bool {
        self == List::Search
    }

    /// Whether the list comes in pages; trending and new tones are a single page of ten.
    fn paged(self) -> bool {
        matches!(self, List::Search | List::Favorited | List::Downloaded)
    }
}

impl Kind {
    pub fn label(self) -> String {
        match self {
            Kind::Nam => t("NAM models"),
            Kind::Ir => t("Impulse responses"),
            // TRANSLATORS: A type of tone to list: every type.
            Kind::All => t("All"),
        }
    }

    /// The `format` the service filters by.
    fn format(self) -> Option<&'static str> {
        match self {
            Kind::Nam => Some("nam"),
            Kind::Ir => Some("ir"),
            Kind::All => None,
        }
    }
}

impl Architecture {
    pub fn label(self) -> String {
        match self {
            Architecture::A2 => t("A2"),
            Architecture::A1 => t("A1"),
            // TRANSLATORS: An architecture of NAM models: one of their creator's own.
            Architecture::Custom => t("Custom"),
        }
    }
}

impl Sort {
    pub fn label(self) -> String {
        match self {
            // TRANSLATORS: An order of the search's results: the closest to the text first.
            Sort::BestMatch => t("Relevance"),
            // TRANSLATORS: An order of the search's results: the tones in vogue first.
            Sort::Trending => t("Trending first"),
            Sort::Newest => t("Newest"),
            Sort::Downloads => t("Most downloaded"),
        }
    }
}

/// The category of gear a tone captures, as the service names it in a tone's `gear`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gear {
    AmpCab,
    Amp,
    Cab,
    Pedal,
    Outboard,
    Space,
    Experimental,
}

impl Gear {
    pub const ALL: &[Gear] = &[
        Gear::AmpCab,
        Gear::Amp,
        Gear::Cab,
        Gear::Pedal,
        Gear::Outboard,
        Gear::Space,
        Gear::Experimental,
    ];

    /// The service's word.
    pub fn key(self) -> &'static str {
        match self {
            Gear::AmpCab => "amp-cab",
            Gear::Amp => "amp",
            Gear::Cab => "cab",
            Gear::Pedal => "pedal",
            Gear::Outboard => "outboard",
            Gear::Space => "space",
            Gear::Experimental => "experimental",
        }
    }

    pub fn from_key(key: &str) -> Option<Gear> {
        Gear::ALL.iter().copied().find(|g| g.key() == key)
    }

    pub fn label(self) -> String {
        match self {
            // TRANSLATORS: A category of gear on TONE3000: an amplifier captured with its cabinet.
            Gear::AmpCab => t("Amp and cabinet"),
            // TRANSLATORS: A category of gear on TONE3000: an amplifier captured without a cabinet.
            Gear::Amp => t("Amp head"),
            // TRANSLATORS: A category of gear on TONE3000: a speaker cabinet.
            Gear::Cab => t("Cabinet"),
            // TRANSLATORS: A category of gear on TONE3000: an effect pedal.
            Gear::Pedal => t("Pedal"),
            // TRANSLATORS: A category of gear on TONE3000: rack or studio equipment, such as a
            // compressor or a preamplifier.
            Gear::Outboard => t("Outboard"),
            // TRANSLATORS: A category of gear on TONE3000: a room or another acoustic space.
            // Not "Space": that string names the Space key, and one string has one translation.
            Gear::Space => t("Acoustic space"),
            // TRANSLATORS: A category of gear on TONE3000: whatever fits no other category.
            Gear::Experimental => t("Experimental"),
        }
    }
}

/// The categories of gear checked in the dialog; none checked lets every category through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gears(u8);

impl Gears {
    const SETTING: &str = "tone3000_gears";

    pub fn of(gears: &[Gear]) -> Gears {
        let mut set = Gears::default();
        for gear in gears {
            set.0 |= Gears::bit(*gear);
        }
        set
    }

    fn bit(gear: Gear) -> u8 {
        1 << Gear::ALL.iter().position(|g| *g == gear).unwrap_or(0)
    }

    pub fn contains(self, gear: Gear) -> bool {
        self.0 & Gears::bit(gear) != 0
    }

    /// Checks `gear` if it is not, unchecks it if it is.
    pub fn toggle(&mut self, gear: Gear) {
        self.0 ^= Gears::bit(gear);
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The gears checked, in the order of [`Gear::ALL`].
    pub fn iter(self) -> impl Iterator<Item = Gear> {
        Gear::ALL.iter().copied().filter(move |g| self.contains(*g))
    }

    /// The single gear checked, if exactly one is.
    fn single(self) -> Option<Gear> {
        let mut gears = self.iter();
        match (gears.next(), gears.next()) {
            (Some(gear), None) => Some(gear),
            _ => None,
        }
    }

    /// Whether a tone of the category `given` belongs here. A tone whose category the service
    /// does not give is kept: it is never hidden on an assumption.
    fn admits(self, given: Option<&str>) -> bool {
        match given {
            Some(given) if !self.is_empty() => self.iter().any(|g| g.key() == given),
            _ => true,
        }
    }

    fn from_setting(text: &str) -> Gears {
        let found: Vec<Gear> = text.split(',').filter_map(Gear::from_key).collect();
        Gears::of(&found)
    }

    fn to_setting(self) -> String {
        self.iter().map(Gear::key).collect::<Vec<_>>().join(",")
    }
}

/// The choices of the dialog that are remembered from one opening to the next: the list while
/// the application runs, the others from one launch to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    pub list: List,
    pub kind: Kind,
    pub architecture: Architecture,
    /// Of the search alone.
    pub sort: Sort,
    pub gears: Gears,
}

impl Choices {
    /// As remembered, on the search; a choice missing, or of a later version, is its default. A
    /// list an earlier version remembered is not read.
    pub fn from_settings(settings: &Settings) -> Choices {
        let read = |key: &str| settings.value(key).unwrap_or_default().to_string();
        Choices {
            list: List::default(),
            kind: Kind::from_key(&read(Kind::SETTING)).unwrap_or_default(),
            architecture: Architecture::from_key(&read(Architecture::SETTING)).unwrap_or_default(),
            sort: Sort::from_key(&read(Sort::SETTING)).unwrap_or_default(),
            gears: Gears::from_setting(&read(Gears::SETTING)),
        }
    }

    pub fn write_to(&self, settings: &mut Settings) {
        settings.set_value(Kind::SETTING, self.kind.key());
        settings.set_value(Architecture::SETTING, self.architecture.key());
        settings.set_value(Sort::SETTING, self.sort.key());
        settings.set_value(Gears::SETTING, &self.gears.to_setting());
    }

    /// The place of `field`'s value among its values.
    pub fn index(&self, field: Field) -> usize {
        match field {
            Field::List => self.list.index(),
            Field::Kind => self.kind.index(),
            Field::Architecture => self.architecture.index(),
            Field::Sort => self.sort.index(),
        }
    }

    /// The values of `field`, in the order the dialog offers them.
    pub fn labels(field: Field) -> Vec<String> {
        match field {
            Field::List => List::ALL.iter().map(|v| v.label()).collect(),
            Field::Kind => Kind::ALL.iter().map(|v| v.label()).collect(),
            Field::Architecture => Architecture::ALL.iter().map(|v| v.label()).collect(),
            Field::Sort => Sort::ALL.iter().map(|v| v.label()).collect(),
        }
    }

    /// Chooses the value at `index` of `field`: whether the choices changed, and so whether the
    /// list is to be asked for again. The value in force, or a place past the values, changes
    /// nothing.
    pub fn choose(&mut self, field: Field, index: usize) -> bool {
        fn set<T: Copy + PartialEq>(slot: &mut T, all: &[T], index: usize) -> bool {
            match all.get(index) {
                Some(value) if value != slot => {
                    *slot = *value;
                    true
                }
                _ => false,
            }
        }
        match field {
            Field::List => set(&mut self.list, List::ALL, index),
            Field::Kind => set(&mut self.kind, Kind::ALL, index),
            Field::Architecture => set(&mut self.architecture, Architecture::ALL, index),
            Field::Sort => set(&mut self.sort, Sort::ALL, index),
        }
    }
}

/// One of the choices, as the dialog offers it in a drop-down list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    List,
    Kind,
    Architecture,
    Sort,
}

impl Field {
    pub const ALL: [Field; 4] = [Field::List, Field::Kind, Field::Architecture, Field::Sort];
}

/// What the dialog keeps of the search: the text searched last, remembered from one launch to the
/// next, and, while the application runs, the results received and the tone selected among them.
#[derive(Clone, Debug, Default)]
pub struct SearchMemory {
    text: String,
    results: Option<Listing>,
    selected: Option<u64>,
}

impl SearchMemory {
    const SETTING: &str = "tone3000_search";

    /// The text remembered; results come only from a search of this launch.
    pub fn from_settings(settings: &Settings) -> SearchMemory {
        SearchMemory {
            text: settings
                .value(SearchMemory::SETTING)
                .unwrap_or_default()
                .to_string(),
            ..SearchMemory::default()
        }
    }

    pub fn write_to(&self, settings: &mut Settings) {
        settings.set_value(SearchMemory::SETTING, &self.text);
    }

    /// The text searched last.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// A list asked for with `query`. A search remembers its text, and the results kept stay until
    /// its own arrive; a search without text keeps nothing. Another list changes nothing.
    pub fn asked(&mut self, query: &Query) {
        if query.choices.list != List::Search {
            return;
        }
        self.text = query.filter.trim().to_string();
        if self.text.is_empty() {
            self.results = None;
            self.selected = None;
        }
    }

    /// The list shown, as received so far: kept if it is a search's. Results of another search
    /// replace those kept, and their selection with them.
    pub fn shown(&mut self, listing: &Listing) {
        if listing.query.choices.list != List::Search {
            return;
        }
        if self.results.as_ref().map(|kept| &kept.query) != Some(&listing.query) {
            self.selected = None;
        }
        self.results = Some(listing.clone());
    }

    /// The tone selected among the results kept, by its identifier.
    pub fn select(&mut self, tone: Option<u64>) {
        if self.results.is_some() {
            self.selected = tone;
        }
    }

    /// The tone `id` added to the favorites or removed from them: so its results kept say.
    pub fn set_favorite(&mut self, id: u64, favorite: bool) {
        if let Some(results) = self.results.as_mut() {
            results.set_favorite(id, favorite);
        }
    }

    pub fn results(&self) -> Option<&Listing> {
        self.results.as_ref()
    }

    pub fn selected(&self) -> Option<u64> {
        self.selected
    }

    /// What the dialog does on coming to the list of `choices`, at opening or from another list.
    /// The results kept are shown only for the text searched last and the choices in force: a
    /// type, an architecture or an order changed meanwhile would show tones the drop-down lists
    /// or the checked gears exclude, so that text is searched again with the choices in force.
    pub fn arrival(&self, choices: &Choices) -> Arrival<'_> {
        if choices.list != List::Search {
            return Arrival::Ask;
        }
        match &self.results {
            Some(results) if results.query.filter.trim() == self.text => {
                if results.query.choices == *choices {
                    Arrival::Kept {
                        text: &self.text,
                        results,
                        selected: self.selected,
                    }
                } else {
                    Arrival::Again { text: &self.text }
                }
            }
            _ => Arrival::Waiting { text: &self.text },
        }
    }
}

/// What the dialog does on coming to a list (`SearchMemory::arrival`).
#[derive(Debug)]
pub enum Arrival<'a> {
    /// A list other than the search: asked for.
    Ask,
    /// The search's results kept, shown with nothing asked, the selection on `selected`.
    Kept {
        text: &'a str,
        results: &'a Listing,
        selected: Option<u64>,
    },
    /// The search's results kept are of other choices than those in force: its text, searched
    /// again at once with the choices in force, in one request.
    Again { text: &'a str },
    /// The search's text, waiting for Enter, with nothing asked: TONE3000 limits its rate
    /// strictly.
    Waiting { text: &'a str },
}

/// What a list asks the service for: the choices, and the text the list is filtered by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub choices: Choices,
    /// Sent only to a list the service filters by text.
    pub filter: String,
}

impl Query {
    /// The path of page `page` (counted from 1) under `/api/v1`, with its query.
    pub fn path(&self, page: u32) -> String {
        let Choices {
            list,
            kind,
            architecture,
            sort,
            gears,
        } = self.choices;
        let page = page.to_string();
        let page_size = PAGE_SIZE.to_string();
        let mut pairs: Vec<(&str, &str)> = Vec::new();
        if list.paged() {
            pairs.push(("page", &page));
            pairs.push(("page_size", &page_size));
        }
        if let Some(format) = kind.format() {
            pairs.push(("format", format));
        }
        // An impulse response has no architecture: asking for one could leave them all out.
        if kind != Kind::Ir {
            pairs.push(("architecture", architecture.key()));
        }
        let filter = self.filter.trim();
        if list.filters_text() && !filter.is_empty() {
            pairs.push(("query", filter));
        }
        if list.sorts() {
            pairs.push(("sort", sort.key()));
        }
        // The search takes several categories, joined by `_`; the other lists take a single one,
        // and are filtered here when more are checked.
        let several = gears.iter().map(Gear::key).collect::<Vec<_>>().join("_");
        if list == List::Search {
            if !gears.is_empty() {
                pairs.push(("gears", &several));
            }
        } else if let Some(gear) = gears.single() {
            pairs.push(("gear", gear.key()));
        }
        format!("{}?{}", list.endpoint(), super::form_encode(&pairs))
    }
}

/// A tone as a list gives it. What the service leaves out is `None`, never a value assumed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tone {
    pub id: u64,
    pub title: Option<String>,
    /// The creator's display name, which only verified creators have, otherwise the username.
    pub creator: Option<String>,
    /// `nam`, `ir`, or another format of the service, as it gives it.
    pub format: Option<String>,
    /// The category of gear, as the service gives it: one of [`Gear`] or another word.
    pub gear: Option<String>,
    /// As the service gives it, never rewritten.
    pub license: Option<String>,
    pub a1: Option<u64>,
    pub a2: Option<u64>,
    pub custom: Option<u64>,
    pub irs: Option<u64>,
    /// All the models of the tone, every architecture together.
    pub models: Option<u64>,
    pub downloads: Option<u64>,
    pub favorites: Option<u64>,
    /// ISO 8601, as the service gives it.
    pub published: Option<String>,
    pub description: Option<String>,
    /// Whether the signed-in account has it in its favorites.
    pub favorite: Option<bool>,
}

impl Tone {
    pub fn from_value(value: &Value) -> Result<Tone, Error> {
        let text = super::text_field;
        let number = |name: &str| value.get(name).and_then(Value::as_u64);
        let user = value.get("user").unwrap_or(&Value::Null);
        Ok(Tone {
            id: number("id").ok_or_else(|| super::missing("id"))?,
            title: text(value, "title"),
            creator: text(user, "display_name").or_else(|| text(user, "username")),
            format: text(value, "format"),
            gear: text(value, "gear"),
            license: text(value, "license"),
            a1: number("a1_models_count"),
            a2: number("a2_models_count"),
            custom: number("custom_models_count"),
            irs: number("irs_count"),
            models: number("models_count"),
            downloads: number("downloads_count"),
            favorites: number("favorites_count"),
            published: text(value, "published_at"),
            description: text(value, "description"),
            favorite: value.get("is_favorite").and_then(Value::as_bool),
        })
    }

    /// Whether the tone is in the account's favorites, shown in `list`: the service's word, and
    /// for a tone of the favorites, that list itself when the service says nothing.
    pub fn is_favorite_in(&self, list: List) -> bool {
        self.favorite.unwrap_or(list == List::Favorited)
    }

    /// The category of gear in the interface's language; one the application does not know, as
    /// the service gives it.
    pub fn gear_label(&self) -> Option<String> {
        let given = self.gear.as_deref()?;
        Some(Gear::from_key(given).map_or_else(|| given.to_string(), Gear::label))
    }

    pub(super) fn is(&self, format: &str) -> bool {
        self.format.as_deref() == Some(format)
    }

    /// How many models the tone offers to the user: of the chosen architecture for NAM models,
    /// its impulse responses for those, all its models for another format.
    pub fn count(&self, architecture: Architecture) -> Option<u64> {
        if self.is("ir") {
            return self.irs;
        }
        if !self.is("nam") {
            return self.models;
        }
        match architecture {
            Architecture::A2 => self.a2,
            Architecture::A1 => self.a1,
            Architecture::Custom => self.custom,
        }
    }

    /// Whether the tone belongs to a list of these choices. What the service does not say keeps
    /// the tone: it is never hidden on an assumption.
    fn fits(&self, kind: Kind, architecture: Architecture, gears: Gears) -> bool {
        let format = self.format.as_deref();
        let of_kind = match kind.format() {
            Some(wanted) => format.is_none_or(|f| f == wanted),
            None => true,
        };
        let has_models = !self.is("nam") || self.count(architecture).is_none_or(|n| n > 0);
        of_kind && has_models && gears.admits(self.gear.as_deref())
    }

    /// The list's row: the title, the category of gear when the service gives one, the creator,
    /// and how many models.
    pub fn row(&self, architecture: Architecture) -> String {
        let unknown = t("unknown");
        let title = self.title.clone().unwrap_or_else(|| unknown.clone());
        let creator = self.creator.clone().unwrap_or_else(|| t("creator unknown"));
        let count = match (self.count(architecture), self.is("ir")) {
            (None, _) => t("number of models unknown"),
            (Some(0), false) => t("no models"),
            (Some(1), false) => t("1 model"),
            (Some(n), false) => fill(&t("{0} models"), &[&n.to_string()]),
            (Some(0), true) => t("no impulse responses"),
            (Some(1), true) => t("1 impulse response"),
            (Some(n), true) => fill(&t("{0} impulse responses"), &[&n.to_string()]),
        };
        match self.gear_label() {
            // TRANSLATORS: A row of the list of tones: {0} is its title, {1} its category of
            // gear, {2} its creator, {3} how many models it has.
            Some(gear) => fill(&t("{0}, {1}, {2}, {3}"), &[&title, &gear, &creator, &count]),
            // TRANSLATORS: A row of the list of tones: {0} is its title, {1} its creator, {2} how
            // many models it has.
            None => fill(&t("{0}, {1}, {2}"), &[&title, &creator, &count]),
        }
    }

    /// The tone's sheet, one field per line; the category of gear only when the service gives
    /// one.
    pub fn sheet(&self, architecture: Architecture) -> String {
        let unknown = t("unknown");
        let or_unknown = |v: Option<String>| v.unwrap_or_else(|| unknown.clone());
        let number = |n: Option<u64>| or_unknown(n.map(|n| n.to_string()));
        let kind = self.format.as_deref().map(|f| match f {
            "nam" => t("NAM model"),
            "ir" => t("Impulse response"),
            other => other.to_string(),
        });
        let published = self.published.as_deref().map(short_date);
        let count = number(self.count(architecture));
        // TRANSLATORS: A line of a tone's sheet on TONE3000: {0} is its category of gear.
        let gear = self
            .gear_label()
            .map(|gear| fill(&t("Gear: {0}"), &[&gear]));
        [
            Some(fill(&t("Title: {0}"), &[&or_unknown(self.title.clone())])),
            Some(fill(
                &t("Creator: {0}"),
                &[&or_unknown(self.creator.clone())],
            )),
            Some(fill(&t("Type: {0}"), &[&or_unknown(kind)])),
            gear,
            Some(fill(
                &t("License: {0}"),
                &[&or_unknown(self.license.clone())],
            )),
            Some(match (self.is("ir"), self.count(architecture)) {
                (true, Some(1)) => t("Impulse response: 1"),
                (true, _) => fill(&t("Impulse responses: {0}"), &[&count]),
                (false, _) => fill(&t("Models: {0}"), &[&count]),
            }),
            Some(fill(&t("Downloads: {0}"), &[&number(self.downloads)])),
            Some(fill(&t("Favorites: {0}"), &[&number(self.favorites)])),
            Some(fill(&t("Published: {0}"), &[&or_unknown(published)])),
            Some(fill(
                &t("Description: {0}"),
                &[&or_unknown(self.description.clone())],
            )),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
    }
}

/// A date of the service, `2025-03-15` with or without its time of day, in the short format of
/// the interface's language, without the time. A date it cannot read is given back as it is,
/// never replaced by one assumed.
fn short_date(given: &str) -> String {
    let date = given.split_once('T').map_or(given, |(date, _)| date);
    let parts: Vec<&str> = date.split('-').collect();
    let readable = match parts[..] {
        [year, month, day] => {
            let digits = |part: &str, len: usize| {
                part.len() == len && part.bytes().all(|b| b.is_ascii_digit())
            };
            let within =
                |part: &str, last: u32| part.parse().is_ok_and(|n: u32| (1..=last).contains(&n));
            digits(year, 4)
                && digits(month, 2)
                && digits(day, 2)
                && within(month, 12)
                && within(day, 31)
        }
        _ => false,
    };
    if !readable {
        return given.to_string();
    }
    // TRANSLATORS: A date in the language's short format, without the time: {0} is the year in
    // four digits, {1} the month in two, {2} the day in two. Order them and write the separators
    // of the language.
    fill(&t("{1}/{2}/{0}"), &[parts[0], parts[1], parts[2]])
}

/// One page of a list, its tones filtered by the query's choices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub tones: Vec<Tone>,
    /// How many tones the service sent, before the filter.
    pub received: usize,
    /// Counted from 1.
    pub page: u32,
    pub total_pages: u32,
    /// How many tones the whole list holds, when the service says it.
    pub total: Option<u64>,
}

impl Page {
    /// From the service's answer: a page (`data`, `page`, `total_pages`, `total`), or the bare
    /// array of a list that is not paged.
    pub fn from_answer(value: &Value, query: &Query) -> Result<Page, Error> {
        let (items, page, total_pages, total) = match value {
            Value::Array(items) => (items, 1, 1, None),
            Value::Object(_) => {
                let items = value
                    .get("data")
                    .and_then(Value::as_array)
                    .ok_or_else(|| super::missing("data"))?;
                let number = |name: &str| value.get(name).and_then(Value::as_u64);
                let page = number("page").unwrap_or(1) as u32;
                let total_pages = number("total_pages").unwrap_or(1) as u32;
                (items, page, total_pages, number("total"))
            }
            _ => return Err(Error::Unreadable("neither a page nor a list".into())),
        };
        let Choices {
            kind,
            architecture,
            gears,
            ..
        } = query.choices;
        let tones = items
            .iter()
            .map(Tone::from_value)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|tone| tone.fits(kind, architecture, gears))
            .collect();
        Ok(Page {
            tones,
            received: items.len(),
            page,
            total_pages,
            total,
        })
    }
}

/// A list as read so far: its query and the tones of the pages received, in order.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub query: Query,
    pub tones: Vec<Tone>,
    /// How many tones the service holds up to the end of the last page received.
    received: u64,
    total: Option<u64>,
    /// The last page received; 0 before the first.
    page: u32,
    total_pages: u32,
    /// How many tones were taken out since the last page received: the service's pages moved
    /// back by as many.
    removed: u64,
}

impl Listing {
    pub fn new(query: Query) -> Listing {
        Listing {
            query,
            total_pages: 1,
            ..Listing::default()
        }
    }

    /// A page received: its tones the list does not hold yet, since a page asked for again after
    /// a tone was taken out (`next_page`) repeats some.
    pub fn add(&mut self, page: Page) {
        self.received =
            u64::from(page.page.saturating_sub(1)) * u64::from(PAGE_SIZE) + page.received as u64;
        self.total = page.total;
        self.page = page.page;
        self.total_pages = page.total_pages;
        self.removed = 0;
        for tone in page.tones {
            if !self.tones.iter().any(|held| held.id == tone.id) {
                self.tones.push(tone);
            }
        }
    }

    /// The tone `id` added to the favorites or removed from them, wherever the list holds it.
    pub fn set_favorite(&mut self, id: u64, favorite: bool) {
        for tone in self.tones.iter_mut().filter(|tone| tone.id == id) {
            tone.favorite = Some(favorite);
        }
    }

    /// Takes the tone `id` out of the list: its place, if the list held it. The list's count
    /// loses it.
    pub fn remove(&mut self, id: u64) -> Option<usize> {
        let at = self.tones.iter().position(|tone| tone.id == id)?;
        self.tones.remove(at);
        self.removed += 1;
        Some(at)
    }

    /// The page to ask for next, if the list holds more: the one that holds the first tone not
    /// received, which a tone taken out since brings back onto a page already received.
    pub fn next_page(&self) -> Option<u32> {
        if self.page >= self.total_pages {
            return None;
        }
        let first_unseen =
            (u64::from(self.page) * u64::from(PAGE_SIZE)).saturating_sub(self.removed);
        Some((first_unseen / u64::from(PAGE_SIZE)) as u32 + 1)
    }

    /// How many tones the list holds: those shown, and those of the pages not yet received as
    /// the service counts them.
    pub fn count(&self) -> u64 {
        let shown = self.tones.len() as u64;
        match self.total {
            Some(total) => shown + total.saturating_sub(self.received),
            None => shown,
        }
    }
}

/// What the end of a list's load says.
pub fn count_text(count: u64) -> String {
    match count {
        0 => t("No tones."),
        1 => t("1 tone."),
        n => fill(&t("{0} tones."), &[&n.to_string()]),
    }
}

#[cfg(test)]
mod tests;
