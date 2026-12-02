//! How a request travels: its timeout, its redirects, whether TLS is checked and cookies kept.
//! A collection and a folder set defaults; a request overrides them, field by field.

use serde::{Deserialize, Serialize};

use super::settings::HttpOrigin;

/// Each field unset inherits: from the folder above, the collection, then `Transport::default`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TransportSettings {
    pub timeout_ms: Option<u32>,
    pub follow_redirects: Option<bool>,
    pub max_redirects: Option<u32>,
    pub verify_tls: Option<bool>,
    /// The library's jar: sent from, and filled by the answer.
    pub use_cookies: Option<bool>,
}

/// The settings resolved, every field decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transport {
    pub timeout_ms: u32,
    pub follow_redirects: bool,
    pub max_redirects: u32,
    pub verify_tls: bool,
    pub use_cookies: bool,
}

impl Default for Transport {
    fn default() -> Self {
        Self {
            timeout_ms: 30_000,
            follow_redirects: true,
            max_redirects: 10,
            verify_tls: true,
            use_cookies: true,
        }
    }
}

/// Who set a value in force. A failure says it: the request's own tab shows an inherited
/// value greyed, and its cause is one level up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SetBy {
    /// Nobody: `Transport::default`.
    #[default]
    Default,
    /// A folder, or the collection.
    Above(HttpOrigin),
    Request,
}

/// Who set the two values a send can fail on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Limits {
    pub timeout: SetBy,
    pub redirects: SetBy,
}

/// The value a send ran into, and who set it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limit {
    pub value: u32,
    pub set_by: SetBy,
}

/// A delay in the largest unit that says it whole: 30 000 ms is 30 s, 1 500 ms stays 1 500 ms.
/// The units are SI symbols, the same in every language.
#[must_use]
pub fn readable_delay(millis: u32) -> (u32, &'static str) {
    if millis > 0 && millis.is_multiple_of(60_000) {
        (millis / 60_000, "min")
    } else if millis > 0 && millis.is_multiple_of(1_000) {
        (millis / 1_000, "s")
    } else {
        (millis, "ms")
    }
}

/// A timeout below this is a slip of the keyboard, not a choice.
const SHORTEST_TIMEOUT_MS: u32 = 100;

impl Transport {
    /// `settings` set over this, field by field.
    #[must_use]
    pub fn over(self, settings: &TransportSettings) -> Self {
        Self {
            timeout_ms: settings
                .timeout_ms
                .map_or(self.timeout_ms, |timeout| timeout.max(SHORTEST_TIMEOUT_MS)),
            follow_redirects: settings.follow_redirects.unwrap_or(self.follow_redirects),
            max_redirects: settings.max_redirects.unwrap_or(self.max_redirects),
            verify_tls: settings.verify_tls.unwrap_or(self.verify_tls),
            use_cookies: settings.use_cookies.unwrap_or(self.use_cookies),
        }
    }
}

/// From the collection down: the nearest set wins.
pub fn resolve<'a>(levels: impl IntoIterator<Item = &'a TransportSettings>) -> Transport {
    levels
        .into_iter()
        .fold(Transport::default(), |transport, settings| {
            transport.over(settings)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing set: thirty seconds, redirects followed up to ten, TLS checked, cookies kept.
    #[test]
    fn a_request_nobody_configured_travels_with_the_defaults() {
        let transport = resolve(&[TransportSettings::default()]);

        assert_eq!(
            transport,
            Transport {
                timeout_ms: 30_000,
                follow_redirects: true,
                max_redirects: 10,
                verify_tls: true,
                use_cookies: true,
            }
        );
    }

    /// From the collection down, each field the nearest set.
    #[test]
    fn each_field_is_taken_from_the_nearest_level_setting_it() {
        let collection = TransportSettings {
            timeout_ms: Some(5_000),
            follow_redirects: Some(false),
            max_redirects: Some(2),
            use_cookies: Some(false),
            ..TransportSettings::default()
        };
        let request = TransportSettings {
            timeout_ms: Some(1_000),
            verify_tls: Some(false),
            use_cookies: Some(true),
            ..TransportSettings::default()
        };

        let transport = resolve([&collection, &request]);

        assert_eq!(
            transport,
            Transport {
                timeout_ms: 1_000,
                follow_redirects: false,
                max_redirects: 2,
                verify_tls: false,
                use_cookies: true,
            }
        );
    }

    /// Under a tenth of a second is a slip of the keyboard, not a choice.
    #[test]
    fn a_timeout_too_short_to_mean_it_is_raised() {
        let settings = TransportSettings {
            timeout_ms: Some(5),
            ..TransportSettings::default()
        };

        assert_eq!(resolve([&settings]).timeout_ms, 100);
    }

    /// The largest unit that says it whole.
    #[test]
    fn a_delay_reads_in_the_largest_unit_that_says_it_whole() {
        for (millis, readable) in [
            (120_000, (2, "min")),
            (90_000, (90, "s")),
            (30_000, (30, "s")),
            (1_500, (1_500, "ms")),
            (0, (0, "ms")),
        ] {
            assert_eq!(readable_delay(millis), readable, "{millis}");
        }
    }
}
