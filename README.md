# moderation

Says whether what the public writes and uploads may be shown, must be looked at by a person, or must not be shown: comments, posts, names, messages, profile pictures. For programs written in Rust.

- **Your own words**, found also where somebody hides them: `ＢＡＤ`, `b a d`, `b*ad`, `b4d`, `bаd` with a Cyrillic letter, `加 V.信`. In 100,000 letters at once, with 100,000 words.
- **Signs of advertising**: web and e-mail addresses, long numbers, the same again and again, also written so that programs do not see them: `example [dot] com`, `①③⑧零零…`.
- **Seen before**: a fingerprint of a text or (feature `pictures`) of a picture. What was refused once is known again, a little changed, too.
- **Services** that judge texts and pictures: **Alibaba Cloud** (内容安全增强版), **Tencent Cloud** (内容安全), **Azure AI Content Safety**, **Google Cloud** (Natural Language, Vision) and **Amazon Rekognition** (pictures only), all with the same functions and the same answer.
- **Rules**: from all of this one verdict, with its reasons, the weightiest first.

There are no words in it: which are bad depends on the country, the law and the place. Bring your own list, or begin with a service.

Nothing is sent, stored or drawn here: no network, file, clock, thread or random source is used; the time and random text come from you. The same input gives the same output. There is no `unsafe` code in this crate.

```toml
[dependencies]
moderation = { git = "https://github.com/ZhijieGears/moderation", tag = "v0.1.0", features = ["pictures", "azure"] }
http = "1.6" # requests and answers, only with a service
jiff = "1.1" # the time, only for Alibaba Cloud, Tencent Cloud and Amazon
```

Features: `pictures`, `aliyun`, `tencent`, `azure`, `google`, `rekognition`. Without any: words, signs, fingerprints of texts, rules. `aliyun`, `tencent` and `rekognition` need a C compiler for their signatures, on some systems CMake, too.

## Words, signs, a verdict

```rust
use moderation::{Act, Case, Kind, Rules, Signs, Source, Word, Words};

// Make it once and keep it; again when the list changes.
let words = Words::with_harmless( // or `Words::new(words)`
    [
        Word::new("badword", Kind::Abuse, Act::Block),
        Word { whole: false, ..Word::new("casino", Kind::Gambling, Act::Review) }, // also in `casinos`
        Word::new("加微信", Kind::Advertising, Act::Review),
    ],
    ["casino royale"], // here it does no harm
)?;
let text = "Such a B-a-d-w-o-r-d! 加 微🌸信, or example [.] com";
let hits = words.find(text)?;
assert_eq!((&text[hits[0].at.clone()], hits[0].word.kind, hits[0].hidden), ("B-a-d-w-o-r-d", Kind::Abuse, true));

let signs = Signs::default().find(text)?;
assert_eq!((signs[0].kind.code(), signs[0].plain.as_str()), ("link", "example.com"));

let verdict = Rules::default().decide(&Case { words: &hits, signs: &signs, ..Case::default() });
assert_eq!(verdict.act, Act::Review); // hidden words are less sure: for a person, not refused at once
assert_eq!((verdict.reasons.len(), verdict.reasons[0].from), (3, Source::Words));

assert_eq!(words.mask("A badword.", '*')?, "A *******."); // or show it like this
assert_eq!("block".parse::<Act>()?, Act::Block); // as `code()` says it, for your database
# Ok::<(), moderation::Error>(())
```

`Word { text, kind, act, hidden, whole }`:

| | | `Word::new` |
|---|---|---|
| `text` | a word or several, 100 letters and signs at most. Capitals, accents, full width, letters in circles, invisible signs, one blank or several, the kinds of quotation marks and dashes, simplified and traditional Chinese make no difference. **Signs count**: `f***`, `c++`, `18+`, `dr. evil` and `🍆` stand there openly only as they are | |
| `kind` | what it is about | |
| `act` | `Act::Review` or `Act::Block`, where it stands openly | |
| `hidden` | the same where it can only be found past gaps (`b a d`, `微*信`), repeated letters (`baaad`) or `0` for o, `1` for i or l, `3` for e, `4` and `@` for a, `5` and `$` for s, `7` for t; `None` does not look for that. A word with signs between its letters, `x-ray`, is hidden in `xray`, if it has three letters or more | `Some(Review)` |
| `whole` | only as a whole word: `ass` is not in `class`. Chinese, Japanese, Korean, Thai put no spaces between words, there it says nothing: give longer words in which it is harmless to `Words::with_harmless` | `true` |

`Hit { at, word, hidden, act }`: `at` is the range of bytes in the text you gave, `act` is the word's `act` or `hidden`. `*`, `_`, `|`, `#`, `~`, `+`, `=`, `•`, 🌸 and the like without a blank always count as such a gap: `ra*scal`, `ra*sca*l`. What is **not** taken for a hidden word, because honest people write it: two parts of two letters or more with a blank or one of `-./',:;!?&%()"` between them (`ras cal`, `ras-cal`, as `as set`, `it's`), a sentence that ends where the next begins (`很大。便宜`), doubled letters (`good` for `god`), names of things (`a55`, `b4d6`), sums (`14*88`), and letters more than three signs apart. Letters of another script that look like Latin ones count as Latin where they are not at home: in a Latin word, or in a text without other Russian (Greek, Armenian, Cherokee) letters.

How often it is wrong: with the 873 most frequent words of a technical English text of 370,000 letters as the list, 28,917 stood there openly, and 18 times it saw one hidden where there was none; with the 3000 most frequent strings of a Chinese text of the same length 80,017 and 158 times, mostly past quotation marks and `|`.

`Signs { spelled, tops, digits, same, times }`:

| | | default |
|---|---|---|
| `spelled` | words that people write for a digit, `.` or `@`: `("dot".into(), '.')`, `("two".into(), '2')`, `("点".into(), '.')`; 200 at most. Numbers in Chinese characters are known already | none |
| `tops` | the last part of host names of which you are sure; `node.js` looks like a host, too | `com`, `net`, `org`, `info` |
| `digits` | from how many digits on a number is long; 5 or more. A very large number switches it off, as with the next two | 7 |
| `same`, `times` | how often one letter, or several, must be repeated; 3 or more | 10, 5 |

`Sign { at, kind, plain, sure }`: `SignKind` is `Link`, `Mail`, `Number` or `Repeat`; `plain` is what it says without the disguise; not `sure` are hosts with another last part, numbers in odd groups (`2.5, 13.75, 8`), with letters between, or with a sign for money or `%` at them (`$10000000`), and eight digits that may be a day. Days, sums like `1,234,567.89` and addresses of computers are left out. Addresses without `https://` are found in Latin letters only.

A text may have 1 MiB; **limit it yourself to what a comment may have, and do not show it if `find` gives an error**. On a laptop 100,000 letters took 4 to 5 milliseconds for a list of 100,000 words and 9 for the signs, a comment of 120 letters 3 and 6 microseconds. Making such a list ready took an eighth of a second; it keeps 60 MB, and needs 115 while it is made. Of more than a million hits there is an error, `TooMuch("hits")`.

## Seen before

```rust
use moderation::TextPrint;

let refused = TextPrint::of("Cheap watches of all brands, today only, ask me for the list")?;
let new = TextPrint::of("CHEAP watches of all brands!! today only 🌸 ask me for the lists")?;
if let (Some(refused), Some(new)) = (refused, new) { // None: fewer than 16 letters say too little
    assert!(refused.apart(&new) <= TextPrint::NEAR);
}
# Ok::<(), moderation::Error>(())
```

`TextPrint(u64)`: store the number (`as i64` for a database). `apart` counts the bits that differ, 0 to 64; nearly the same is up to `NEAR`, 10. To look among very many: read them all into memory, a million takes about a millisecond; no index of a database does it.

Tried twice, with some 9000 paragraphs of technical texts in Chinese and English; these are the lower rates (found means 10 bits or fewer; of 910,000 pairs of unrelated texts with 40 letters or more, none was within 12):

| found again | 40 to 80 letters | 80 to 160 | 160 to 400 |
|---|---|---|---|
| one word changed | 95 % Chinese, 54 % English | 100 %, 82 % | 100 %, 97 % |
| three words changed | 47 %, 7 % | 84 %, 24 % | 100 %, 73 % |
| a tenth added or left out | 99 %, 81 % | 99 %, 88 % | 100 %, 96 % |
| the two halves changed round | 98 % | 100 % | 100 % |

Below 40 letters it finds little more than the same text again. Somebody who has his text written anew each time is not found.

With the feature `pictures`:

```rust
# #[cfg(feature = "pictures")] {
use moderation::{Error, Fit, Picture, PicturePrint};
# let upload = { let mut out = std::io::Cursor::new(Vec::new()); image::RgbImage::from_fn(400, 300, |x, y| image::Rgb([((x / 50 * 90) ^ (y / 50 * 60)) as u8; 3])).write_to(&mut out, image::ImageFormat::Png).unwrap(); out.into_inner() };

let picture = match Picture::open(&upload, 50_000_000) { // so many pixels at most
    Ok(picture) => picture,
    Err(Error::BadPicture(_) | Error::TooMuch(_)) => return Ok(()), // tell the visitor to send another one
    Err(error) => return Err(error),
};
let print = PicturePrint::of(&picture); // None: nothing to see on it, such as one colour only
let turned = PicturePrint::of(&picture.mirrored()); // look for this one, too
let small = picture.jpeg(&Fit { most: 2048, least: 50, bytes: 4_000_000 })?; // for a service: `provider.fit()`
assert!(small.starts_with(&[0xFF, 0xD8]));
# assert!(print != turned);
# }
# Ok::<(), moderation::Error>(())
```

- `Picture::open(bytes, pixels)` reads JPEG, PNG, GIF and WebP of 64 MiB at most, turned as the camera says, transparent parts white; of a moving one the first still. **HEIC and AVIF are `BadPicture("format")`**: let the browser or a media library make a JPEG of them. A picture needs up to 12 bytes of memory for each pixel while it is read: open few at a time, and not where a request waits for it (12 million pixels: 25 to 60 milliseconds to read, 25 for the fingerprint, 140 for `jpeg`).
- `Picture::stills(bytes, pixels, count)`: 1 to 20 stills of a moving GIF, PNG or WebP, evenly from the first to the last, 1024 pixels at most; before them the picture that a PNG has for programs that show no films. **A harmless first still is an old trick**: have several judged.
- `width()`, `height()`, `mirrored()`, and `jpeg(&Fit { most, least, bytes })`: no longer side than `most` and no shorter one than `least` pixels, no more than `bytes`; made smaller, larger, or filled up with grey. A very long picture becomes very small this way: cut it up first. **Show this JPEG, not the upload**: something white on see-through ground is seen on a dark page, but not by a service.
- `PicturePrint([u8; 32])` is [PDQ](https://github.com/facebook/ThreatExchange/tree/main/pdq) by Meta, 64 hexadecimal digits as text (`to_string()`, `parse()`), so that lists of others can be used. `apart` is 0 to 256. `NEAR` is 31, as Meta advises: the same picture, surely. Up to 60 it is worth a look by a person. Tried with 300 drawn scenes, of which 19 gave no print, and with 11 photos, 2 without a print, of which it found a little fewer; no two different ones were within 87. Our prints of the pictures Meta tests with are 2 to 8 bits away from theirs, as pictures are made smaller in another way.

| found again | up to 31 | up to 60 |
|---|---|---|
| a poor JPEG of it, half the size, wider, blurred, lighter | 93 to 100 % | 93 to 100 % |
| turned by 2 degrees | 29 % | 100 % |
| a strip over the lowest eighth | 58 % | 99 % |
| a stamp in a corner | 19 % | 88 % |
| 3 % cut off at each side | 0 % | 69 % |
| 8 % cut off at each side | 0 % | 0 % |

For pictures without a print store a hash of the file: then at least the same file is known again.

## Services

```rust
# #[cfg(feature = "azure")] {
use http::Response;
use moderation::{Act, Answer, Azure, AzureKeys, Case, How, Kind, Provider, Rules};

let azure = Azure::new(&AzureKeys { key: "your key".replace(' ', "-"), endpoint: "https://example.cognitiveservices.azure.com".into() })?;

let mut answers = Vec::new();
for piece in azure.pieces("What somebody wrote")? { // one, unless the text is long
    let request = azure.ask_text(&piece, &How::default())?; // http::Request<Vec<u8>>: send it, wait 10 seconds at most
    assert_eq!(request.uri().path(), "/contentsafety/text:analyze");
    let reply = Response::new(br#"{"categoriesAnalysis":[{"category":"Hate","severity":6},{"category":"SelfHarm","severity":0},{"category":"Sexual","severity":0},{"category":"Violence","severity":0}]}"#.to_vec());
    answers.push(azure.said_text(&piece, &reply)); // no reply at all: `Answer::none()`
}
let Answer::Judged(found) = &answers[0] else { panic!() };
assert_eq!((found[0].kind, found[0].label.as_str()), (Kind::Hate, "Hate"));

let verdict = Rules::default().decide(&Case { answers: &answers, ..Case::default() });
assert_eq!(verdict.act, Act::Block);
# }
# Ok::<(), moderation::Error>(())
```

`Provider` has `name()`, `ask_text(&piece, &how)` and `said_text(&piece, &reply)`, `ask_picture(&Image, &how)` and `said_picture(&reply)`, `letters()` (how many at once), `fit()` (which pictures; `None` with Alibaba Cloud), and `pieces(text)`, which cuts a long text at the ends of sentences, with 100 letters in common, `Piece { text, from }`; of blank space it makes no piece. `Box<dyn Provider>` works. `Image::File(bytes)` or `Image::At(address)`; `How { now, random }`: a `jiff::Timestamp`, and a `String` of 16 to 64 letters and digits, new for each request.

| | keys | texts | pictures | needs |
|---|---|---|---|---|
| `Aliyun` | `AliyunKeys { id, secret, region, text, picture, frames }`; `text` and `picture` are their names for a set of rules (`Service`) | 2000 letters, with places | **by address only**, 2048 signs | `now`, `random` |
| `Tencent` | `TencentKeys { id, secret, region, text, picture, frames }`; `text` and `picture` are your sets of rules (`BizType`), or empty | 10,000 letters, with places | file or address | `now` |
| `Azure` | `AzureKeys { key, endpoint }` | 10,000 letters | JPEG, PNG, GIF, WebP file | |
| `Google` | `GoogleKeys { key }` | 10,000 letters | file | |
| `Rekognition` | `RekognitionKeys { id, secret, token, region }`; `token` only with keys for some hours | none | JPEG or PNG file | `now` |

`AliyunKeys::default()` has the region `cn-shanghai` with `ugc_moderation_byllm_pro` (what users write) and `baselineCheck`; outside China it is `ugc_moderation_byllm_cb`, in Singapore also `ugc_moderation_byllm_pro_cb`, and `baselineCheck_cb`. `TencentKeys::default()` has `ap-guangzhou`. `frames` (1 to 100) is how many stills these two look at in a moving picture: Alibaba Cloud 10 from its beginning to its end, also as many parts of a very long one; Tencent Cloud 5, every fifth from the first on. **Each may be paid for**; with 1 only the first is seen. Give each user of a key the right to do this and nothing else.

What a service cannot do is `NotOffered`. A picture from `jpeg(&fit)` is taken by all but Alibaba Cloud, which must be able to fetch it: give it an address that holds for some minutes only. `ask_picture` itself looks at the size of the file only, with Amazon also at its format: what does not fit comes back as `Unreadable`.

`Answer`, of which only the first can mean "nothing found":

| | |
|---|---|
| `Judged(findings)` | the service has judged; an empty list is nothing found |
| `Half(findings, said)` | it left something out, or (`language`) says that it only guesses in this language |
| `Unreadable(said)` | it cannot read this picture. **A visitor can bring this about**, so never let it pass |
| `Broken(said)` | your keys, account or settings: call somebody |
| `Unknown(said)` | trouble, or too many requests: ask again later. Also `Answer::none()`, and answers that are not what the documents say |

`Finding { kind, score, advice, label, words, at }`: `score` is an `Option<f64>`, 0 to 1; `advice` what the service itself would do (Alibaba Cloud and Tencent Cloud, by the settings in their console), `label` its own name for it, always kept; `words` and `at` which words and where, if it says so. `findings()` gives those of any answer. **The scores of two services are not the same thing**: with Azure it is how bad it is (level 6 of 7 is 0.86), with the others how sure they are. Google's five steps for pictures are 0, 0.25, 0.5, 0.75 and 1.

`Said { code, text }` is what the service said, for your log; `damaged`, `too_large`, `half`, `language`, `no_answer` and the status of an answer without a code are ours.

`Kind`, the same for words and services, with `code()`, `"hate".parse::<Kind>()` and `Kind::ALL`: `Sexual`, `Suggestive`, `Minors`, `Violence`, `Shocking`, `Hate`, `Extremism`, `Abuse`, `SelfHarm`, `Drugs`, `Alcohol` (and tobacco), `Weapons`, `Gambling`, `Crime`, `Politics`, `Religion`, `Advertising`, `Private`, `Nonsense`, `Topic` (only what it is about: health, law, money), `Other` (any label not known here).

## Rules

`Rules::decide(&Case { words, signs, seen, answers })` gives `Verdict { act, reasons }`. The strictest wins: `Act::Pass` < `Review` < `Block`. `Reason { act, kind, from, what, score, at }`, where `Source` is `Seen`, `Words`, `Service`, `Signs` or `Trouble` (with `code()`); the same reason twice is one with two places.

```rust
use moderation::{Act, Case, Kind, Rules, Seen};

let mut rules = Rules::default();
rules.score(Kind::Gambling, 0.6, 2.0)?; // a person looks from 0.6 on; more than 1 is never: it is not refused at once
rules.label("Terror/Knife", Act::Pass); // we sell kitchen knives
rules.link = Act::Block;

let seen = Seen { act: Act::Block, kind: Kind::Crime, name: "post 4711".into() }; // found by its fingerprint
assert_eq!(rules.decide(&Case { seen: &[seen], ..Case::default() }).act, Act::Block);
# Ok::<(), moderation::Error>(())
```

| | | default |
|---|---|---|
| `score(kind, review, block)` | from which score on: more than 0, and more than 1 is never. What is not a number counts as 1 | 0.5 and 0.85. `SelfHarm`: 0.4 and never, as somebody may need help. `Suggestive`, `Alcohol`, `Politics`, `Religion`, `Advertising`, `Private`, `Nonsense`, `Other`: 0.7 and never. `Topic`: never |
| `label(label, act)` | for one label of a service, whatever its score and advice | none |
| `advice` | the advice of the service counts, if it gives any, not its score | `true` |
| `link`, `mail`, `number`, `repeat` | for each sign | `Review` |
| `unsure` | the most for a sign that is not `sure` | `Pass` |
| `unreadable` | for `Unreadable` | `Review` |
| `silent` | for `Broken`, `Unknown` and the missing part of `Half` | `Review` |

**These scores are a judgement, not a measurement.** Only Azure advises one: to begin with level 4, which is 0.57 for texts and 0.67 for pictures. Have some hundred of your own texts and pictures judged first and look where the line should be.

## In your system

This crate keeps nothing. What belongs around it:

| | |
|---|---|
| Before or after showing it | names, profile pictures, first posts of new people: before. Comments of known people: show them if words and signs find nothing, ask the service meanwhile, and take them down if need be |
| What to store | text, `act`, reasons, a number for the version of your rules and words; for each answer the label and code of the service |
| `Review` | a queue for people, oldest or most seen first, with the places marked; not shown to others until then |
| When a person has decided | their word wins. Store the `TextPrint` or `PicturePrint` with their `Act` and `Kind`: it comes back as `Seen`. Refused: add the word if there is a new one. Allowed: a `Seen` with `Pass` does not outweigh other reasons, so skip `decide` when print and text are the same as before |
| Changed later | a changed text or picture is a new one: judge it again, also names and descriptions |
| `Broken`, `Unknown` | ask again in some minutes; raise an alarm when many come |
| Somebody objects | another person looks; tell the author what was refused and why, by `kind`, not by the word: else they learn how to get past |
| Children in danger, threats to life | the law of many countries says whom you must tell, and what you must not store. That is for people, not for this crate |

## What it does not do, and what was never tried

- **Never tried with a real account.** Requests and answers follow the published documents and the libraries of the services. The signatures of Alibaba Cloud, Tencent Cloud and Amazon are checked against published examples. Try each function you use first.
- Where documents contradict each other: Alibaba Cloud's FAQ names another path for pictures than its library, which was followed. Azure names 7200 and 2048 pixels as the longest side; 2048 is taken. Tencent says in one place that it sees the first still of a moving picture only, in another five. Alibaba does not say how letters beyond the basic plane (emoji) count in places: the word decides, and a place that does not fit is left out.
- It understands nothing. Irony, threats without bad words, pictures with text need a service or a person. Words catch the lazy; whoever tries long enough gets past.
- Not here: large language models; sound and video (have stills judged as pictures, and the spoken text as a text); lists of words; Alibaba's upload of files; Perspective API, which Google closes at the end of 2026.

## Errors

| `Error` | `code()` | |
|---|---|---|
| `BadKey(which)` | `bad_key` | a key or setting of a service cannot be right |
| `BadField(which)` | `bad_field` | something else cannot be so |
| `BadWord(index)` | `bad_word` | this word of your list, counted from 0, is empty or too long |
| `BadHarmless(index)` | `bad_harmless` | the same in the list of harmless ones |
| `BadPicture(why)` | `bad_picture` | `format`, `damaged`, or too many `pixels`: comes from the visitor |
| `TooMuch(what)` | `too_much` | `text` (1 MiB, or more letters than the service takes), `picture`, `words` (1,000,000, the harmless ones included), `hits`, `tops` (5000), `spelled` (200) |
| `NotOffered(what)` | `not_offered` | the service cannot do that |

`Error` is `Copy` and a `std::error::Error`. The services and their requests do not show keys with `{:?}`, and `AzureKeys` and the like cannot be printed at all. Everything else is `Clone` and `Debug`.

Apache-2.0. The table of simplified and traditional Chinese characters is from [OpenCC](https://github.com/BYVoid/OpenCC), Apache-2.0.
