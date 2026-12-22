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

/// `maxLength` of a text, in Unicode code points.
const LETTERS: usize = 10_000;
/// 4 MB.
const BYTES: usize = 4_000_000;
/// All it can judge. We ask for them by name, so that a missing one is noticed.
const KINDS: [(&str, Kind); 4] = [
    ("Hate", Kind::Hate),
    ("SelfHarm", Kind::SelfHarm),
    ("Sexual", Kind::Sexual),
    ("Violence", Kind::Violence),
];

/// What the portal of Azure shows for your resource.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct AzureKeys {
    /// One of the two keys.
    pub key: String,
    /// The endpoint, such as `https://example.cognitiveservices.azure.com`.
    pub endpoint: String,
}

/// Azure AI Content Safety.
#[derive(Clone)]
pub struct Azure {
    key: String,
    endpoint: String,
}

impl std::fmt::Debug for Azure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Azure({})", self.endpoint)
    }
}

impl Azure {
    /// With your keys.
    pub fn new(keys: &AzureKeys) -> Result<Self, Error> {
        key(&keys.key, "key")?;
        let endpoint = keys.endpoint.trim_end_matches('/');
        let host = endpoint.strip_prefix("https://").unwrap_or_default();
        let fine = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.');
        if host.is_empty() || host.len() > 253 || !host.bytes().all(fine) {
            return Err(Error::BadKey("endpoint"));
        }
        Ok(Self {
            key: keys.key.clone(),
            endpoint: endpoint.to_owned(),
        })
    }

    fn ask(&self, what: &str, mut body: Value, levels: &str) -> Result<Request<Vec<u8>>, Error> {
        if let Some(body) = body.as_object_mut() {
            body.insert("categories".to_owned(), json!(KINDS.map(|k| k.0)));
            body.insert("outputType".to_owned(), levels.into());
        }
        let address = format!(
            "{}/contentsafety/{what}:analyze?api-version=2024-09-01",
            self.endpoint
        );
        let headers = [JSON, ("ocp-apim-subscription-key", self.key.as_str())];
        post(&address, &headers, body.to_string())
    }
}

impl Provider for Azure {
    fn name(&self) -> &'static str {
        "azure"
    }

    fn letters(&self) -> usize {
        LETTERS
    }

    fn fit(&self) -> Option<Fit> {
        // One page says 7200 for the longest side, the reference 2048.
        Some(Fit {
            most: 2048,
            least: 50,
            bytes: BYTES,
        })
    }

    fn ask_text(&self, piece: &Piece<'_>, _: &How) -> Result<Request<Vec<u8>>, Error> {
        check(piece, LETTERS)?;
        self.ask("text", json!({"text": piece.text}), "EightSeverityLevels")
    }

    fn said_text(&self, _: &Piece<'_>, answer: &Response<Vec<u8>>) -> Answer {
        findings(answer, 7.0, Answer::Broken)
    }

    fn ask_picture(&self, picture: &Image<'_>, _: &How) -> Result<Request<Vec<u8>>, Error> {
        let Image::File(bytes) = picture else {
            return Err(Error::NotOffered("address"));
        };
        file(bytes, BYTES)?;
        let body = json!({"image": {"content": STANDARD.encode(bytes)}});
        self.ask("image", body, "FourSeverityLevels")
    }

    fn said_picture(&self, answer: &Response<Vec<u8>>) -> Answer {
        // Everything else in the request is ours and always the same.
        findings(answer, 6.0, Answer::Unreadable)
    }
}

/// `most` is the worst level; `refused` is what a request means that it does not take.
fn findings(
    answer: &Response<Vec<u8>>,
    most: f64,
    refused: fn(crate::online::Said) -> Answer,
) -> Answer {
    let value = match read(answer) {
        Ok(value) => value,
        Err(other) => return other,
    };
    if answer.status() != StatusCode::OK {
        let code = text(&value, "error/code");
        let said = said(&code, &text(&value, "error/message"));
        return match answer.status() {
            _ if down(answer) => Answer::Unknown(said),
            StatusCode::BAD_REQUEST => refused(said),
            _ => Answer::Broken(said),
        };
    }
    let mut found = Vec::new();
    let mut missing: Vec<&str> = KINDS.iter().map(|k| k.0).collect();
    for result in list(&value, "categoriesAnalysis") {
        let label = text(result, "category");
        let Some(level) = find(result, "severity").and_then(Value::as_f64) else {
            continue;
        };
        missing.retain(|name| *name != label);
        if level > 0.0 {
            let kind = KINDS.iter().find(|k| k.0 == label);
            found.push(Finding {
                kind: kind.map_or(Kind::Other, |k| k.1),
                score: Some((level / most).min(1.0)),
                label,
                ..Finding::default()
            });
        }
    }
    if missing.len() == KINDS.len() && found.is_empty() {
        return damaged();
    }
    judged(found, missing.is_empty())
}
