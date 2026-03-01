//! The interface language and the regional format of numbers, dates and
//! lists.
//!
//! Text comes from the Fluent files in `locales/`, one folder per language,
//! through typed accessors that `build.rs` generates: `tr().msg_common_ok()`.
//! A message missing from a language, or with other variables there, gets no
//! accessor, so every shown text exists in every language.
//!
//! Numbers, dates and times follow the regional format, which is separate
//! from the language as on the desktop: an English interface can write
//! `1 234,5` for a French region. Text shown to the user formats its values
//! through [`Locale`]; values the user edits in a text field, written to logs
//! or saved stay in the plain `1234.5` form.

use std::{
    fmt,
    ops::Deref,
    sync::{Arc, RwLock},
};

use fixed_decimal::Decimal;
use icu_datetime::{DateTimeFormatter, fieldsets, input};
use icu_decimal::DecimalFormatter;
use icu_list::{ListFormatter, options::ListFormatterOptions};
use icu_locale_core::{LanguageIdentifier, Locale as IcuLocale};
use serde::{Deserialize, Serialize};

#[allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    missing_debug_implementations,
    unreachable_pub
)]
#[allow(
    dead_code,
    reason = "some messages describe the desktop services of one system only"
)]
mod l10n {
    include!(concat!(env!("OUT_DIR"), "/l10n.rs"));
}

pub(crate) use l10n::{L10n, L10nLanguage};

/// A language or regional format chosen in the settings: the system's, or a
/// BCP 47 tag such as `zh-Hans` or `fr-FR`. Saved as `system` or the tag.
#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(from = "String", into = "String")]
pub(crate) enum Preference {
    #[default]
    System,
    Tag(String),
}

impl Preference {
    pub(crate) fn tag(&self) -> Option<&str> {
        match self {
            Self::System => None,
            Self::Tag(tag) => Some(tag),
        }
    }
}

impl From<String> for Preference {
    fn from(value: String) -> Self {
        let value = value.trim();
        if value.is_empty() || value.eq_ignore_ascii_case("system") {
            Self::System
        } else {
            Self::Tag(value.to_owned())
        }
    }
}

impl From<Preference> for String {
    fn from(value: Preference) -> Self {
        match value {
            Preference::System => "system".into(),
            Preference::Tag(tag) => tag,
        }
    }
}

/// Rejects a language without a translation and a region ICU cannot parse,
/// so a mistyped managed setting fails at startup instead of being ignored.
pub(crate) fn validate(language: &Preference, region: &Preference) -> Result<(), String> {
    if let Some(tag) = language.tag()
        && !L10n::iter().any(|available| available.to_string().eq_ignore_ascii_case(tag))
    {
        let available: Vec<String> = L10n::iter().map(ToString::to_string).collect();
        return Err(format!(
            "unknown language {tag:?}, expected \"system\" or one of {}",
            available.join(", ")
        ));
    }
    if let Some(tag) = region.tag() {
        tag.parse::<IcuLocale>()
            .map_err(|error| format!("invalid regional format {tag:?}: {error}"))?;
    }
    Ok(())
}

/// The language and the regional formats in effect.
pub(crate) struct Locale {
    language: L10n,
    strings: L10nLanguage,
    preferences: (Preference, Preference),
    numbers: IcuLocale,
    times: IcuLocale,
    decimal: DecimalFormatter,
    list: ListFormatter,
    date: DateTimeFormatter<fieldsets::YMD>,
}

impl fmt::Debug for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Locale")
            .field("language", &self.language)
            .field("numbers", &self.numbers)
            .field("times", &self.times)
            .finish_non_exhaustive()
    }
}

impl Deref for Locale {
    type Target = L10nLanguage;

    fn deref(&self) -> &L10nLanguage {
        &self.strings
    }
}

static CURRENT: RwLock<Option<Arc<Locale>>> = RwLock::new(None);

/// The language and regional format in effect, the system's until
/// [`apply`] sets the saved ones.
pub(crate) fn tr() -> Arc<Locale> {
    if let Some(locale) = CURRENT
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .as_ref()
    {
        return locale.clone();
    }
    let mut current = CURRENT.write().unwrap_or_else(|error| error.into_inner());
    // Tests compare English text whatever the locale of the machine.
    let (language, region) = if cfg!(test) {
        (
            Preference::Tag("en".into()),
            Preference::Tag("en-US".into()),
        )
    } else {
        (Preference::System, Preference::System)
    };
    current
        .get_or_insert_with(|| {
            let locale = Locale::new(language, region);
            share_language(locale.language);
            Arc::new(locale)
        })
        .clone()
}

/// Uses `language` and `region` from now on. Shown windows keep their text
/// until they render again.
pub(crate) fn apply(language: Preference, region: Preference) {
    let locale = Arc::new(Locale::new(language, region));
    log::info!(
        "Interface language {}, numbers formatted as {}, dates as {}",
        locale.language,
        locale.numbers,
        locale.times
    );
    share_language(locale.language);
    *CURRENT.write().unwrap_or_else(|error| error.into_inner()) = Some(locale);
}

/// Shows the text of the interface components, such as the accessible name
/// of a dialog's close button, in `language` too.
fn share_language(language: L10n) {
    let tag = language.to_string();
    gpui_component::set_locale(if tag.starts_with("zh") { "zh-CN" } else { "en" });
}

/// A formatter of `$fields` for `$locale`, or for the root locale when ICU has
/// no data for it.
macro_rules! date_formatter {
    ($locale:expr, $fields:expr) => {
        DateTimeFormatter::try_new($locale.into(), $fields).unwrap_or_else(|_| {
            DateTimeFormatter::try_new(Default::default(), $fields)
                .unwrap_or_else(|_| unreachable!("the root locale has date data"))
        })
    };
}

impl Locale {
    fn new(language: Preference, region: Preference) -> Self {
        let resolved = match language.tag() {
            Some(tag) => best_language([tag.to_owned()]),
            None => best_language(system::languages()),
        }
        .unwrap_or_default();
        let (numbers, times) = match region.tag().and_then(|tag| tag.parse::<IcuLocale>().ok()) {
            Some(tag) => (Some(tag.clone()), Some(tag)),
            None => (system::region("LC_NUMERIC"), system::region("LC_TIME")),
        };
        // Without a regional format, values are written as the language
        // writes them.
        let fallback = || -> IcuLocale {
            resolved
                .to_string()
                .parse()
                .unwrap_or(icu_locale_core::locale!("en"))
        };
        let numbers = numbers.unwrap_or_else(fallback);
        let times = times.unwrap_or_else(fallback);
        let text: IcuLocale = resolved
            .to_string()
            .parse()
            .unwrap_or(icu_locale_core::locale!("en"));
        Self {
            language: resolved,
            strings: resolved.load(),
            preferences: (language, region),
            decimal: decimal(&numbers),
            list: ListFormatter::try_new_and((&text).into(), ListFormatterOptions::default())
                .unwrap_or_else(|_| {
                    ListFormatter::try_new_and(Default::default(), Default::default())
                        .unwrap_or_else(|_| unreachable!("the root locale has list data"))
                }),
            date: date_formatter!(&times, fieldsets::YMD::medium()),
            numbers,
            times,
        }
    }

    /// The language the interface is shown in.
    pub(crate) fn language(&self) -> L10n {
        self.language
    }

    /// The saved language and regional format preferences.
    pub(crate) fn preferences(&self) -> &(Preference, Preference) {
        &self.preferences
    }

    /// `value` rounded to `fraction_digits` decimals, with the region's
    /// separators: `1,234.50` or `1.234,50`.
    pub(crate) fn number(&self, value: f64, fraction_digits: u8) -> String {
        if !value.is_finite() {
            return value.to_string();
        }
        let digits = usize::from(fraction_digits);
        match Decimal::try_from_str(&format!("{value:.digits$}")) {
            Ok(decimal) => self.decimal.format(&decimal).to_string(),
            Err(_) => format!("{value:.digits$}"),
        }
    }

    /// A whole number with the region's grouping: `12,345`.
    pub(crate) fn integer(&self, value: impl Into<i64>) -> String {
        self.decimal
            .format(&Decimal::from(value.into()))
            .to_string()
    }

    /// `value` percent, such as `42%`, rounded to `fraction_digits`.
    pub(crate) fn percent(&self, value: f64, fraction_digits: u8) -> String {
        self.msg_unit_percent(self.number(value, fraction_digits))
    }

    /// The items joined as the language lists them: `a, b, and c`.
    pub(crate) fn list<I, S>(&self, items: I) -> String
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let items: Vec<S> = items.into_iter().collect();
        self.list.format_to_string(items.iter().map(AsRef::as_ref))
    }

    /// The local calendar date of `timestamp`, such as `Nov 29, 2026`.
    pub(crate) fn date(&self, timestamp: jiff::Timestamp) -> String {
        let local = local(timestamp);
        match iso_date(local.date()) {
            Some(date) => self.date.format(&date).to_string(),
            None => local.date().to_string(),
        }
    }
}

/// The regional formats the settings offer besides the system's. Any other
/// BCP 47 locale can still be set in `settings.json`.
pub(crate) const REGIONAL_FORMATS: &[&str] = &[
    "en-US", "en-GB", "zh-CN", "zh-TW", "zh-HK", "ja-JP", "ko-KR", "de-DE", "de-CH", "fr-FR",
    "es-ES", "es-MX", "it-IT", "nl-NL", "pl-PL", "pt-BR", "ru-RU", "sv-SE", "tr-TR",
];

/// The translated language the system asks for.
pub(crate) fn system_language() -> L10n {
    best_language(system::languages()).unwrap_or_default()
}

/// The regional format the system asks for numbers, as a BCP 47 tag.
pub(crate) fn system_region() -> Option<String> {
    system::region("LC_NUMERIC").map(|locale| locale.to_string())
}

/// `tag` with a number and today's date in its format, such as
/// `fr-FR · 1 234,5 · 29/11/2026`, to pick a regional format by.
pub(crate) fn regional_sample(tag: &str) -> String {
    let Ok(locale) = tag.parse::<IcuLocale>() else {
        return tag.to_owned();
    };
    let number = Decimal::try_from_str("1234.5")
        .map(|value| decimal(&locale).format(&value).to_string())
        .unwrap_or_default();
    let today = local(jiff::Timestamp::now()).date();
    let date = iso_date(today)
        .map(|date| {
            let formatter: DateTimeFormatter<fieldsets::YMD> =
                date_formatter!(&locale, fieldsets::YMD::short());
            formatter.format(&date).to_string()
        })
        .unwrap_or_default();
    format!("{tag} · {number} · {date}")
}

fn decimal(locale: &IcuLocale) -> DecimalFormatter {
    DecimalFormatter::try_new(locale.into(), Default::default()).unwrap_or_else(|_| {
        DecimalFormatter::try_new(Default::default(), Default::default())
            .unwrap_or_else(|_| unreachable!("the root locale has decimal data"))
    })
}

fn local(timestamp: jiff::Timestamp) -> jiff::civil::DateTime {
    timestamp
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .datetime()
}

fn iso_date(date: jiff::civil::Date) -> Option<input::Date<icu_calendar::Iso>> {
    input::Date::try_new_iso(
        i32::from(date.year()),
        u8::try_from(date.month()).ok()?,
        u8::try_from(date.day()).ok()?,
    )
    .ok()
}

/// The translated language that suits the first usable of `requested`, a
/// list of BCP 47 or POSIX locale names in order of preference. A request
/// matches the same language, preferring the same script, then the same
/// region: `zh-CN` and `zh-TW` both pick `zh-Hans` while it is the only
/// Chinese translation.
fn best_language(requested: impl IntoIterator<Item = String>) -> Option<L10n> {
    let available: Vec<(L10n, LanguageIdentifier)> = L10n::iter()
        .filter_map(|&lang| Some((lang, lang.to_string().parse().ok()?)))
        .collect();
    for name in requested {
        let Some(wanted) = system::parse(&name) else {
            continue;
        };
        let best = available
            .iter()
            .filter(|(_, id)| id.language == wanted.language)
            .max_by_key(|(_, id)| {
                let script = wanted.script.is_some() && id.script == wanted.script;
                let region = wanted.region.is_some() && id.region == wanted.region;
                (script, region, id.script.is_none() && id.region.is_none())
            });
        if let Some((lang, _)) = best {
            return Some(*lang);
        }
    }
    None
}

/// What the desktop asks for, read from the POSIX locale variables and then
/// the platform.
mod system {
    use icu_locale_core::{LanguageIdentifier, Locale};

    fn variable(name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|value| !value.is_empty())
    }

    /// The interface languages in order of preference: GNU `LANGUAGE`,
    /// then `LC_ALL`, `LC_MESSAGES` and `LANG`, then the platform's list.
    pub(super) fn languages() -> Vec<String> {
        let posix = variable("LC_ALL")
            .or_else(|| variable("LC_MESSAGES"))
            .or_else(|| variable("LANG"));
        let mut languages = Vec::new();
        // gettext ignores LANGUAGE under the C locale.
        if posix
            .as_deref()
            .is_none_or(|locale| parse(locale).is_some())
        {
            languages.extend(
                variable("LANGUAGE")
                    .into_iter()
                    .flat_map(|list| list.split(':').map(str::to_owned).collect::<Vec<_>>()),
            );
        }
        languages.extend(posix);
        languages.extend(sys_locale::get_locales());
        languages
    }

    /// The regional format of a POSIX category such as `LC_NUMERIC`.
    pub(super) fn region(category: &str) -> Option<Locale> {
        variable("LC_ALL")
            .or_else(|| variable(category))
            .or_else(|| variable("LANG"))
            .or_else(sys_locale::get_locale)
            .and_then(|name| parse(&name))
            .map(Locale::from)
    }

    /// A BCP 47 tag or a POSIX name such as `fr_FR.UTF-8@euro`; `C` and
    /// `POSIX` name no language.
    pub(super) fn parse(name: &str) -> Option<LanguageIdentifier> {
        let name = name.split(['.', '@']).next().unwrap_or_default();
        if name.is_empty() || name == "C" || name == "POSIX" {
            return None;
        }
        name.replace('_', "-").parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locale(language: &str, region: &str) -> Locale {
        Locale::new(language.to_owned().into(), region.to_owned().into())
    }

    #[test]
    fn matches_requested_languages() {
        let pick = |names: &[&str]| best_language(names.iter().map(|name| (*name).to_owned()));
        assert_eq!(pick(&["zh_CN.UTF-8"]), Some(L10n::ZhHans));
        assert_eq!(pick(&["zh-TW"]), Some(L10n::ZhHans));
        assert_eq!(pick(&["zh-Hans-CN"]), Some(L10n::ZhHans));
        assert_eq!(pick(&["de_DE", "en_GB"]), Some(L10n::En));
        assert_eq!(pick(&["C", "fr"]), None);
    }

    #[test]
    fn preferences_round_trip_as_tags() {
        let system: Preference = serde_json::from_str("\"system\"").unwrap_or_default();
        assert_eq!(system, Preference::System);
        let tag: Preference = serde_json::from_str("\"zh-Hans\"").unwrap_or_default();
        assert_eq!(tag, Preference::Tag("zh-Hans".into()));
        assert_eq!(
            serde_json::to_string(&tag).ok().as_deref(),
            Some("\"zh-Hans\"")
        );
        assert!(validate(&tag, &Preference::System).is_ok());
        assert!(validate(&Preference::Tag("xx".into()), &Preference::System).is_err());
        assert!(validate(&Preference::System, &Preference::Tag("de_CH!".into())).is_err());
    }

    #[test]
    fn formats_numbers_for_the_region() {
        let english = locale("en", "en-US");
        assert_eq!(english.number(1234.5, 2), "1,234.50");
        assert_eq!(english.integer(-12345), "-12,345");
        assert_eq!(english.percent(42.0, 0), "42%");
        let german = locale("en", "de-DE");
        assert_eq!(german.number(1234.5, 1), "1.234,5");
        let chinese = locale("zh-Hans", "zh-CN");
        assert_eq!(chinese.number(1234.5, 1), "1,234.5");
        assert_eq!(chinese.msg_common_cancel(), "取消");
    }

    #[test]
    fn settings_read_the_language_and_regional_format() {
        let settings: Result<crate::app::DesktopSettings, _> = serde_json::from_value(
            serde_json::json!({ "language": "zh-Hans", "regional_format": "de-CH" }),
        );
        let settings = settings.unwrap_or_default();
        assert_eq!(settings.language, Preference::Tag("zh-Hans".into()));
        assert_eq!(settings.regional_format, Preference::Tag("de-CH".into()));
        assert!(settings.validate().is_ok());
        let defaults = crate::app::DesktopSettings::default();
        assert_eq!(defaults.language, Preference::System);
    }

    #[test]
    fn formats_dates_and_lists() {
        let timestamp: jiff::Timestamp = "2026-11-29T12:00:00Z".parse().unwrap_or_default();
        let date = local(timestamp).date();
        let english = locale("en", "en-US");
        assert!(english.date(timestamp).contains(&date.year().to_string()));
        let chinese = locale("zh-Hans", "zh-CN");
        assert!(chinese.date(timestamp).contains('年'));
        assert_eq!(english.list(["a", "b", "c"]), "a, b, and c");
        assert_eq!(chinese.list(["甲", "乙", "丙"]), "甲、乙和丙");
    }
}
