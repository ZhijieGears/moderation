//! What is wrong with something, and what to do about it.

use std::str::FromStr;

use crate::error::Error;

/// What to do with a text or a picture. The later one is the stricter one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Act {
    /// It may be shown.
    Pass,
    /// A person looks at it.
    Review,
    /// It is not shown.
    Block,
}

impl Act {
    /// What it is called: never changes once published.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Review => "review",
            Self::Block => "block",
        }
    }
}

impl FromStr for Act {
    type Err = Error;

    /// From its [`Act::code`].
    fn from_str(code: &str) -> Result<Self, Error> {
        let mut all = [Self::Pass, Self::Review, Self::Block].into_iter();
        all.find(|a| a.code() == code).ok_or(Error::BadField("act"))
    }
}

macro_rules! kinds {
    ($($(#[$doc:meta])* $name:ident $code:literal,)*) => {
        /// What something is about.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Kind {
            $($(#[$doc])* $name,)*
        }

        impl Kind {
            /// All of them.
            pub const ALL: &[Self] = &[$(Self::$name,)*];

            /// What it is called: never changes once published.
            pub fn code(&self) -> &'static str {
                match self {
                    $(Self::$name => $code,)*
                }
            }
        }
    };
}

kinds! {
    /// Sexual acts, nakedness, sexual services.
    Sexual "sexual",
    /// Scanty clothes, kisses, hints: harmless in many places.
    Suggestive "suggestive",
    /// Children in danger, or put in a sexual light.
    Minors "minors",
    /// Violence, threats, blood.
    Violence "violence",
    /// Corpses, accidents, what turns the stomach.
    Shocking "shocking",
    /// Against people for what they are.
    Hate "hate",
    /// Terrorists and violent groups, their signs and words.
    Extremism "extremism",
    /// Insults and foul language.
    Abuse "abuse",
    /// Self-harm and suicide: somebody may need help.
    SelfHarm "self_harm",
    /// Drugs.
    Drugs "drugs",
    /// Alcohol and tobacco.
    Alcohol "alcohol",
    /// Weapons, ammunition, explosives.
    Weapons "weapons",
    /// Gambling.
    Gambling "gambling",
    /// Fraud, forgery and other crimes.
    Crime "crime",
    /// Politics, politicians, flags, maps.
    Politics "politics",
    /// Religion and superstition.
    Religion "religion",
    /// Advertising, and leading people away to other places.
    Advertising "advertising",
    /// What is nobody's business: personal data, secrets of a company.
    Private "private",
    /// Meaningless stuff, the same again and again.
    Nonsense "nonsense",
    /// Nothing bad, only what it is about: health, law, money.
    Topic "topic",
    /// Something else. The label or the word says what.
    #[default]
    Other "other",
}

impl FromStr for Kind {
    type Err = Error;

    /// From its [`Kind::code`].
    fn from_str(code: &str) -> Result<Self, Error> {
        let mut all = Self::ALL.iter().copied();
        all.find(|k| k.code() == code)
            .ok_or(Error::BadField("kind"))
    }
}
