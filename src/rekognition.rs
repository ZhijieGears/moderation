use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use http::{Request, Response, StatusCode};
use jiff::Timestamp;
use serde_json::{Value, json};

use crate::error::Error;
use crate::fit::Fit;
use crate::hex::{chain, hash, hex};
use crate::kind::Kind;
use crate::online::{Answer, Finding, How, Image, Piece, Provider};
use crate::wire::{
    damaged, down, file, find, judged, key, list, now, percent, plain, post, read, said, text,
    usual,
};

/// 5 MB for the bytes of a picture.
const BYTES: usize = 5_000_000;

/// What the console of AWS shows.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RekognitionKeys {
    /// `Access key ID`, of a user who may do nothing but `rekognition:DetectModerationLabels`.
    pub id: String,
    /// `Secret access key`.
    pub secret: String,
    /// The session token, if the keys are for some hours only; else empty.
    pub token: String,
    /// Where it is judged: `eu-central-1`, `us-east-1` and others.
    pub region: String,
}

/// Amazon Rekognition: pictures only.
#[derive(Clone)]
pub struct Rekognition(RekognitionKeys);

impl std::fmt::Debug for Rekognition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rekognition({})", self.0.region)
    }
}

impl Rekognition {
    /// With your keys.
    pub fn new(keys: &RekognitionKeys) -> Result<Self, Error> {
        key(&keys.id, "id")?;
        key(&keys.secret, "secret")?;
        if !keys.token.is_empty() {
            key(&keys.token, "token")?;
        }
        plain(&keys.region, "region")?;
        Ok(Self(keys.clone()))
    }
}

impl Provider for Rekognition {
    fn name(&self) -> &'static str {
        "rekognition"
    }

    fn letters(&self) -> usize {
        0
    }

    fn fit(&self) -> Option<Fit> {
        Some(Fit {
            most: 10_000,
            least: 80,
            bytes: BYTES,
        })
    }

    fn ask_text(&self, _: &Piece<'_>, _: &How) -> Result<Request<Vec<u8>>, Error> {
        Err(Error::NotOffered("text"))
    }

    fn said_text(&self, _: &Piece<'_>, _: &Response<Vec<u8>>) -> Answer {
        Answer::Broken(said("not_offered", "text"))
    }

    fn ask_picture(&self, picture: &Image<'_>, how: &How) -> Result<Request<Vec<u8>>, Error> {
        let Image::File(bytes) = picture else {
            return Err(Error::NotOffered("address"));
        };
        file(bytes, BYTES)?;
        if !usual(bytes) {
            return Err(Error::BadPicture("format"));
        }
        now(how)?;
        // Below 50 it would leave out what it found and not say so.
        let body = json!({"Image": {"Bytes": STANDARD.encode(bytes)}, "MinConfidence": 0});
        let body = body.to_string();
        let region = self.0.region.as_str();
        let china = if region.starts_with("cn-") { ".cn" } else { "" };
        let host = format!("rekognition.{region}.amazonaws.com{china}");
        let time = how.now.strftime("%Y%m%dT%H%M%SZ").to_string();
        let mut headers = vec![
            ("content-type", "application/x-amz-json-1.1"),
            ("host", host.as_str()),
            ("x-amz-date", time.as_str()),
        ];
        if !self.0.token.is_empty() {
            headers.push(("x-amz-security-token", self.0.token.as_str()));
        }
        headers.push(("x-amz-target", "RekognitionService.DetectModerationLabels"));
        let who = authorize(
            &self.0.id,
            &self.0.secret,
            (region, "rekognition"),
            &headers,
            &body,
            how.now,
        );
        let mut all = vec![("authorization", who.as_str())];
        // The host is in the address.
        all.extend(headers.into_iter().filter(|h| h.0 != "host"));
        post(&format!("https://{host}/"), &all, body)
    }

    fn said_picture(&self, answer: &Response<Vec<u8>>) -> Answer {
        let value = match read(answer) {
            Ok(value) => value,
            Err(other) => return other,
        };
        if answer.status() != StatusCode::OK {
            return wrong(&value, answer);
        }
        let labels = find(&value, "ModerationLabels").is_some_and(Value::is_array);
        if !labels {
            return damaged();
        }
        let mut found = Vec::new();
        let mut whole = true;
        for result in list(&value, "ModerationLabels") {
            let (label, parent) = (text(result, "Name"), text(result, "ParentName"));
            let score = percent(result, "Confidence");
            whole &= !label.is_empty() && score.is_some();
            if label.is_empty() || score == Some(0.0) {
                continue;
            }
            found.push(Finding {
                kind: kind(&label).or_else(|| kind(&parent)).unwrap_or_default(),
                score,
                label: if parent.is_empty() {
                    label
                } else {
                    format!("{parent}/{label}")
                },
                ..Finding::default()
            });
        }
        judged(found, whole)
    }
}

fn wrong(value: &Value, answer: &Response<Vec<u8>>) -> Answer {
    // `com.amazonaws.rekognition#ThrottlingException` or without the first part; or in a header.
    let header = answer.headers().get("x-amzn-errortype");
    let header = header.and_then(|h| h.to_str().ok()).unwrap_or_default();
    let code = [
        text(value, "__type"),
        text(value, "Code"),
        header.to_owned(),
    ];
    let code = code.into_iter().find(|c| !c.is_empty()).unwrap_or_default();
    let code = code.rsplit('#').next().unwrap_or_default();
    let code = code.split(':').next().unwrap_or_default();
    let said = said(code, &(text(value, "message") + &text(value, "Message")));
    match code {
        // Everything else in the request is ours and always the same.
        "InvalidImageFormatException" | "ImageTooLargeException" | "InvalidParameterException" => {
            Answer::Unreadable(said)
        }
        "ProvisionedThroughputExceededException"
        | "ThrottlingException"
        | "InternalServerError"
        | "InternalFailure"
        | "RequestAbortedException"
        | "RequestTimeoutException"
        | "ServiceUnavailable" => Answer::Unknown(said),
        _ if down(answer) => Answer::Unknown(said),
        _ => Answer::Broken(said),
    }
}

/// The names of the first two levels of version 7, and those of the third that differ from what is above them.
fn kind(label: &str) -> Option<Kind> {
    Some(match label {
        "Explicit" | "Explicit Nudity" | "Explicit Sexual Activity" | "Sex Toys" => Kind::Sexual,
        "Non-Explicit Nudity of Intimate parts and Kissing"
        | "Non-Explicit Nudity"
        | "Obstructed Intimate Parts"
        | "Kissing on the Lips"
        | "Swimwear or Underwear"
        | "Female Swimwear or Underwear"
        | "Male Swimwear or Underwear" => Kind::Suggestive,
        "Violence" | "Graphic Violence" => Kind::Violence,
        "Weapons" => Kind::Weapons,
        "Self-Harm" => Kind::SelfHarm,
        "Visually Disturbing" | "Death and Emaciation" | "Crashes" => Kind::Shocking,
        "Drugs & Tobacco" | "Products" | "Drugs & Tobacco Paraphernalia & Use" => Kind::Drugs,
        "Smoking" | "Alcohol" | "Alcohol Use" | "Alcoholic Beverages" => Kind::Alcohol,
        "Rude Gestures" | "Middle Finger" => Kind::Abuse,
        "Gambling" => Kind::Gambling,
        "Hate Symbols" | "Nazi Party" | "White Supremacy" => Kind::Hate,
        "Extremist" => Kind::Extremism,
        _ => return None,
    })
}

/// `AWS4-HMAC-SHA256`; the headers in the order of their names.
fn authorize(
    id: &str,
    secret: &str,
    (region, service): (&str, &str),
    headers: &[(&str, &str)],
    body: &str,
    now: Timestamp,
) -> String {
    let lines: String = headers.iter().map(|(n, v)| format!("{n}:{v}\n")).collect();
    let names: Vec<&str> = headers.iter().map(|h| h.0).collect();
    let names = names.join(";");
    let whole = hash(&format!("POST\n/\n\n{lines}\n{names}\n{}", hash(body)));
    let day = now.strftime("%Y%m%d").to_string();
    let time = now.strftime("%Y%m%dT%H%M%SZ");
    let scope = format!("{day}/{region}/{service}/aws4_request");
    let message = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{whole}");
    let key = format!("AWS4{secret}");
    let parts = [day.as_str(), region, service, "aws4_request", &message];
    let signature = hex(&chain(key.as_bytes(), &parts));
    format!(
        "AWS4-HMAC-SHA256 Credential={id}/{scope}, SignedHeaders={names}, Signature={signature}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `post-vanilla` of the test suite that AWS published for its signature.
    #[test]
    fn signed_as_elsewhere() {
        let headers = [
            ("host", "example.amazonaws.com"),
            ("x-amz-date", "20150830T123600Z"),
        ];
        let now = Timestamp::from_second(1_440_938_160).unwrap_or_default();
        let secret = "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY";
        let place = ("us-east-1", "service");
        let who = authorize("AKIDEXAMPLE", secret, place, &headers, "", now);
        assert_eq!(
            who,
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, SignedHeaders=host;x-amz-date, Signature=5da7c1a2acd57cee7505fc6676e4e544621c30862966e37dddb68e92efbe5d6b"
        );
    }
}
