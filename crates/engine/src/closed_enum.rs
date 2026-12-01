/// One list gives the enum, its `ALL` array, its stored spelling, `Display` and
/// `FromStr`. The literal per variant is the single spelling: serde, the column,
/// `Display` and `FromStr` all read it, so they cannot drift.
#[macro_export]
macro_rules! closed_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $(
                $(#[$variant_meta:meta])*
                $variant:ident = $text:literal
            ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
        $vis enum $name {
            $(
                $(#[$variant_meta])*
                #[serde(rename = $text)]
                $variant,
            )+
        }

        impl $name {
            /// Every variant, in declaration order — what lets a test assert over the
            /// whole set, so adding one cannot escape the round-trip checks.
            #[allow(dead_code)]
            $vis const ALL: [Self; [$(Self::$variant),+].len()] = [$(Self::$variant),+];

            $vis fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }

        /// The column carries no `CHECK`: a database written by a newer version may hold
        /// a value this one never heard of, and the caller decides to fall back.
        impl std::str::FromStr for $name {
            type Err = ();

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(()),
                }
            }
        }
    };
}

pub(crate) use crate::closed_enum;

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    closed_enum! {
        enum Shade {
            #[default]
            Light = "light",
            Dark = "dark-ish",
        }
    }

    #[test]
    fn every_variant_is_listed_once_in_declaration_order() {
        assert_eq!(Shade::ALL, [Shade::Light, Shade::Dark]);
    }

    #[test]
    fn one_spelling_serves_display_parsing_and_serde() {
        for shade in Shade::ALL {
            let spelling = shade.as_str();

            assert_eq!(shade.to_string(), spelling);
            assert_eq!(Shade::from_str(spelling), Ok(shade));
            assert_eq!(
                serde_json::to_string(&shade).unwrap(),
                format!("\"{spelling}\"")
            );
            assert_eq!(
                serde_json::from_str::<Shade>(&format!("\"{spelling}\"")).unwrap(),
                shade
            );
        }
    }

    #[test]
    fn a_spelling_it_never_heard_of_is_refused() {
        for unknown in ["", "Light", "dark", "dark-ish "] {
            assert_eq!(Shade::from_str(unknown), Err(()), "{unknown:?}");
            assert!(serde_json::from_str::<Shade>(&format!("\"{unknown}\"")).is_err());
        }
    }
}
