use http::{Request, Response, StatusCode};
use serde_json::{Value, json};

use crate::error::Error;
use crate::fit::Fit;
use crate::hex::{chain, hash, hex};
use crate::kind::{Act, Kind};
use crate::online::{Answer, Finding, How, Image, Piece, Provider};
use crate::wire::{
    FORM, address, check, damaged, down, find, form, frames, judged, key, list, now, percent,
    place, plain, post, read, said, text,
};

/// How many letters a text may have (字).
const LETTERS: usize = 2000;

/// What the console of Alibaba Cloud shows, and what you want.
#[derive(Clone, PartialEq, Eq)]
pub struct AliyunKeys {
    /// `AccessKey ID`, of a user with the right `AliyunYundunGreenWebFullAccess` only.
    pub id: String,
    /// `AccessKey Secret`.
    pub secret: String,
    /// Where it is judged: `cn-shanghai`, `cn-beijing`, `ap-southeast-1` (Singapore), `us-east-1` and others.
    pub region: String,
    /// The service for texts: `ugc_moderation_byllm_pro` in China, `ugc_moderation_byllm_cb` elsewhere, or `ugc_moderation_byllm_pro_cb` in Singapore.
    pub text: String,
    /// The service for pictures: `baselineCheck`, `profilePhotoCheck`, `postImageCheck` and others in China, `baselineCheck_cb` elsewhere.
    pub picture: String,
    /// How many stills it looks at in a moving picture, spread from its beginning to its end, and in how many parts it cuts a very long one: 1 to 100. Each is paid for. With 1 it sees the first still only.
    pub frames: u32,
}

impl Default for AliyunKeys {
    /// Shanghai, with the services for what users write and for any picture.
    fn default() -> Self {
        Self {
            id: String::new(),
            secret: String::new(),
            region: "cn-shanghai".to_owned(),
            text: "ugc_moderation_byllm_pro".to_owned(),
            picture: "baselineCheck".to_owned(),
            frames: 10,
        }
    }
}

/// Content Moderation by Alibaba Cloud (内容安全增强版).
#[derive(Clone)]
pub struct Aliyun(AliyunKeys);

impl std::fmt::Debug for Aliyun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Aliyun({})", self.0.region)
    }
}

impl Aliyun {
    /// With your keys.
    pub fn new(keys: &AliyunKeys) -> Result<Self, Error> {
        key(&keys.id, "id")?;
        key(&keys.secret, "secret")?;
        plain(&keys.region, "region")?;
        plain(&keys.text, "text")?;
        plain(&keys.picture, "picture")?;
        frames(keys.frames)?;
        Ok(Self(keys.clone()))
    }

    fn ask(
        &self,
        action: &str,
        service: &str,
        what: &Value,
        how: &How,
    ) -> Result<Request<Vec<u8>>, Error> {
        now(how)?;
        let fine = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
        if !(16..=64).contains(&how.random.len()) || !how.random.bytes().all(fine) {
            return Err(Error::BadField("random"));
        }
        let what = what.to_string();
        let body = form(&[("Service", service), ("ServiceParameters", &what)]);
        let host = format!("green-cip.{}.aliyuncs.com", self.0.region);
        let hash = hash(&body);
        let now = how.now.strftime("%Y-%m-%dT%H:%M:%SZ").to_string();
        let headers = [
            FORM,
            ("host", host.as_str()),
            ("x-acs-action", action),
            ("x-acs-content-sha256", hash.as_str()),
            ("x-acs-date", now.as_str()),
            ("x-acs-signature-nonce", how.random.as_str()),
            ("x-acs-version", "2022-03-02"),
        ];
        let who = authorize(&self.0.id, &self.0.secret, &headers, &hash);
        let mut all = vec![("authorization", who.as_str())];
        // The host is in the address.
        all.extend(headers.into_iter().filter(|h| h.0 != "host"));
        post(&format!("https://{host}/"), &all, body)
    }
}

impl Provider for Aliyun {
    fn name(&self) -> &'static str {
        "aliyun"
    }

    fn letters(&self) -> usize {
        LETTERS
    }

    fn fit(&self) -> Option<Fit> {
        None
    }

    fn ask_text(&self, piece: &Piece<'_>, how: &How) -> Result<Request<Vec<u8>>, Error> {
        check(piece, LETTERS)?;
        let what = json!({"content": piece.text});
        self.ask("TextModerationPlus", &self.0.text, &what, how)
    }

    fn said_text(&self, piece: &Piece<'_>, answer: &Response<Vec<u8>>) -> Answer {
        let value = match data(answer) {
            Ok(value) => value,
            Err(other) => return other,
        };
        findings(&value, |finding, result| {
            // The documents write it in two ways.
            for name in ["RiskWords", "Riskwords"] {
                let words = text(result, name);
                let words = words.split(',').filter(|w| !w.is_empty());
                finding.words.extend(words.map(str::to_owned));
            }
            for hit in list(result, "CustomizedHit") {
                let words = text(hit, "KeyWords") + &text(hit, "Keywords");
                let words = words.split(',').filter(|w| !w.is_empty());
                finding.words.extend(words.map(str::to_owned));
            }
            for spot in list(result, "RiskPositions") {
                let word = text(spot, "RiskWord");
                (finding.at).extend(place(piece, spot, ["StartPos", "EndPos"], &word));
            }
        })
    }

    fn ask_picture(&self, picture: &Image<'_>, how: &How) -> Result<Request<Vec<u8>>, Error> {
        let Image::At(at) = picture else {
            return Err(Error::NotOffered("file"));
        };
        address(at)?;
        let mut what = json!({"imageUrl": at});
        // Without it the first still counts only. If this were too few for the whole film, it takes larger steps by itself.
        if let Some(what) = what.as_object_mut().filter(|_| self.0.frames > 1) {
            what.insert("interval".to_owned(), 1.into());
            what.insert("maxFrameNum".to_owned(), self.0.frames.into());
        }
        self.ask("ImageModeration", &self.0.picture, &what, how)
    }

    fn said_picture(&self, answer: &Response<Vec<u8>>) -> Answer {
        let value = match data(answer) {
            Ok(value) => value,
            Err(other) => return other,
        };
        findings(&value, |_, _| {})
    }
}

/// What was judged, or why nothing was.
fn data(answer: &Response<Vec<u8>>) -> Result<Value, Answer> {
    let mut value = read(answer)?;
    let code = text(&value, "Code");
    if code == "200" && answer.status() == StatusCode::OK {
        return match value.get_mut("Data").map(Value::take) {
            Some(data) if data.is_object() => Ok(data),
            _ => Err(damaged()),
        };
    }
    let said = said(&code, &(text(&value, "Message") + &text(&value, "Msg")));
    Err(match code.as_str() {
        "" => damaged(),
        // Too large, or a format it does not know.
        "406" | "407" => Answer::Unreadable(said),
        // Too often, not fetched, fetched too slowly, out of time.
        "403" | "404" | "405" | "500" | "581" | "588" => Answer::Unknown(said),
        _ if down(answer) || code.starts_with("Throttling") => Answer::Unknown(said),
        _ => Answer::Broken(said),
    })
}

fn findings(data: &Value, more: impl Fn(&mut Finding, &Value)) -> Answer {
    let level = |value: &Value| match text(value, "RiskLevel").as_str() {
        "high" => Some(Act::Block),
        "medium" => Some(Act::Review),
        "low" | "none" => Some(Act::Pass),
        _ => None,
    };
    let overall = level(data);
    let mut found = Vec::new();
    let mut nothing = false;
    let results = find(data, "Result").is_some_and(Value::is_array);
    let mut whole = results;
    for result in list(data, "Result") {
        let label = text(result, "Label");
        if label.is_empty() {
            whole = false;
            continue;
        }
        if label.starts_with("nonLabel") {
            nothing = true;
            continue;
        }
        let mut finding = Finding {
            kind: kind(&label),
            score: percent(result, "Confidence"),
            advice: level(result).or(overall),
            label,
            ..Finding::default()
        };
        more(&mut finding, result);
        found.push(finding);
    }
    if found.is_empty() && overall > Some(Act::Pass) {
        found.push(Finding {
            advice: overall,
            label: text(data, "RiskLevel"),
            ..Finding::default()
        });
    }
    if found.is_empty() && !nothing && (!results || !whole) {
        return damaged();
    }
    judged(found, whole && (overall.is_some() || nothing))
}

/// Texts and pictures have names of their own; those of pictures may end in `_tii` (a text in it) and `_lib` (your own list).
fn kind(label: &str) -> Kind {
    let is = |begins: &[&str]| begins.iter().any(|b| label.starts_with(b));
    let has = |parts: &[&str]| parts.iter().any(|p| label.contains(p));
    if has(&["minor", "_child", "underage"]) {
        Kind::Minors
    } else if has(&["lgbtq", "orientation"]) {
        Kind::Topic
    } else if is(&["pornographic_"]) {
        Kind::Sexual
    } else if is(&["sexual_", "suggestiveContent", "PDA_"]) {
        Kind::Suggestive
    } else if has(&["suicide"]) {
        Kind::SelfHarm
    } else if has(&["discrimination", "racism"]) {
        Kind::Hate
    } else if has(&["weapon", "Weapon", "_gun", "nives", "explosion"]) {
        Kind::Weapons
    } else if has(&["extremis", "nazi", "unscList", "violent_incidents"]) {
        Kind::Extremism
    } else if is(&[
        "horrific",
        "violent_horrific",
        "object_carcrash",
        "object_flood",
    ]) {
        Kind::Shocking
    } else if is(&["violent", "violence", "contraband_act_threat"]) {
        Kind::Violence
    } else if has(&["_drug"]) {
        Kind::Drugs
    } else if has(&["_gambl"]) {
        Kind::Gambling
    } else if is(&["contraband", "fraud", "risk_"]) {
        Kind::Crime
    } else if is(&["political", "regional", "flag_country"]) {
        Kind::Politics
    } else if is(&[
        "religion",
        "inappropriate_religion",
        "inappropriate_superstition",
    ]) {
        Kind::Religion
    } else if is(&["inappropriate_profanity", "inappropriate_oral", "profanity"])
        || has(&["middleFinger"])
    {
        Kind::Abuse
    } else if has(&["_smoking", "_drinking"]) {
        Kind::Alcohol
    } else if is(&["inappropriate_nonsense", "quality_"]) {
        Kind::Nonsense
    } else if is(&["pt_", "ad_", "logo_"]) {
        Kind::Advertising
    } else if is(&["privacy"]) {
        Kind::Private
    } else {
        Kind::Other
    }
}

/// `ACS3-HMAC-SHA256`; the headers in the order of their names.
fn authorize(id: &str, secret: &str, headers: &[(&str, &str)], body: &str) -> String {
    let lines: String = headers.iter().map(|(n, v)| format!("{n}:{v}\n")).collect();
    let names: Vec<&str> = headers.iter().map(|h| h.0).collect();
    let names = names.join(";");
    let signature = signature(secret, &format!("POST\n/\n\n{lines}\n{names}\n{body}"));
    format!("ACS3-HMAC-SHA256 Credential={id},SignedHeaders={names},Signature={signature}")
}

fn signature(secret: &str, whole: &str) -> String {
    let message = format!("ACS3-HMAC-SHA256\n{}", hash(whole));
    hex(&chain(secret.as_bytes(), &[message.as_str()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example in the documentation of Alibaba Cloud, with its made-up keys.
    #[test]
    fn signed_as_elsewhere() {
        let nothing = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        let whole = format!(
            "POST\n/\nImageId=win2019_1809_x64_dtc_zh-cn_40G_alibase_20230811.vhd&RegionId=cn-shanghai\nhost:ecs.cn-shanghai.aliyuncs.com\nx-acs-action:RunInstances\nx-acs-content-sha256:{nothing}\nx-acs-date:2023-10-26T10:22:32Z\nx-acs-signature-nonce:3156853299f313e23d1673dc12e1703d\nx-acs-version:2014-05-26\n\nhost;x-acs-action;x-acs-content-sha256;x-acs-date;x-acs-signature-nonce;x-acs-version\n{nothing}"
        );
        assert_eq!(
            signature("YourAccessKeySecret", &whole),
            "06563a9e1b43f5dfe96b81484da74bceab24a1d853912eee15083a6f0f3283c0"
        );
    }
}
