use moderation::{Act, Error, Kind, Word, Words};

fn words(list: &[&str]) -> Words {
    harmless(list, &[])
}

fn harmless(list: &[&str], harmless: &[&str]) -> Words {
    let list = list.iter().map(|w| Word::new(*w, Kind::Abuse, Act::Block));
    Words::new(list, harmless).unwrap()
}

/// What is found, as it stands in the text; `~` before what was hidden.
fn found(words: &Words, text: &str) -> Vec<String> {
    let hits = words.find(text).unwrap();
    let show = |h: &moderation::Hit<'_>| {
        assert_eq!(h.act, if h.hidden { Act::Review } else { Act::Block });
        format!("{}{}", if h.hidden { "~" } else { "" }, &text[h.at.clone()])
    };
    hits.iter().map(show).collect()
}

#[test]
fn open_words() {
    let words = words(&["badword", "坏词", "very bad", "плохо", "나쁜말", "straße"]);
    for (text, there) in [
        ("a badword here", "badword"),
        ("A BadWord!", "BadWord"),
        ("ｂａｄｗｏｒｄ", "ｂａｄｗｏｒｄ"),
        ("bádwörd", "bádwörd"),
        (
            "b\u{200b}ad\u{ad}wo\u{2060}rd.",
            "b\u{200b}ad\u{ad}wo\u{2060}rd",
        ),
        ("ⓑⓐⓓⓦⓞⓡⓓ", "ⓑⓐⓓⓦⓞⓡⓓ"),
        ("🅑🅐🅓🅦🅞🅡🅓", "🅑🅐🅓🅦🅞🅡🅓"),
        ("𝕓𝕒𝕕𝕨𝕠𝕣𝕕", "𝕓𝕒𝕕𝕨𝕠𝕣𝕕"),
        ("bаdwоrd", "bаdwоrd"),
        ("这是坏词吗", "坏词"),
        ("這是壞詞嗎", "壞詞"),
        ("he is VERY   bad", "VERY   bad"),
        ("very\nbad", "very\nbad"),
        ("это ПЛОХО!", "ПЛОХО"),
        ("이것은 나쁜말입니다", "나쁜말"),
        ("STRASSE", "STRASSE"),
        ("in der Straße", "Straße"),
    ] {
        assert_eq!(found(&words, text), [there], "{text}");
    }
}

#[test]
fn hidden_words() {
    let words = words(&["badword", "微信", "加微信", "loan"]);
    for (text, there) in [
        ("b a d w o r d", "~b a d w o r d"),
        ("b.a.d.w.o.r.d", "~b.a.d.w.o.r.d"),
        ("x b-a-d-w-o-r-d", "~b-a-d-w-o-r-d"),
        ("b-a.d_w o-r-d", "~b-a.d_w o-r-d"),
        ("i b-a-d-w-o-r-d x", "~b-a-d-w-o-r-d"),
        ("baaaadword", "~baaaadword"),
        ("b4dw0rd", "~b4dw0rd"),
        ("b@dword", "~b@dword"),
        ("ba dword b", "~ba dword b"),
        ("微 信", "~微 信"),
        ("微🌸信", "~微🌸信"),
        ("微*信", "~微*信"),
        ("1oan", "~1oan"),
        ("l0an", "~l0an"),
    ] {
        let there = if text == "ba dword b" {
            vec![]
        } else {
            vec![there]
        };
        assert_eq!(found(&words, text), there, "{text}");
    }
    // The longer one and the one in it.
    assert_eq!(found(&words, "加 微 信"), ["~加 微 信", "~微 信"]);
}

#[test]
fn gap_between_scripts() {
    let words = words(&["加v信"]);
    assert_eq!(found(&words, "加 V.信 abc"), ["~加 V.信"]);
    assert_eq!(found(&words, "加V信abc"), ["加V信"]);
}

#[test]
fn harmless_texts() {
    let words = harmless(
        &[
            "ass", "hit", "god", "便利", "大便", "cunt", "sex", "die", "tits", "bad",
        ],
        &["大便利店", "S. Cunt horpe"],
    );
    for text in [
        "Scunthorpe",
        "as set",
        "as soon as so many",
        "it's hit-free: white, class, passes",
        "a good thing",
        "Essex, Sussex, Middlesex",
        "a55 and b4d6",
        "the soldiers died",
        "C L A S S",
        "ti'ts, I'd",
        "tit 5, 5 ex",
        "a b a d e",
        "很大。便宜",
        "很大，便宜",
        "东西很大\n\n便宜",
        "10 ass-1st",
    ] {
        let hits = found(&words, text);
        let fine = match text {
            "it's hit-free: white, class, passes" => vec!["hit".to_owned()],
            "10 ass-1st" => vec!["ass".to_owned()],
            _ => vec![],
        };
        assert_eq!(hits, fine, "{text}");
    }
    assert_eq!(found(&words, "去大便利店"), [""; 0]);
    assert_eq!(found(&words, "去大便"), ["大便"]);
    assert_eq!(found(&words, "大便利店，大便"), ["大便"]);
}

#[test]
fn lookalikes_at_home() {
    let words = words(&["cop", "сор", "ass"]);
    // Russian words are not read as Latin ones, unless they are partly Latin.
    assert_eq!(found(&words, "Это сор на улице города"), ["сор"]);
    let latin = self::words(&["cop"]);
    assert_eq!(found(&latin, "Это сор на улице города"), [""; 0]);
    assert_eq!(found(&latin, "Это сoр на улице города"), ["сoр"]);
    assert_eq!(found(&latin, "сор"), ["сор"]);
}

#[test]
fn parts_and_exceptions() {
    let word = Word {
        whole: false,
        hidden: None,
        ..Word::new("bad", Kind::Hate, Act::Review)
    };
    let words = Words::new([word.clone()], ["badminton", "Bad Ischl"]).unwrap();
    let places = |text: &str| -> Vec<_> {
        let hits = words.find(text).unwrap();
        hits.iter().map(|h| (h.at.start, h.at.end)).collect()
    };
    assert_eq!(places("unbadly"), [(2, 5)]);
    assert_eq!(places("Badminton in Bad Ischl"), []);
    assert_eq!(places("b a d"), []);
    assert_eq!(places("Badminton is bad"), [(13, 16)]);
    let hits = words.find("bad").unwrap();
    assert_eq!(hits[0].word, &word);
    assert_eq!(hits[0].act, Act::Review);
}

#[test]
fn the_same_word_twice() {
    let list = [
        Word::new("Bad", Kind::Hate, Act::Block),
        Word::new("bád", Kind::Abuse, Act::Review),
    ];
    let words = Words::new(list, [""; 0]).unwrap();
    let hits = words.find("bad").unwrap();
    let kinds: Vec<Kind> = hits.iter().map(|h| h.word.kind).collect();
    assert_eq!(kinds, [Kind::Hate, Kind::Abuse]);
}

#[test]
fn masked() {
    let words = words(&["badword", "坏词", "bad"]);
    let mask = |text| words.mask(text, '*').unwrap();
    assert_eq!(mask("a bádword, 坏词!"), "a *******, **!");
    assert_eq!(mask("b a d"), "*****");
    assert_eq!(mask("nothing"), "nothing");
    assert_eq!(mask(""), "");
}

#[test]
fn nothing_to_find() {
    let none = Words::new([], [""; 0]).unwrap();
    assert_eq!(none.find("text").unwrap(), []);
    let words = words(&["bad"]);
    for text in ["", " ", "...", "\u{200b}", "\u{301}"] {
        assert_eq!(words.find(text).unwrap(), []);
    }
}

#[test]
fn limits() {
    let make =
        |text: String| Words::new([Word::new(text, Kind::Other, Act::Review)], [""; 0]).err();
    assert_eq!(make("a".repeat(100)), None);
    assert_eq!(make("a".repeat(101)), Some(Error::BadField("word")));
    assert_eq!(make("a".repeat(10_000)), Some(Error::BadField("word")));
    assert_eq!(make(String::new()), Some(Error::BadField("word")));
    assert_eq!(make("!?".to_owned()), Some(Error::BadField("word")));
    assert_eq!(
        Words::new([], ["-"]).err(),
        Some(Error::BadField("harmless"))
    );
    let words = words(&["bad"]);
    let long = "a".repeat(1024 * 1024 + 1);
    assert_eq!(words.find(&long).unwrap_err(), Error::TooMuch("text"));
    assert_eq!(words.mask(&long, '*').unwrap_err(), Error::TooMuch("text"));
    let nested = Words::new(
        (1..40).map(|n| Word::new("ab ".repeat(n), Kind::Other, Act::Review)),
        [""; 0],
    );
    let error = nested.unwrap().find(&"ab ".repeat(100_000)).unwrap_err();
    assert_eq!(error, Error::TooMuch("hits"));
    let many = std::iter::repeat_with(|| Word::new("bad", Kind::Other, Act::Review));
    let many = Words::new(many.take(1_000_001), [""; 0]);
    assert_eq!(many.err(), Some(Error::TooMuch("words")));
}

/// Places are always at the edges of letters, whatever comes.
#[test]
fn odd_texts() {
    let words = words(&["a", "ab", "éa", "가", "ss", "f", "坏词", "bad"]);
    let signs = [
        "a",
        "b",
        "é",
        "e\u{301}",
        "\u{301}",
        "ß",
        "ﬀ",
        "가",
        "\u{1100}",
        "\u{1161}",
        "\u{11a8}",
        "坏",
        "词",
        "㎏",
        "½",
        " ",
        "\n",
        ".",
        "@",
        "1",
        "\u{200b}",
        "🅐",
        "👨‍👩‍👧",
        "ﷺ",
        "İ",
        "ς",
        "а",
    ];
    let mut n = 1_u64;
    for _ in 0..20_000 {
        let mut text = String::new();
        for _ in 0..8 {
            n = n
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            text.push_str(signs[(n >> 33) as usize % signs.len()]);
        }
        for hit in words.find(&text).unwrap() {
            assert!(!text[hit.at].is_empty(), "{text}");
        }
        assert_eq!(
            words.mask(&text, 'x').unwrap().chars().count(),
            text.chars().count()
        );
        for sign in moderation::Signs::default().find(&text).unwrap() {
            assert!(!text[sign.at].is_empty(), "{text}");
        }
    }
}

#[test]
fn shown_without_the_words() {
    assert_eq!(format!("{:?}", words(&["badword", "bad"])), "Words(2)");
}
