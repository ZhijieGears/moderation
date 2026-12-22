use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use http::{Request, Response};
use jiff::Timestamp;
use serde_json::{Map, Value};

use crate::error::Error;
use crate::fit::Fit;
use crate::hex::{chain, hash, hex};
use crate::kind::{Act, Kind};
use crate::online::{Answer, Finding, How, Image, Piece, Provider};
use crate::wire::{
    JSON, address, advice, check, damaged, down, file, find, frames, judged, key, list, now,
    percent, place, plain, post, read, said, text, texts,
};

/// How many letters a text may have (以Unicode编码计量).
const LETTERS: usize = 10_000;
/// In Base64 it must stay below 10 MB, and so must the whole request.
const BYTES: usize = 7_000_000;

/// What the console of Tencent Cloud shows, and what you want.
#[derive(Clone, PartialEq, Eq)]
pub struct TencentKeys {
    /// `SecretId`, of a user who may do nothing but this.
    pub id: String,
    /// `SecretKey`.
    pub secret: String,
    /// Where it is judged: `ap-guangzhou`, `ap-shanghai`, `ap-singapore` and others.
    pub region: String,
    /// The rules for texts that you made in the console (`BizType`); empty for theirs.
    pub text: String,
    /// The rules for pictures (`BizType`); empty for theirs.
    pub picture: String,
    /// How many stills it looks at in a moving picture, every fifth from its beginning on: 1 to 100. Each may be paid for. With 1 it sees the first still only.
    pub frames: u32,
}

impl Default for TencentKeys {
    /// Guangzhou, with the rules of Tencent.
    fn default() -> Self {
        Self {
            id: String::new(),
            secret: String::new(),
            region: "ap-guangzhou".to_owned(),
            text: String::new(),
            picture: String::new(),
            frames: 5,
        }
    }
}

/// Text and Image Moderation by Tencent Cloud (内容安全).
#[derive(Clone)]
pub struct Tencent(TencentKeys);

impl std::fmt::Debug for Tencent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Tencent({})", self.0.region)
    }
}

impl Tencent {
    /// With your keys.
    pub fn new(keys: &TencentKeys) -> Result<Self, Error> {
        key(&keys.id, "id")?;
        key(&keys.secret, "secret")?;
        plain(&keys.region, "region")?;
        for (rules, name) in [(&keys.text, "text"), (&keys.picture, "picture")] {
            if !rules.is_empty() {
                plain(rules, name)?;
            }
        }
        frames(keys.frames)?;
        Ok(Self(keys.clone()))
    }

    fn ask(
        &self,
        service: &str,
        action: &str,
        rules: &str,
        mut body: Map<String, Value>,
        how: &How,
    ) -> Result<Request<Vec<u8>>, Error> {
        now(how)?;
        if !rules.is_empty() {
            body.insert("BizType".to_owned(), rules.into());
        }
        let body = Value::from(body).to_string();
        let host = format!("{service}.tencentcloudapi.com");
        let who = authorize(&self.0.id, &self.0.secret, &host, service, &body, how.now);
        let now = how.now.as_second().to_string();
        let headers = [
            ("authorization", who.as_str()),
            JSON,
            ("x-tc-action", action),
            ("x-tc-region", self.0.region.as_str()),
            ("x-tc-timestamp", now.as_str()),
            ("x-tc-version", "2020-12-29"),
        ];
        post(&format!("https://{host}/"), &headers, body)
    }
}

impl Provider for Tencent {
    fn name(&self) -> &'static str {
        "tencent"
    }

    fn letters(&self) -> usize {
        LETTERS
    }

    fn fit(&self) -> Option<Fit> {
        Some(Fit {
            most: 9999,
            least: 51,
            bytes: BYTES,
        })
    }

    fn ask_text(&self, piece: &Piece<'_>, how: &How) -> Result<Request<Vec<u8>>, Error> {
        check(piece, LETTERS)?;
        let what = Map::from_iter([("Content".to_owned(), STANDARD.encode(piece.text).into())]);
        self.ask("tms", "TextModeration", &self.0.text, what, how)
    }

    fn said_text(&self, piece: &Piece<'_>, answer: &Response<Vec<u8>>) -> Answer {
        findings(answer, &["DetailResults"], |finding, result| {
            finding.words = texts(result, "Keywords");
            for hit in list(result, "HitInfos") {
                let word = text(hit, "Keyword");
                for spot in list(hit, "Positions") {
                    (finding.at).extend(place(piece, spot, ["Start", "End"], &word));
                }
            }
            // What stands there may be one word in several places.
            for hit in list(result, "HitSnippetInfos") {
                let snippet = Some(text(hit, "Snippet"));
                let snippet = snippet.filter(|s| !s.is_empty() && !finding.words.contains(s));
                finding.words.extend(snippet);
                for spot in list(hit, "Positions") {
                    (finding.at).extend(place(piece, spot, ["Start", "End"], ""));
                }
            }
            finding.at.sort_by_key(|at| (at.start, at.end));
            finding.at.dedup();
        })
    }

    fn ask_picture(&self, picture: &Image<'_>, how: &How) -> Result<Request<Vec<u8>>, Error> {
        let (name, value) = match picture {
            Image::File(bytes) => {
                file(bytes, BYTES)?;
                ("FileContent", STANDARD.encode(bytes))
            }
            Image::At(at) => {
                address(at)?;
                ("FileUrl", (*at).to_owned())
            }
        };
        let mut what = Map::from_iter([(name.to_owned(), value.into())]);
        // One page says that this is what it does by itself, another that it sees the first still only.
        if self.0.frames > 1 {
            what.insert("Interval".to_owned(), 5.into());
            what.insert("MaxFrames".to_owned(), self.0.frames.into());
        }
        self.ask("ims", "ImageModeration", &self.0.picture, what, how)
    }

    fn said_picture(&self, answer: &Response<Vec<u8>>) -> Answer {
        let lists = ["LabelResults", "ObjectResults", "OcrResults", "LibResults"];
        findings(answer, &lists, |finding, result| {
            finding.words = texts(result, "Names");
            finding
                .words
                .extend(Some(text(result, "Text")).filter(|t| !t.is_empty()));
        })
    }
}

fn findings(
    answer: &Response<Vec<u8>>,
    lists: &[&str],
    more: impl Fn(&mut Finding, &Value),
) -> Answer {
    let value = match read(answer) {
        Ok(value) => value,
        Err(other) => return other,
    };
    if find(&value, "Response/Error").is_some() {
        return wrong(&value, down(answer));
    }
    let Some(value) = find(&value, "Response") else {
        return damaged();
    };
    let Some(overall) = advice(value, "Suggestion") else {
        return damaged();
    };
    let mut found: Vec<Finding> = Vec::new();
    let result = |result: &Value| {
        let label = find(result, "Label").is_some_and(Value::is_string);
        label && advice(result, "Suggestion").is_some()
    };
    let whole = lists.iter().all(|name| match value.get(*name) {
        None | Some(Value::Null) => true,
        Some(list) => list.as_array().is_some_and(|all| all.iter().all(result)),
    });
    for result in lists.iter().flat_map(|name| list(value, name)) {
        if let Some(mut finding) = finding(result) {
            more(&mut finding, result);
            found.push(finding);
        }
    }
    // The worst of all stands at the top, too; more than that there may be nothing.
    if !found.iter().any(|f| f.advice >= Some(overall)) && overall > Act::Pass {
        let mut worst = finding(value).unwrap_or_default();
        more(&mut worst, value);
        worst.advice = Some(overall);
        found.push(worst);
    }
    judged(found, whole)
}

fn finding(result: &Value) -> Option<Finding> {
    let (label, fine) = (text(result, "Label"), text(result, "SubLabel"));
    let score = percent(result, "Score");
    let advice = advice(result, "Suggestion");
    let nothing = matches!(advice, None | Some(Act::Pass)) && score.unwrap_or(0.0) == 0.0;
    if nothing || (label == "Normal" && advice == Some(Act::Pass)) {
        return None;
    }
    Some(Finding {
        kind: kind(&label, &fine),
        score,
        advice,
        label: if fine.is_empty() {
            label
        } else {
            format!("{label}/{fine}")
        },
        ..Finding::default()
    })
}

/// The documents name some of the labels only: the first ones are known from the examples.
fn kind(label: &str, fine: &str) -> Kind {
    match (label, fine) {
        ("Illegal", "Drug") => Kind::Drugs,
        ("Illegal", "Gamble" | "Gambling") => Kind::Gambling,
        ("Terror", "Knife" | "Gun" | "Guns" | "Weapon") => Kind::Weapons,
        ("Porn", _) => Kind::Sexual,
        ("Sexy", _) => Kind::Suggestive,
        ("Teenager", _) => Kind::Minors,
        ("Terror", _) => Kind::Extremism,
        ("Illegal", _) => Kind::Crime,
        ("Polity", _) => Kind::Politics,
        ("Abuse", _) => Kind::Abuse,
        ("Ad", _) => Kind::Advertising,
        _ => Kind::Other,
    }
}

fn wrong(value: &Value, down: bool) -> Answer {
    let code = text(value, "Response/Error/Code");
    let said = said(&code, &text(value, "Response/Error/Message"));
    let begins = |codes: &[&str]| codes.iter().any(|c| code.starts_with(c));
    // Too long and thin, too small, no picture at all.
    if ["Image", "FileContent"].iter().any(|p| code.contains(p))
        && !code.contains("Download")
        && !code.contains("ErrFileContent")
    {
        Answer::Unreadable(said)
    } else if down
        || begins(&[
            "FailedOperation",
            "InternalError",
            "LimitExceeded",
            "RequestLimitExceeded",
            "ResourceInUse",
            "ResourceInsufficient",
            "ResourceUnavailable",
        ])
    {
        Answer::Unknown(said)
    } else {
        Answer::Broken(said)
    }
}

/// `TC3-HMAC-SHA256`.
fn authorize(
    id: &str,
    secret: &str,
    host: &str,
    service: &str,
    body: &str,
    now: Timestamp,
) -> String {
    let whole = format!(
        "POST\n/\n\ncontent-type:application/json; charset=utf-8\nhost:{host}\n\ncontent-type;host\n{}",
        hash(body)
    );
    let day = now.strftime("%Y-%m-%d").to_string();
    let scope = format!("{day}/{service}/tc3_request");
    let message = format!(
        "TC3-HMAC-SHA256\n{}\n{scope}\n{}",
        now.as_second(),
        hash(&whole)
    );
    let key = format!("TC3{secret}");
    let signature = chain(key.as_bytes(), &[&day, service, "tc3_request", &message]);
    format!(
        "TC3-HMAC-SHA256 Credential={id}/{scope}, SignedHeaders=content-type;host, Signature={}",
        hex(&signature)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example in the documentation of Tencent Cloud, which signs with `id` and `secret` here.
    #[test]
    fn signed_as_elsewhere() {
        let body = r#"{"Limit": 1, "Filters": [{"Values": ["\u672a\u547d\u540d"], "Name": "instance-name"}]}"#;
        let now = Timestamp::from_second(1_551_113_065).unwrap_or_default();
        let who = authorize("id", "secret", "cvm.tencentcloudapi.com", "cvm", body, now);
        assert!(
            who.ends_with(
                "Signature=34f8bf8d09d5c545c8f872f269503b9c6b2256e837598fc47b341ab9692dd2e1"
            ),
            "{who}"
        );
    }
}
