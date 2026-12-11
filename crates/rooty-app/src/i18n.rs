//! User-facing text and locale formatting (FR-010c; research R15).
//!
//! Messages come from Fluent files embedded at build time (`locales/<lang>/rooty.ftl`); v1
//! ships `en-US` only. Numbers and dates are formatted for the OS locale with ICU4X, so a
//! German system shows `1.234,5` even though the words are English.

use std::time::{SystemTime, UNIX_EPOCH};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use icu::datetime::DateTimeFormatter;
use icu::datetime::fieldsets::YMDT;
use icu::decimal::DecimalFormatter;
use icu::decimal::input::Decimal;
use icu::locale::Locale;
use icu::time::ZonedDateTime;
use icu::time::zone::UtcOffset;
use unic_langid::LanguageIdentifier;

const EN_US: &str = include_str!("../locales/en-US/rooty.ftl");

/// Messages plus number and date formatters for one locale.
pub struct I18n {
    bundle: FluentBundle<FluentResource>,
    format_locale: Locale,
    decimal: DecimalFormatter,
    datetime: DateTimeFormatter<YMDT>,
}

impl std::fmt::Debug for I18n {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("I18n")
            .field("format_locale", &self.format_locale)
            .finish_non_exhaustive()
    }
}

/// Errors building the message bundle; these are programming errors caught by tests.
#[derive(Debug, thiserror::Error)]
pub enum I18nError {
    /// A Fluent file has a syntax error.
    #[error("Fluent syntax error in {0}")]
    Syntax(&'static str),
    /// A message id is defined twice.
    #[error("duplicate Fluent message in {0}")]
    Duplicate(&'static str),
    /// No ICU data for formatting.
    #[error("no formatting data: {0}")]
    Data(String),
}

impl I18n {
    /// Text for the OS locale.
    ///
    /// # Errors
    /// See [`I18nError`]; never fails with the shipped files.
    pub fn for_os() -> Result<Self, I18nError> {
        Self::new(sys_locale::get_locale().as_deref())
    }

    /// Text for `locale` (a BCP 47 tag such as `de-DE`); `None` or an unknown tag uses
    /// `en-US`. Messages fall back to `en-US`; numbers and dates use the locale itself.
    ///
    /// # Errors
    /// See [`I18nError`].
    pub fn new(locale: Option<&str>) -> Result<Self, I18nError> {
        let format_locale: Locale = locale
            .map(|l| l.replace('_', "-"))
            .and_then(|l| l.split('.').next().map(str::to_owned))
            .and_then(|l| l.parse().ok())
            .unwrap_or(icu::locale::locale!("en-US"));

        // v1 ships English only, so every locale gets en-US messages. Language negotiation
        // (fluent-langneg) is added with the second locale.
        let lang = LanguageIdentifier::from_parts(
            unic_langid::subtags::Language::from_bytes(b"en").unwrap_or_default(),
            None,
            unic_langid::subtags::Region::from_bytes(b"US").ok(),
            &[],
        );
        let mut bundle = FluentBundle::new_concurrent(vec![lang]);
        let resource = FluentResource::try_new(EN_US.to_owned())
            .map_err(|_| I18nError::Syntax("en-US/rooty.ftl"))?;
        bundle
            .add_resource(resource)
            .map_err(|_| I18nError::Duplicate("en-US/rooty.ftl"))?;

        let decimal = DecimalFormatter::try_new(
            (&format_locale).into(),
            icu::decimal::options::DecimalFormatterOptions::default(),
        )
        .map_err(|e| I18nError::Data(e.to_string()))?;
        let datetime = DateTimeFormatter::try_new((&format_locale).into(), YMDT::medium())
            .map_err(|e| I18nError::Data(e.to_string()))?;
        Ok(Self {
            bundle,
            format_locale,
            decimal,
            datetime,
        })
    }

    /// The locale used for numbers and dates.
    #[must_use]
    pub fn format_locale(&self) -> &Locale {
        &self.format_locale
    }

    /// Whether a message id exists.
    #[must_use]
    pub fn has(&self, id: &str) -> bool {
        self.bundle.has_message(id)
    }

    /// The text of message `id` (or `id.attribute`) with arguments. A missing message
    /// returns its id, so a mistake is visible but harmless.
    #[must_use]
    pub fn tr(&self, id: &str, args: &[(&str, FluentValue<'_>)]) -> String {
        let (msg_id, attr) = id.split_once('.').map_or((id, None), |(m, a)| (m, Some(a)));
        let Some(message) = self.bundle.get_message(msg_id) else {
            return id.to_owned();
        };
        let pattern = match attr {
            Some(a) => message.get_attribute(a).map(|a| a.value()),
            None => message.value(),
        };
        let Some(pattern) = pattern else {
            return id.to_owned();
        };
        let mut fargs = FluentArgs::new();
        for (k, v) in args {
            fargs.set(*k, v.clone());
        }
        let mut errors = Vec::new();
        let text = self
            .bundle
            .format_pattern(pattern, Some(&fargs), &mut errors);
        // Unicode isolation marks are for right-to-left text; v1 is English only.
        text.replace(['\u{2068}', '\u{2069}'], "")
    }

    /// Like [`Self::tr`] with text arguments; arguments that are whole numbers are passed
    /// as Fluent numbers so plural rules apply.
    #[must_use]
    pub fn tr_text(&self, id: &str, args: &[(&str, String)]) -> String {
        let args: Vec<(&str, FluentValue<'_>)> = args
            .iter()
            .map(|(k, v)| {
                (
                    *k,
                    v.parse::<i64>()
                        .map_or_else(|_| FluentValue::from(v.as_str()), FluentValue::from),
                )
            })
            .collect();
        self.tr(id, &args)
    }

    /// An integer with the locale's grouping, for example `12,345`.
    #[must_use]
    pub fn integer(&self, n: i64) -> String {
        self.decimal.format_to_string(&Decimal::from(n))
    }

    /// A number with exactly `decimals` digits after the separator (at most 6), for
    /// example `12.5` → `12.50`.
    #[must_use]
    pub fn decimal(&self, n: f64, decimals: u8) -> String {
        let decimals = i16::from(decimals.min(6));
        let scaled = (n * 10f64.powi(i32::from(decimals))).round();
        // Exact integers in f64 stop at 2^53; larger values are not meaningful here.
        let scaled = if scaled.is_finite() {
            scaled.clamp(-9e15, 9e15)
        } else {
            0.0
        };
        #[allow(clippy::cast_possible_truncation)]
        let mut d = Decimal::from(scaled as i64);
        d.multiply_pow10(-decimals);
        self.decimal.format_to_string(&d)
    }

    /// A date and time in the given UTC offset (seconds), medium length.
    #[must_use]
    pub fn date_time(&self, time: SystemTime, utc_offset_secs: i32) -> String {
        let millis = match time.duration_since(UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
            Err(e) => -i64::try_from(e.duration().as_millis()).unwrap_or(i64::MAX),
        };
        let offset = UtcOffset::try_from_seconds(utc_offset_secs).unwrap_or(UtcOffset::zero());
        let zdt = ZonedDateTime::from_epoch_milliseconds_and_utc_offset(millis, offset);
        self.datetime.format(&zdt).to_string()
    }

    /// A date and time in the OS time zone.
    #[must_use]
    pub fn local_date_time(&self, time: SystemTime) -> String {
        self.date_time(time, local_offset_secs(time))
    }
}

/// The OS time zone's UTC offset at `time`, in seconds (0 if unknown).
#[must_use]
pub fn local_offset_secs(time: SystemTime) -> i32 {
    jiff::Timestamp::try_from(time)
        .map_or(0, |ts| jiff::tz::TimeZone::system().to_offset(ts).seconds())
}
