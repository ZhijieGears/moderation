use moderation::{Act, Case, Error, Kind, Rules, Seen, Signs, Source, Word, Words};

#[test]
fn nothing_known() {
    let verdict = Rules::default().decide(&Case::default());
    assert_eq!((verdict.act, verdict.reasons.len()), (Act::Pass, 0));
}

#[test]
fn the_strictest_wins() {
    let words = Words::new([
        Word::new("badword", Kind::Abuse, Act::Block),
        Word::new("odd", Kind::Other, Act::Review),
    ])
    .unwrap();
    let text = "odd, badword, badword, example.com";
    let (hits, signs) = (
        words.find(text).unwrap(),
        Signs::default().find(text).unwrap(),
    );
    let seen = [Seen {
        act: Act::Review,
        kind: Kind::Crime,
        name: "post 7".to_owned(),
    }];
    let mut case = Case::default();
    (case.words, case.signs, case.seen) = (&hits, &signs, &seen);
    let verdict = Rules::default().decide(&case);
    assert_eq!(verdict.act, Act::Block);
    let short: Vec<_> = verdict
        .reasons
        .iter()
        .map(|r| (r.act, r.from, r.what.as_str(), r.at.len()))
        .collect();
    assert_eq!(
        short,
        [
            (Act::Block, Source::Words, "badword", 2),
            (Act::Review, Source::Seen, "post 7", 0),
            (Act::Review, Source::Words, "odd", 1),
            (Act::Review, Source::Signs, "example.com", 1),
        ]
    );
    assert_eq!(verdict.reasons[0].from.code(), "words");
}

#[test]
fn signs_by_choice() {
    let signs = Signs::default()
        .find("node.js, example.com, me@example.com, 12345678, aaaaaaaaaaaaaaa")
        .unwrap();
    let case = Case {
        signs: &signs,
        ..Case::default()
    };
    let mut rules = Rules::default();
    rules.mail = Act::Block;
    rules.number = Act::Pass;
    let short = |rules: &Rules| -> Vec<_> {
        let reasons = rules.decide(&case).reasons;
        reasons
            .iter()
            .map(|r| (r.act, r.kind, r.what.clone()))
            .collect()
    };
    let known = [
        (Act::Block, Kind::Advertising, "me@example.com".to_owned()),
        (Act::Review, Kind::Nonsense, "a".to_owned()),
        (Act::Review, Kind::Advertising, "example.com".to_owned()),
    ];
    assert_eq!(short(&rules), known);
    rules.unsure = Act::Review;
    assert_eq!(short(&rules).len(), 4);
}

#[test]
fn bad_scores() {
    let mut rules = Rules::default();
    assert_eq!(rules.score(Kind::Hate, 0.5, 0.9), Ok(()));
    for (review, block) in [(0.0, 1.0), (0.5, -1.0), (f64::NAN, 1.0)] {
        assert_eq!(
            rules.score(Kind::Hate, review, block),
            Err(Error::BadField("score"))
        );
    }
}

#[test]
fn names() {
    for kind in Kind::ALL {
        assert_eq!(kind.code().parse::<Kind>(), Ok(*kind));
    }
    for act in [Act::Pass, Act::Review, Act::Block] {
        assert_eq!(act.code().parse(), Ok(act));
    }
    assert_eq!("no".parse::<Act>(), Err(Error::BadField("act")));
    assert_eq!("nothing".parse::<Kind>(), Err(Error::BadField("kind")));
    assert_eq!(
        [Act::Pass, Act::Review, Act::Block].map(|a| a.code()),
        ["pass", "review", "block"]
    );
    let errors = [
        Error::BadKey("x"),
        Error::BadField("x"),
        Error::BadPicture("x"),
        Error::TooMuch("x"),
        Error::NotOffered("x"),
    ];
    assert_eq!(
        errors.map(|e| e.code()),
        [
            "bad_key",
            "bad_field",
            "bad_picture",
            "too_much",
            "not_offered"
        ]
    );
}

#[cfg(feature = "online")]
mod online {
    use super::*;
    use moderation::{Answer, Finding, Said};

    fn found(kind: Kind, score: f64, advice: Option<Act>, label: &str) -> Finding {
        Finding {
            kind,
            score: Some(score),
            advice,
            label: label.to_owned(),
            ..Finding::default()
        }
    }

    fn act(rules: &Rules, answer: Answer) -> Act {
        rules
            .decide(&Case {
                answers: &[answer],
                ..Case::default()
            })
            .act
    }

    #[test]
    fn scores() {
        let mut rules = Rules::default();
        let of = |rules: &Rules, kind, score| {
            act(rules, Answer::Judged(vec![found(kind, score, None, "x")]))
        };
        assert_eq!(of(&rules, Kind::Sexual, 0.4), Act::Pass);
        assert_eq!(of(&rules, Kind::Sexual, 0.5), Act::Review);
        assert_eq!(of(&rules, Kind::Sexual, 0.9), Act::Block);
        assert_eq!(of(&rules, Kind::SelfHarm, 1.0), Act::Review);
        assert_eq!(of(&rules, Kind::Topic, 1.0), Act::Pass);
        // Not a number: the worst is assumed.
        for nan in [f64::NAN, -f64::NAN] {
            assert_eq!(of(&rules, Kind::Sexual, nan), Act::Block);
            assert_eq!(of(&rules, Kind::SelfHarm, nan), Act::Review);
        }
        rules.score(Kind::Topic, 0.1, 0.2).unwrap();
        assert_eq!(of(&rules, Kind::Topic, 1.0), Act::Block);
        rules.label("x", Act::Pass);
        assert_eq!(of(&rules, Kind::Sexual, 1.0), Act::Pass);
    }

    #[test]
    fn advice_or_score() {
        let mut rules = Rules::default();
        let low = Answer::Judged(vec![found(Kind::Hate, 0.9, Some(Act::Pass), "x")]);
        assert_eq!(act(&rules, low.clone()), Act::Pass);
        rules.advice = false;
        assert_eq!(act(&rules, low), Act::Block);
        let mut bare = found(Kind::Hate, 0.0, None, "x");
        bare.score = None;
        assert_eq!(act(&rules, Answer::Judged(vec![bare])), Act::Review);
    }

    #[test]
    fn a_service_that_does_not_say() {
        let mut rules = Rules::default();
        let said = Said {
            code: "x".to_owned(),
            text: String::new(),
        };
        for answer in [
            Answer::none(),
            Answer::Broken(said.clone()),
            Answer::Half(vec![], said.clone()),
            Answer::Unreadable(said.clone()),
        ] {
            assert_eq!(act(&rules, answer), Act::Review);
        }
        assert_eq!(act(&rules, Answer::Judged(vec![])), Act::Pass);
        rules.silent = Act::Pass;
        rules.unreadable = Act::Block;
        assert_eq!(act(&rules, Answer::none()), Act::Pass);
        assert_eq!(act(&rules, Answer::Unreadable(said.clone())), Act::Block);
        // What it did find counts all the same.
        let half = Answer::Half(vec![found(Kind::Sexual, 0.9, None, "x")], said);
        let verdict = rules.decide(&Case {
            answers: &[half],
            ..Case::default()
        });
        assert_eq!((verdict.act, verdict.reasons.len()), (Act::Block, 1));
        assert_eq!(verdict.reasons[0].from, Source::Service);
    }

    #[test]
    fn two_pieces_with_the_same() {
        let one = Finding {
            at: vec![std::ops::Range { start: 5, end: 9 }],
            ..found(Kind::Hate, 0.9, None, "x")
        };
        let two = Finding {
            at: vec![5..9, 20..24],
            ..one.clone()
        };
        let answers = [Answer::Judged(vec![one]), Answer::Judged(vec![two])];
        let verdict = Rules::default().decide(&Case {
            answers: &answers,
            ..Case::default()
        });
        assert_eq!(verdict.reasons.len(), 1);
        assert_eq!(verdict.reasons[0].at, [5..9, 20..24]);
    }
}
