//! Requests put together, and answers taken apart.

use std::ops::Range;

use http::{HeaderValue, Method, Request, Response, StatusCode};
use serde_json::Value;

use crate::error::Error;
use crate::kind::Act;
use crate::online::{Answer, Finding, How, Piece, Said};

/// What we call ourselves.
const AGENT: &str = concat!("moderation/", env!("CARGO_PKG_VERSION"));
/// How long an answer may be.
const ANSWER: usize = 4 * 1024 * 1024;
/// How many findings, words and places of one answer are kept.
const MOST: usize = 1000;

pub(crate) const FORM: (&str, &str) = ("content-type", "application/x-www-form-urlencoded");
pub(crate) const JSON: (&str, &str) = ("content-type", "application/json; charset=utf-8");

pub(crate) fn post(
    address: &str,
    headers: &[(&'static str, &str)],
    body: String,
) -> Result<Request<Vec<u8>>, Error> {
    let mut out = Request::builder()
        .method(Method::POST)
        .uri(address)
        .header("accept", "application/json")
        .header("user-agent", AGENT);
    for (name, value) in headers {
        let mut value = HeaderValue::from_str(value).map_err(|_| Error::BadKey("key"))?;
        // So that it is not shown when somebody prints the request.
        value.set_sensitive(matches!(
            *name,
            "authorization"
                | "x-goog-api-key"
                | "ocp-apim-subscription-key"
                | "x-amz-security-token"
        ));
        out = out.header(*name, value);
    }
    out.body(body.into_bytes())
        .map_err(|_| Error::BadKey("key"))
}

/// As a form is sent: everything but letters, digits and `-._~` is `%20`.
pub(crate) fn form(fields: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (name, value) in fields {
        if !out.is_empty() {
            out.push('&');
        }
        out.push_str(name);
        out.push('=');
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                out.push(char::from(byte));
            } else {
                let digit = |n: u8| char::from_digit(u32::from(n), 16).unwrap_or('0');
                out.push('%');
                out.push(digit(byte >> 4).to_ascii_uppercase());
                out.push(digit(byte & 15).to_ascii_uppercase());
            }
        }
    }
    out
}

/// A key: letters, digits and signs.
pub(crate) fn key(text: &str, name: &'static str) -> Result<(), Error> {
    if text.is_empty() || text.len() > 4000 || !text.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::BadKey(name));
    }
    Ok(())
}

/// A name that becomes part of an address or a list: letters, digits, `-` and `_`.
pub(crate) fn plain(text: &str, name: &'static str) -> Result<(), Error> {
    let fine = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
    if text.is_empty() || text.len() > 100 || !text.bytes().all(fine) {
        return Err(Error::BadKey(name));
    }
    Ok(())
}

/// Whether the service can be asked about this piece.
pub(crate) fn check(piece: &Piece<'_>, most: usize) -> Result<(), Error> {
    if piece.text.trim().is_empty() {
        return Err(Error::BadField("text"));
    }
    if piece.text.chars().count() > most {
        return Err(Error::TooMuch("text"));
    }
    Ok(())
}

/// A file that may be a picture.
pub(crate) fn file(bytes: &[u8], most: usize) -> Result<(), Error> {
    if bytes.len() < 16 {
        return Err(Error::BadPicture("damaged"));
    }
    if bytes.len() > most {
        return Err(Error::TooMuch("picture"));
    }
    Ok(())
}

/// Whether it is a JPEG or a PNG.
pub(crate) fn usual(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// An address from which a service can fetch a picture.
pub(crate) fn address(at: &str) -> Result<(), Error> {
    let fine = at.starts_with("https://") || at.starts_with("http://");
    if !fine || at.len() > 2048 || !at.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::BadField("address"));
    }
    Ok(())
}

/// How many stills of a moving picture are judged.
pub(crate) fn frames(count: u32) -> Result<(), Error> {
    if !(1..=100).contains(&count) {
        return Err(Error::BadKey("frames"));
    }
    Ok(())
}

pub(crate) fn now(how: &How) -> Result<(), Error> {
    if how.now.as_second() <= 0 {
        return Err(Error::BadField("now"));
    }
    Ok(())
}

/// The JSON in an answer. Without any it is not known.
pub(crate) fn read(answer: &Response<Vec<u8>>) -> Result<Value, Answer> {
    if answer.body().len() > ANSWER {
        return Err(unknown("too_large", ""));
    }
    match serde_json::from_slice::<Value>(answer.body()) {
        Ok(value) if value.is_object() => Ok(value),
        _ if answer.status() != StatusCode::OK => Err(unknown(answer.status().as_str(), "")),
        _ => Err(damaged()),
    }
}

/// Whether the service itself is in trouble, or was asked too often.
pub(crate) fn down(answer: &Response<Vec<u8>>) -> bool {
    let status = answer.status();
    status.is_server_error()
        || status == StatusCode::TOO_MANY_REQUESTS
        || status == StatusCode::REQUEST_TIMEOUT
}

pub(crate) fn unknown(code: &str, text: &str) -> Answer {
    Answer::Unknown(said(code, text))
}

/// Not what the service says it answers.
pub(crate) fn damaged() -> Answer {
    unknown("damaged", "")
}

pub(crate) fn said(code: &str, text: &str) -> Said {
    let short = |text: &str| text.chars().take(1000).collect();
    Said {
        code: short(code),
        text: short(text),
    }
}

/// What was found; `whole` is whether the service judged everything.
pub(crate) fn judged(found: Vec<Finding>, whole: bool) -> Answer {
    if whole {
        Answer::Judged(found)
    } else {
        Answer::Half(found, said("half", ""))
    }
}

/// A value in a JSON value, by names with `/` between.
pub(crate) fn find<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('/').try_fold(value, |v, name| v.get(name))
}

/// A text; empty if there is none. Numbers count, too.
pub(crate) fn text(value: &Value, path: &str) -> String {
    match find(value, path) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// A list; empty if there is none.
pub(crate) fn list<'a>(value: &'a Value, path: &str) -> &'a [Value] {
    let list = find(value, path).and_then(Value::as_array);
    let list = list.map_or(&[][..], Vec::as_slice);
    list.get(..MOST).unwrap_or(list)
}

/// The texts in a list.
pub(crate) fn texts(value: &Value, path: &str) -> Vec<String> {
    let texts = list(value, path).iter().filter_map(Value::as_str);
    texts.filter(|t| !t.is_empty()).map(str::to_owned).collect()
}

/// Of a hundred, as a part of 1.
pub(crate) fn percent(value: &Value, path: &str) -> Option<f64> {
    let score = find(value, path).and_then(Value::as_f64)?;
    Some((score / 100.0).clamp(0.0, 1.0))
}

/// `Pass`, `Review` or `Block`, as Tencent Cloud says it.
pub(crate) fn advice(value: &Value, path: &str) -> Option<Act> {
    match text(value, path).as_str() {
        "Pass" => Some(Act::Pass),
        "Review" => Some(Act::Review),
        "Block" => Some(Act::Block),
        _ => None,
    }
}

/// Where a word stands in the whole text, if the service says from which letter to which. It counts letters; should it count signs beyond the basic plane, such as emoji, as two, the word tells, if it names it.
pub(crate) fn place(
    piece: &Piece<'_>,
    spot: &Value,
    names: [&str; 2],
    word: &str,
) -> Option<Range<usize>> {
    let [from, to] = names.map(|name| spot.get(name).and_then(Value::as_u64));
    let (from, to) = (usize::try_from(from?).ok()?, usize::try_from(to?).ok()?);
    if from >= to {
        return None;
    }
    let by = |size: fn(char) -> usize| {
        let (mut count, mut start, mut end) = (0, None, None);
        for (i, c) in piece.text.char_indices() {
            if count == from {
                start = Some(i);
            }
            count += size(c);
            if count == to {
                end = Some(i + c.len_utf8());
                break;
            }
        }
        Some(start?..end?)
    };
    let is = |at: &Range<usize>| word.is_empty() || piece.text.get(at.clone()) == Some(word);
    let at = by(|_| 1)
        .filter(is)
        .or_else(|| by(char::len_utf16).filter(is))?;
    Some(piece.from + at.start..piece.from + at.end)
}
