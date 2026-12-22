use std::fmt;

/// What was given cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Error {
    /// A key or secret cannot be right.
    BadKey(&'static str),
    /// Something else cannot be so.
    BadField(&'static str),
    /// This word of the list, counted from 0, is empty or has more than 100 letters and signs.
    BadWord(usize),
    /// The same for one of the harmless words.
    BadHarmless(usize),
    /// The picture cannot be read: it is `damaged`, of another `format`, or has too many `pixels`.
    BadPicture(&'static str),
    /// More than is taken at once.
    TooMuch(&'static str),
    /// The service cannot do that.
    NotOffered(&'static str),
}

impl Error {
    /// What it is called: never changes once published.
    pub fn code(&self) -> &'static str {
        match self {
            Self::BadKey(_) => "bad_key",
            Self::BadField(_) => "bad_field",
            Self::BadWord(_) => "bad_word",
            Self::BadHarmless(_) => "bad_harmless",
            Self::BadPicture(_) => "bad_picture",
            Self::TooMuch(_) => "too_much",
            Self::NotOffered(_) => "not_offered",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadKey(what)
            | Self::BadField(what)
            | Self::BadPicture(what)
            | Self::TooMuch(what)
            | Self::NotOffered(what) => write!(f, "{}: {what}", self.code()),
            Self::BadWord(which) | Self::BadHarmless(which) => {
                write!(f, "{}: {which}", self.code())
            }
        }
    }
}

impl std::error::Error for Error {}
