//! From everything that was found to what to do.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::error::Error;
use crate::kind::{Act, Kind};
#[cfg(feature = "online")]
use crate::online::Answer;
use crate::signs::{Sign, SignKind};
use crate::words::Hit;

/// More than any score: never.
const NEVER: f64 = 2.0;

/// What to do with what was found. [`Rules::default`] is a careful beginning; try it with your own texts and pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    scores: BTreeMap<Kind, (f64, f64)>,
    labels: BTreeMap<String, Act>,
    /// Whether the advice of a service counts, if it gives any, and not its score. Alibaba Cloud and Tencent Cloud give one, by the settings in their console.
    pub advice: bool,
    /// For a web address.
    pub link: Act,
    /// For an e-mail address.
    pub mail: Act,
    /// For a long number.
    pub number: Act,
    /// For the same again and again.
    pub repeat: Act,
    /// The most for a sign that is not sure.
    pub unsure: Act,
    /// For a picture the service cannot read.
    pub unreadable: Act,
    /// For when a service is broken, does not say, or says only half.
    pub silent: Act,
}

impl Default for Rules {
    fn default() -> Self {
        let scores = Kind::ALL.iter().map(|kind| {
            let from = match kind {
                Kind::Topic => (NEVER, NEVER),
                // Somebody may need help, and a person should see it.
                Kind::SelfHarm => (0.4, NEVER),
                Kind::Suggestive
                | Kind::Alcohol
                | Kind::Politics
                | Kind::Religion
                | Kind::Advertising
                | Kind::Private
                | Kind::Nonsense
                | Kind::Other => (0.7, NEVER),
                _ => (0.5, 0.85),
            };
            (*kind, from)
        });
        Self {
            scores: scores.collect(),
            labels: BTreeMap::new(),
            advice: true,
            link: Act::Review,
            mail: Act::Review,
            number: Act::Review,
            repeat: Act::Review,
            unsure: Act::Pass,
            unreadable: Act::Review,
            silent: Act::Review,
        }
    }
}

/// Something that was refused or allowed before, and is nearly the same as this. You look for it with a fingerprint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// What a person decided then.
    pub act: Act,
    /// What it was about.
    pub kind: Kind,
    /// Your name for it, for the one who looks at this.
    pub name: String,
}

/// Everything that is known about one text or picture, or about all parts of one post.
#[derive(Clone, Copy, Debug, Default)]
pub struct Case<'a> {
    /// From [`Words::find`](crate::Words::find).
    pub words: &'a [Hit<'a>],
    /// From [`Signs::find`](crate::Signs::find).
    pub signs: &'a [Sign],
    /// What was seen before.
    pub seen: &'a [Seen],
    /// What the services said: one answer for each piece and each picture. Put in [`Answer::none`] if none came.
    #[cfg(feature = "online")]
    pub answers: &'a [Answer],
}

/// What to do, and why.
#[derive(Clone, Debug, PartialEq)]
#[must_use = "it says whether it may be shown"]
pub struct Verdict {
    /// The strictest of all.
    pub act: Act,
    /// The weightiest first. Empty if it may be shown.
    pub reasons: Vec<Reason>,
}

/// Why something is not simply shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Reason {
    /// What this alone would mean.
    pub act: Act,
    /// What it is about.
    pub kind: Kind,
    /// Where it is from.
    pub from: Source,
    /// The word, the address, the label of the service, or its error.
    pub what: String,
    /// How sure the service is.
    pub score: Option<f64>,
    /// Where it stands: bytes of the text.
    pub at: Vec<Range<usize>>,
}

/// Where a reason is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// It was seen before.
    Seen,
    /// Your words.
    Words,
    /// A service.
    Service,
    /// Signs of advertising.
    Signs,
    /// A service that did not judge it, or not all of it.
    Trouble,
}

impl Source {
    /// What it is called: never changes once published.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Seen => "seen",
            Self::Words => "words",
            Self::Service => "service",
            Self::Signs => "signs",
            Self::Trouble => "trouble",
        }
    }
}

impl Rules {
    /// From which score of a service on a person looks at it, and from which on it is not shown: more than 0, up to 1; more than 1 is never.
    pub fn score(&mut self, kind: Kind, review: f64, block: f64) -> Result<(), Error> {
        if !(review > 0.0 && block > 0.0) {
            return Err(Error::BadField("score"));
        }
        self.scores.insert(kind, (review, block));
        Ok(())
    }

    /// What to do with one label of a service, whatever its score and advice: `pt_qrCode`, `Terror/Knife`.
    pub fn label(&mut self, label: impl Into<String>, act: Act) {
        self.labels.insert(label.into(), act);
    }

    /// What to do. The strictest wins.
    pub fn decide(&self, case: &Case<'_>) -> Verdict {
        let mut reasons: Vec<Reason> = Vec::new();
        for seen in case.seen {
            reasons.push(Reason {
                act: seen.act,
                kind: seen.kind,
                from: Source::Seen,
                what: seen.name.clone(),
                score: None,
                at: Vec::new(),
            });
        }
        for hit in case.words {
            reasons.push(Reason {
                act: hit.act,
                kind: hit.word.kind,
                from: Source::Words,
                what: hit.word.text.clone(),
                score: None,
                at: vec![hit.at.clone()],
            });
        }
        for sign in case.signs {
            let act = match sign.kind {
                SignKind::Link => self.link,
                SignKind::Mail => self.mail,
                SignKind::Number => self.number,
                SignKind::Repeat => self.repeat,
            };
            reasons.push(Reason {
                act: if sign.sure { act } else { act.min(self.unsure) },
                kind: match sign.kind {
                    SignKind::Repeat => Kind::Nonsense,
                    _ => Kind::Advertising,
                },
                from: Source::Signs,
                what: sign.plain.clone(),
                score: None,
                at: vec![sign.at.clone()],
            });
        }
        #[cfg(feature = "online")]
        for answer in case.answers {
            self.answer(answer, &mut reasons);
        }
        reasons.retain(|r| r.act > Act::Pass);
        reasons.sort_by(|a, b| {
            // What has no score was not guessed.
            let score = |r: &Reason| r.score.map_or(1.0, number);
            (b.act.cmp(&a.act))
                .then(score(b).total_cmp(&score(a)))
                .then(a.from.cmp(&b.from))
                .then_with(|| a.what.cmp(&b.what))
        });
        // Two pieces of a text have some letters in common; and a word may stand there twice.
        let mut out: Vec<Reason> = Vec::new();
        let mut known: BTreeMap<(Act, Kind, Source, String), usize> = BTreeMap::new();
        for reason in reasons {
            let key = (reason.act, reason.kind, reason.from, reason.what.clone());
            match known.get(&key).and_then(|i| out.get_mut(*i)) {
                Some(same) => same.at.extend(reason.at),
                None => {
                    known.insert(key, out.len());
                    out.push(reason);
                }
            }
        }
        for reason in &mut out {
            reason.at.sort_by_key(|at| (at.start, at.end));
            reason.at.dedup();
        }
        Verdict {
            act: out.first().map_or(Act::Pass, |r| r.act),
            reasons: out,
        }
    }

    #[cfg(feature = "online")]
    fn answer(&self, answer: &Answer, reasons: &mut Vec<Reason>) {
        let (act, said) = match answer {
            Answer::Judged(_) => (Act::Pass, None),
            Answer::Half(_, said) | Answer::Broken(said) | Answer::Unknown(said) => {
                (self.silent, Some(said))
            }
            Answer::Unreadable(said) => (self.unreadable, Some(said)),
        };
        reasons.extend(said.map(|said| Reason {
            act,
            kind: Kind::Other,
            from: Source::Trouble,
            what: said.code.clone(),
            score: None,
            at: Vec::new(),
        }));
        for finding in answer.findings() {
            let by_score = |score: f64| {
                let score = number(score);
                let (review, block) = self
                    .scores
                    .get(&finding.kind)
                    .copied()
                    .unwrap_or((NEVER, NEVER));
                if score >= block {
                    Act::Block
                } else if score >= review {
                    Act::Review
                } else {
                    Act::Pass
                }
            };
            let act = match (
                self.labels.get(&finding.label),
                finding.advice,
                finding.score,
            ) {
                (Some(act), ..) => *act,
                (None, Some(advice), _) if self.advice => advice,
                (None, _, Some(score)) => by_score(score),
                // It found something and does not say how sure it is.
                (None, advice, None) => advice.unwrap_or(Act::Review),
            };
            reasons.push(Reason {
                act,
                kind: finding.kind,
                from: Source::Service,
                what: finding.label.clone(),
                score: finding.score,
                at: finding.at.clone(),
            });
        }
    }
}

/// What is not a number counts as the highest score.
fn number(score: f64) -> f64 {
    if score.is_nan() { 1.0 } else { score }
}
