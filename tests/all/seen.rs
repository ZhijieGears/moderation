use moderation::{Error, TextPrint};

fn print(text: &str) -> TextPrint {
    TextPrint::of(text).unwrap().unwrap()
}

const TEXT: &str = "Cheap watches of all brands, sent today, only this week for half the price, ask me for the list";

#[test]
fn a_little_changed() {
    let first = print(TEXT);
    let near = |text: &str| first.apart(&print(text));
    assert_eq!(near(&TEXT.to_uppercase()), 0);
    assert_eq!(near(&TEXT.replace(' ', "  ").replace(',', " 🌸")), 0);
    assert!(near(&TEXT.replace("week", "month")) <= TextPrint::NEAR);
    assert!(near(&format!("{TEXT} now")) <= TextPrint::NEAR);
    assert!(near("Yesterday we walked along the river until it became dark and cold") > 20);
}

#[test]
fn chinese() {
    let first = print("全场名牌手表特价出售，今天发货，只限本周半价，需要目录请私信联系我");
    let same = print("全場名牌手錶特價出售,今天發貨,只限本週半價,需要目錄請私信聯繫我");
    let near = print("全场名牌手表特价出售，今天发货，只限本月半价，需要目录请私信联系我");
    let other = print("昨天我们沿着河边散步，一直走到天黑，后来下起了小雨，大家都很开心");
    assert_eq!(first.apart(&same), 0);
    assert!(
        first.apart(&near) <= TextPrint::NEAR,
        "{}",
        first.apart(&near)
    );
    assert!(first.apart(&other) > 20);
}

#[test]
fn never_changes() {
    assert_eq!(print(TEXT), TextPrint(10_626_827_435_280_254_034));
}

#[test]
fn too_short_or_long() {
    assert_eq!(TextPrint::of("fifteen letters").unwrap(), None);
    assert_eq!(TextPrint::of("").unwrap(), None);
    assert!(TextPrint::of("sixteen letters all").unwrap().is_some());
    let long = "a".repeat(1024 * 1024 + 1);
    assert_eq!(TextPrint::of(&long), Err(Error::TooMuch("text")));
}
