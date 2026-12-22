use std::fmt;

/// What was given cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Error {
    /// A key or secret cannot be right.
    BadKey(&'static str),
    /// Something else cannot be so.
    BadField(&'static str),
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
            Self::BadPicture(_) => "bad_picture",
            Self::TooMuch(_) => "too_much",
            Self::NotOffered(_) => "not_offered",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::BadKey(what)
        | Self::BadField(what)
        | Self::BadPicture(what)
        | Self::TooMuch(what)
        | Self::NotOffered(what)) = self;
        write!(f, "{}: {what}", self.code())
    }
}

impl std::error::Error for Error {}
