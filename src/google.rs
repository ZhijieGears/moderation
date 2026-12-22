use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use http::{Request, Response, StatusCode};
use serde_json::{Value, json};

use crate::error::Error;
use crate::fit::Fit;
use crate::kind::Kind;
use crate::online::{Answer, Finding, How, Image, Piece, Provider};
use crate::wire::{
    JSON, check, damaged, down, file, find, judged, key, list, post, read, said, text,
};

/// It would take 1,000,000 bytes, but looks at 100,000 tokens only and does not say so; and one score for so much says little.
const LETTERS: usize = 10_000;
/// In Base64 the whole request must stay below 10 MB.
const BYTES: usize = 7_000_000;

/// What the console of Google Cloud shows.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct GoogleKeys {
    /// An API key that may do nothing but the Natural Language API and the Vision API.
    pub key: String,
}

/// Natural Language and Vision by Google Cloud.
#[derive(Clone)]
pub struct Google(GoogleKeys);

impl std::fmt::Debug for Google {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Google")
    }
}

impl Google {
    /// With your key.
    pub fn new(keys: &GoogleKeys) -> Result<Self, Error> {
        key(&keys.key, "key")?;
        Ok(Self(keys.clone()))
    }

    fn ask(&self, address: &str, body: &Value) -> Result<Request<Vec<u8>>, Error> {
        let headers = [JSON, ("x-goog-api-key", self.0.key.as_str())];
        post(address, &headers, body.to_string())
    }
}

impl Provider for Google {
    fn name(&self) -> &'static str {
        "google"
    }

    fn letters(&self) -> usize {
        LETTERS
    }

    fn fit(&self) -> Option<Fit> {
        // 640 by 480 are enough, they say; larger ones only take longer.
        Some(Fit {
            most: 2048,
            least: 1,
            bytes: BYTES,
        })
    }

    fn ask_text(&self, piece: &Piece<'_>, _: &How) -> Result<Request<Vec<u8>>, Error> {
        check(piece, LETTERS)?;
        let body = json!({"document": {"type": "PLAIN_TEXT", "content": piece.text}});
        let address = "https://language.googleapis.com/v2/documents:moderateText";
        self.ask(address, &body)
    }

    fn said_text(&self, _: &Piece<'_>, answer: &Response<Vec<u8>>) -> Answer {
        let value = match right(answer) {
            Ok(value) => value,
            Err(other) => return other,
        };
        let results = list(&value, "moderationCategories");
        let mut found = Vec::new();
        let mut whole = true;
        for result in results {
            let label = text(result, "name");
            // A number that is 0 may be left out.
            let score = match result.get("confidence") {
                None => Some(0.0),
                Some(score) => score.as_f64(),
            };
            let Some(score) = score.filter(|_| !label.is_empty()) else {
                whole = false;
                continue;
            };
            if score > 0.0 {
                found.push(Finding {
                    kind: kind(&label),
                    score: Some(score.clamp(0.0, 1.0)),
                    label,
                    ..Finding::default()
                });
            }
        }
        if results.is_empty() {
            return damaged();
        }
        judged(found, whole)
    }

    fn ask_picture(&self, picture: &Image<'_>, _: &How) -> Result<Request<Vec<u8>>, Error> {
        let Image::File(bytes) = picture else {
            return Err(Error::NotOffered("address"));
        };
        file(bytes, BYTES)?;
        let body = json!({"requests": [{
            "image": {"content": STANDARD.encode(bytes)},
            "features": [{"type": "SAFE_SEARCH_DETECTION"}],
        }]});
        self.ask("https://vision.googleapis.com/v1/images:annotate", &body)
    }

    fn said_picture(&self, answer: &Response<Vec<u8>>) -> Answer {
        let value = match right(answer) {
            Ok(value) => value,
            Err(other) => return other,
        };
        let Some(value) = list(&value, "responses").first() else {
            return damaged();
        };
        let error = find(value, "error").map(|e| {
            let code = text(e, "code");
            (code == "3", said(&code, &text(e, "message")))
        });
        let mut found = Vec::new();
        let mut count = 0;
        for (label, kind) in [
            ("adult", Kind::Sexual),
            ("racy", Kind::Suggestive),
            ("violence", Kind::Violence),
            ("medical", Kind::Topic),
            ("spoof", Kind::Topic),
        ] {
            let score = match text(value, &format!("safeSearchAnnotation/{label}")).as_str() {
                "VERY_UNLIKELY" => 0.0,
                "UNLIKELY" => 0.25,
                "POSSIBLE" => 0.5,
                "LIKELY" => 0.75,
                "VERY_LIKELY" => 1.0,
                _ => continue,
            };
            count += 1;
            if score > 0.0 {
                found.push(Finding {
                    kind,
                    score: Some(score),
                    label: label.to_owned(),
                    ..Finding::default()
                });
            }
        }
        match error {
            // What it did judge is right, they say, also if there is an error.
            Some((_, said)) if count > 0 => Answer::Half(found, said),
            Some((true, said)) => Answer::Unreadable(said),
            Some((false, said)) => Answer::Unknown(said),
            None if count == 0 => damaged(),
            None => judged(found, count == 5),
        }
    }
}

/// The answer, unless the whole request went wrong.
fn right(answer: &Response<Vec<u8>>) -> Result<Value, Answer> {
    let value = read(answer)?;
    if answer.status() == StatusCode::OK && value.get("error").is_none() {
        return Ok(value);
    }
    let said = said(
        &text(&value, "error/status"),
        &text(&value, "error/message"),
    );
    Err(if down(answer) {
        Answer::Unknown(said)
    } else {
        Answer::Broken(said)
    })
}

/// The first are harmful, the others only what a text is about.
fn kind(label: &str) -> Kind {
    match label {
        "Sexual" => Kind::Sexual,
        "Violent" => Kind::Violence,
        "Derogatory" => Kind::Hate,
        "Toxic" | "Insult" | "Profanity" => Kind::Abuse,
        "Death, Harm & Tragedy" => Kind::Shocking,
        "Firearms & Weapons" => Kind::Weapons,
        "Illicit Drugs" => Kind::Drugs,
        "Politics" | "War & Conflict" => Kind::Politics,
        "Religion & Belief" => Kind::Religion,
        "Public Safety" | "Health" | "Finance" | "Legal" => Kind::Topic,
        _ => Kind::Other,
    }
}
