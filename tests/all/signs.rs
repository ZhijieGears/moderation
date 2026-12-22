use moderation::{Error, SignKind, Signs};

fn all() -> Signs {
    let spelled = [
        ("dot", '.'),
        ("点", '.'),
        ("at", '@'),
        ("zero", '0'),
        ("one", '1'),
        ("two", '2'),
        ("three", '3'),
        ("seven", '7'),
        ("幺", '1'),
    ];
    Signs {
        spelled: spelled.map(|(w, c)| (w.to_owned(), c)).into(),
        ..Signs::default()
    }
}

fn found(signs: &Signs, text: &str) -> Vec<(&'static str, String, String, bool)> {
    let found = signs.find(text).unwrap();
    let show = found.iter().map(|s| {
        (
            s.kind.code(),
            text[s.at.clone()].to_owned(),
            s.plain.clone(),
            s.sure,
        )
    });
    show.collect()
}

fn one(signs: &Signs, text: &str, kind: &str, there: &str, plain: &str, sure: bool) {
    let want = [(kind, there, plain, sure)];
    let found = found(signs, text);
    let found: Vec<_> = found
        .iter()
        .map(|f| (f.0, f.1.as_str(), f.2.as_str(), f.3))
        .collect();
    assert_eq!(found, want, "{text}");
}

#[test]
fn links() {
    let signs = Signs::default();
    for (text, there, plain, sure) in [
        ("see example.com.", "example.com", "example.com", true),
        ("看example.com吧", "example.com", "example.com", true),
        (
            "https://Example.org/a?b=c, yes",
            "https://Example.org/a?b=c",
            "https://example.org/a?b=c",
            true,
        ),
        ("(http://a.b/c)", "http://a.b/c", "http://a.b/c", true),
        (
            "www.example.shop",
            "www.example.shop",
            "www.example.shop",
            true,
        ),
        ("example.shop/x", "example.shop/x", "example.shop/x", true),
        ("node.js", "node.js", "node.js", false),
        (
            "ｅｘａｍｐｌｅ．ｃｏｍ",
            "ｅｘａｍｐｌｅ．ｃｏｍ",
            "example.com",
            true,
        ),
        ("example。com", "example。com", "example.com", true),
        ("example [.] com", "example [.] com", "example.com", true),
        ("example . com", "example . com", "example.com", true),
        ("ⓔⓧⓐⓜⓟⓛⓔ.ⓒⓞⓜ", "ⓔⓧⓐⓜⓟⓛⓔ.ⓒⓞⓜ", "example.com", true),
        (
            "https://例子.中国/a",
            "https://例子.中国/a",
            "https://例子.中国/a",
            true,
        ),
    ] {
        one(&signs, text, "link", there, plain, sure);
    }
    one(
        &all(),
        "example dot com",
        "link",
        "example dot com",
        "example.com",
        true,
    );
    one(
        &all(),
        "example点com",
        "link",
        "example点com",
        "example.com",
        true,
    );
    for text in [
        "This is all. And more",
        "3.14",
        "e.g. this",
        "...",
        "a..b",
        "1.2.3.4",
    ] {
        assert_eq!(found(&signs, text), [], "{text}");
    }
}

#[test]
fn mails() {
    one(
        &Signs::default(),
        "to Me+x@Example.com!",
        "mail",
        "Me+x@Example.com",
        "me+x@example.com",
        true,
    );
    one(
        &all(),
        "me (at) example (dot) com",
        "mail",
        "me (at) example (dot) com",
        "me@example.com",
        true,
    );
}

#[test]
fn numbers() {
    let signs = Signs::default();
    for (text, there, plain, sure) in [
        ("QQ 12345678", "12345678", "12345678", true),
        (
            "+86 138-0013-8000",
            "+86 138-0013-8000",
            "+8613800138000",
            true,
        ),
        (
            "一三八零零一三八零零零",
            "一三八零零一三八零零零",
            "13800138000",
            true,
        ),
        ("①③⑧00138000", "①③⑧00138000", "13800138000", true),
        (
            "１３８００１３８０００",
            "１３８００１３８０００",
            "13800138000",
            true,
        ),
        ("壹叁捌00138000", "壹叁捌00138000", "13800138000", true),
        ("(030) 1234-5678", "030) 1234-5678", "03012345678", true),
        ("x = [86.25, 169.25]", "86.25, 169.25", "862516925", false),
        ("6 * 1024 * 1024", "6 * 1024 * 1024", "610241024", false),
        ("157.0.8103.50", "157.0.8103.50", "1570810350", false),
        ("138a001b380c00", "138a001b380c00", "13800138000", false),
    ] {
        one(&signs, text, "number", there, plain, sure);
    }
    one(
        &all(),
        "one two three 7777 seven",
        "number",
        "one two three 7777 seven",
        "12377777",
        true,
    );
    for text in [
        "2026-12-22",
        "22.12.2026",
        "12/22/2026 10",
        "1,234,567.89",
        "$1234567.89",
        "123456",
        "192.168.100.200",
        "三个人，一个月",
        "2026年12月22日",
    ] {
        assert_eq!(found(&signs, text), [], "{text}");
    }
    let day = found(&signs, "20261222");
    assert!(day.iter().all(|d| !d.3), "{day:?}");
}

#[test]
fn repeats() {
    let signs = Signs::default();
    one(&signs, "aaaaaaaaaaaa", "repeat", "aaaaaaaaaaaa", "a", true);
    one(
        &signs,
        "buy now buy now buy now buy now buy now ",
        "repeat",
        "buy now buy now buy now buy now buy now ",
        "buy now",
        true,
    );
    one(
        &signs,
        "买买买买买买买买买买",
        "repeat",
        "买买买买买买买买买买",
        "买",
        true,
    );
    one(
        &signs,
        "🌸🌸🌸🌸🌸🌸🌸🌸🌸🌸",
        "repeat",
        "🌸🌸🌸🌸🌸🌸🌸🌸🌸🌸",
        "🌸",
        true,
    );
    // Nothing follows the last time.
    for (text, what) in [
        ("no no no no no", "no"),
        ("buy now, buy now, buy now, buy now, buy now", "buy now,"),
        ("line\nline\nline\nline\nline", "line"),
        ("No! No! No! No! No!", "no!"),
    ] {
        one(&signs, text, "repeat", text, what, true);
        assert_eq!(
            found(&signs, &text[..text.len() - 1]).len(),
            usize::from(text.ends_with('!'))
        );
    }
    one(
        &signs,
        "no no no no no.",
        "repeat",
        "no no no no no",
        "no",
        true,
    );
    for text in [
        "----------------",
        "...............",
        "hahaha",
        "│ │ │ │ │ │ │ │ │",
        "\n\n\n\n\n\n\n\n\n\n\n\n",
    ] {
        assert_eq!(found(&signs, text), [], "{text}");
    }
}

#[test]
fn several() {
    let text = "example.com 12345678 me@example.org";
    let kinds: Vec<SignKind> = Signs::default()
        .find(text)
        .unwrap()
        .iter()
        .map(|s| s.kind)
        .collect();
    assert_eq!(kinds, [SignKind::Link, SignKind::Number, SignKind::Mail]);
}

/// A very large number switches it off.
#[test]
fn never() {
    for most in [usize::MAX, usize::MAX / 2 + 1, 1 << 60] {
        let signs = Signs {
            digits: most,
            same: most,
            times: most,
            ..Signs::default()
        };
        for text in [
            "aa",
            "ababababababab",
            "aaaaaaaaaaaaaaaaaaaaaa",
            "12345678901",
        ] {
            assert_eq!(found(&signs, text), [], "{text}");
        }
    }
}

#[test]
fn amounts() {
    let signs = Signs::default();
    for text in [
        "¥1234567",
        "$10000000",
        "US$ 10000000",
        "10000000 €",
        "£ 10 000 000",
        "1234567%",
        "￥1234567",
        "₹ 12345678",
    ] {
        let numbers = found(&signs, text);
        assert!(numbers.len() == 1 && !numbers[0].3, "{text}: {numbers:?}");
    }
    one(
        &signs,
        "call 1234567, $5",
        "number",
        "1234567",
        "1234567",
        true,
    );
    one(
        &signs,
        "5$, 12345678901",
        "number",
        "12345678901",
        "12345678901",
        true,
    );
}

#[test]
fn limits() {
    let error = |signs: Signs, text: &str| signs.find(text).unwrap_err();
    let begin = Signs::default;
    assert_eq!(
        error(
            Signs {
                digits: 4,
                ..begin()
            },
            ""
        ),
        Error::BadField("digits")
    );
    assert_eq!(
        error(Signs { same: 2, ..begin() }, ""),
        Error::BadField("same")
    );
    assert_eq!(
        error(
            Signs {
                times: 2,
                ..begin()
            },
            ""
        ),
        Error::BadField("times")
    );
    let tops = vec!["com".to_owned(); 5001];
    assert_eq!(error(Signs { tops, ..begin() }, ""), Error::TooMuch("tops"));
    let spelled = vec![("dot".to_owned(), '.'); 201];
    assert_eq!(
        error(Signs { spelled, ..begin() }, ""),
        Error::TooMuch("spelled")
    );
    for (word, sign) in [("", '.'), ("dot", 'x')] {
        let spelled = vec![(word.to_owned(), sign)];
        assert_eq!(
            error(Signs { spelled, ..begin() }, ""),
            Error::BadField("spelled")
        );
    }
    assert_eq!(
        error(begin(), &"a".repeat(1024 * 1024 + 1)),
        Error::TooMuch("text")
    );
}
