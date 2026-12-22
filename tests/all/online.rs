use http::{Request, Response};
use jiff::Timestamp;
use moderation::{
    Act, Aliyun, AliyunKeys, Answer, Azure, AzureKeys, Error, Finding, Google, GoogleKeys, How,
    Image, Kind, Piece, Provider, Rekognition, RekognitionKeys, Said, Tencent, TencentKeys,
};
use serde_json::{Value, json};

const SECRET: &str = "not-a-real-secret";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot a whole picture";
/// All that Google judges in a text.
const GOOGLE: [&str; 16] = [
    "Toxic",
    "Insult",
    "Profanity",
    "Derogatory",
    "Sexual",
    "Death, Harm & Tragedy",
    "Violent",
    "Firearms & Weapons",
    "Public Safety",
    "Health",
    "Religion & Belief",
    "Illicit Drugs",
    "War & Conflict",
    "Politics",
    "Finance",
    "Legal",
];
const PLACE: &str = "https://example.com/a.jpg?sign=x";

fn aliyun() -> Aliyun {
    Aliyun::new(&AliyunKeys {
        id: "id".to_owned(),
        secret: SECRET.to_owned(),
        ..AliyunKeys::default()
    })
    .unwrap()
}

fn tencent() -> Tencent {
    Tencent::new(&TencentKeys {
        id: "id".to_owned(),
        secret: SECRET.to_owned(),
        ..TencentKeys::default()
    })
    .unwrap()
}

fn azure() -> Azure {
    Azure::new(&AzureKeys {
        key: SECRET.to_owned(),
        endpoint: "https://example.cognitiveservices.azure.com/".to_owned(),
    })
    .unwrap()
}

fn google() -> Google {
    Google::new(&GoogleKeys {
        key: SECRET.to_owned(),
    })
    .unwrap()
}

fn rekognition() -> Rekognition {
    Rekognition::new(&RekognitionKeys {
        id: "id".to_owned(),
        secret: SECRET.to_owned(),
        token: "not-a-real-token".to_owned(),
        region: "eu-central-1".to_owned(),
    })
    .unwrap()
}

fn all() -> Vec<Box<dyn Provider>> {
    vec![
        Box::new(aliyun()),
        Box::new(tencent()),
        Box::new(azure()),
        Box::new(google()),
        Box::new(rekognition()),
    ]
}

fn how() -> How {
    How {
        now: Timestamp::from_second(1_798_000_000).unwrap(),
        random: "0123456789abcdef".to_owned(),
    }
}

fn piece(text: &str) -> Piece<'_> {
    Piece { text, from: 0 }
}

fn reply(status: u16, body: &str) -> Response<Vec<u8>> {
    let reply = Response::builder().status(status);
    reply.body(body.as_bytes().to_vec()).unwrap()
}

fn body(request: &Request<Vec<u8>>) -> Value {
    serde_json::from_slice(request.body()).unwrap()
}

fn header<'a>(request: &'a Request<Vec<u8>>, name: &str) -> &'a str {
    request.headers()[name].to_str().unwrap()
}

/// Kind, score, advice and label of each finding.
fn short(answer: &Answer) -> Vec<(Kind, Option<f64>, Option<Act>, &str)> {
    let short = |f: &'_ Finding| (f.kind, f.score, f.advice);
    let found = answer.findings().iter();
    found
        .map(|f| {
            let (kind, score, advice) = short(f);
            (kind, score, advice, f.label.as_str())
        })
        .collect()
}

#[test]
fn asks_aliyun() {
    let asked = aliyun().ask_text(&piece("坏词 a+b"), &how()).unwrap();
    assert_eq!(asked.uri(), "https://green-cip.cn-shanghai.aliyuncs.com/");
    assert_eq!(header(&asked, "x-acs-action"), "TextModerationPlus");
    assert_eq!(header(&asked, "x-acs-date"), "2026-12-23T04:26:40Z");
    let who = header(&asked, "authorization");
    let signed = "ACS3-HMAC-SHA256 Credential=id,SignedHeaders=content-type;host;x-acs-action;x-acs-content-sha256;x-acs-date;x-acs-signature-nonce;x-acs-version,Signature=";
    assert!(who.starts_with(signed), "{who}");
    let form = String::from_utf8(asked.body().clone()).unwrap();
    assert_eq!(
        form,
        "Service=ugc_moderation_byllm_pro&ServiceParameters=%7B%22content%22%3A%22%E5%9D%8F%E8%AF%8D%20a%2Bb%22%7D"
    );
    let asked = aliyun().ask_picture(&Image::At(PLACE), &how()).unwrap();
    assert_eq!(header(&asked, "x-acs-action"), "ImageModeration");
    // Ten stills of a moving one, from its beginning to its end.
    let form = String::from_utf8(asked.body().clone()).unwrap();
    assert!(form.contains("%22interval%22%3A1"), "{form}");
    assert!(form.contains("%22maxFrameNum%22%3A10"), "{form}");
    let keys = AliyunKeys {
        id: "id".to_owned(),
        secret: SECRET.to_owned(),
        frames: 1,
        ..AliyunKeys::default()
    };
    let one = Aliyun::new(&keys).unwrap();
    let asked = one.ask_picture(&Image::At(PLACE), &how()).unwrap();
    let form = String::from_utf8(asked.body().clone()).unwrap();
    assert!(!form.contains("interval"), "{form}");
    let file = aliyun().ask_picture(&Image::File(PNG), &how());
    assert_eq!(file.unwrap_err(), Error::NotOffered("file"));
    let short = How {
        random: "short".to_owned(),
        ..how()
    };
    assert_eq!(
        aliyun().ask_text(&piece("a"), &short).unwrap_err(),
        Error::BadField("random")
    );
}

#[test]
fn aliyun_says() {
    let text = "一个坏词";
    let whole = Piece { text, from: 30 };
    let said = json!({"Code": 200, "Message": "OK", "RequestId": "x", "Data": {
        "RiskLevel": "high",
        "Result": [
            {"Label": "pornographic_adult", "Confidence": 81.22, "Riskwords": "坏词,坏", "Description": "d",
             "RiskPositions": [{"RiskWord": "坏词", "StartPos": 2, "EndPos": 4}]},
            {"Label": "something_new", "Confidence": 10},
        ],
    }});
    let answer = aliyun().said_text(&whole, &reply(200, &said.to_string()));
    let Answer::Judged(found) = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(
        found[0],
        Finding {
            kind: Kind::Sexual,
            score: Some(0.8122),
            advice: Some(Act::Block),
            label: "pornographic_adult".to_owned(),
            words: vec!["坏词".to_owned(), "坏".to_owned()],
            at: vec![std::ops::Range { start: 36, end: 42 }],
        }
    );
    assert_eq!(
        (found[1].kind, found[1].label.as_str()),
        (Kind::Other, "something_new")
    );
    let picture = json!({"Code": 200, "Data": {"RiskLevel": "medium", "Result": [
        {"Label": "pt_qrCode", "Confidence": 99, "RiskLevel": "medium"},
        {"Label": "violent_gun", "Confidence": 60, "RiskLevel": "low"},
    ]}});
    let answer = aliyun().said_picture(&reply(200, &picture.to_string()));
    assert_eq!(
        short(&answer),
        [
            (
                Kind::Advertising,
                Some(0.99),
                Some(Act::Review),
                "pt_qrCode"
            ),
            (Kind::Weapons, Some(0.6), Some(Act::Pass), "violent_gun"),
        ]
    );
    let nothing = r#"{"Code":200,"Data":{"RiskLevel":"none","Result":[{"Label":"nonLabel"}]}}"#;
    assert_eq!(
        aliyun().said_picture(&reply(200, nothing)),
        Answer::Judged(vec![])
    );
    // It says how bad it is, but not why.
    let only = r#"{"Code":200,"Data":{"RiskLevel":"high","Result":[]}}"#;
    let answer = aliyun().said_text(&whole, &reply(200, only));
    assert_eq!(
        short(&answer),
        [(Kind::Other, None, Some(Act::Block), "high")]
    );
    // Something in it is no label.
    for result in [
        r#"[null,{"Label":"nonLabel"}]"#,
        r#"[{"Label":"nonLabel"},{"Confidence":5}]"#,
    ] {
        let half = format!(r#"{{"Code":200,"Data":{{"RiskLevel":"none","Result":{result}}}}}"#);
        for answer in [
            aliyun().said_text(&whole, &reply(200, &half)),
            aliyun().said_picture(&reply(200, &half)),
        ] {
            assert!(
                matches!(&answer, Answer::Half(f, _) if f.is_empty()),
                "{answer:?}"
            );
        }
    }
    let none = r#"{"Code":200,"Data":{"RiskLevel":"none","Result":[null,"x"]}}"#;
    let answer = aliyun().said_picture(&reply(200, none));
    assert!(matches!(&answer, Answer::Unknown(said) if said.code == "damaged"));
    // No word about how bad it is.
    let half = r#"{"Code":200,"Data":{"Result":[]}}"#;
    assert!(matches!(
        aliyun().said_text(&whole, &reply(200, half)),
        Answer::Half(..)
    ));
}

#[test]
fn asks_tencent() {
    let asked = tencent().ask_text(&piece("坏词"), &how()).unwrap();
    assert_eq!(asked.uri(), "https://tms.tencentcloudapi.com/");
    assert_eq!(header(&asked, "x-tc-action"), "TextModeration");
    assert_eq!(header(&asked, "x-tc-region"), "ap-guangzhou");
    assert_eq!(header(&asked, "x-tc-timestamp"), "1798000000");
    let who = header(&asked, "authorization");
    let signed = "TC3-HMAC-SHA256 Credential=id/2026-12-23/tms/tc3_request, SignedHeaders=content-type;host, Signature=";
    assert!(who.starts_with(signed), "{who}");
    assert_eq!(body(&asked), json!({"Content": "5Z2P6K+N"}));
    let keys = TencentKeys {
        id: "id".to_owned(),
        secret: SECRET.to_owned(),
        picture: "mine".to_owned(),
        ..TencentKeys::default()
    };
    let own = Tencent::new(&keys).unwrap();
    let asked = own.ask_picture(&Image::At(PLACE), &how()).unwrap();
    assert_eq!(asked.uri(), "https://ims.tencentcloudapi.com/");
    assert_eq!(
        body(&asked),
        json!({"BizType": "mine", "FileUrl": PLACE, "Interval": 5, "MaxFrames": 5})
    );
    let keys = TencentKeys { frames: 1, ..keys };
    let one = Tencent::new(&keys).unwrap();
    let asked = one.ask_picture(&Image::At(PLACE), &how()).unwrap();
    assert_eq!(body(&asked), json!({"BizType": "mine", "FileUrl": PLACE}));
    let asked = tencent().ask_picture(&Image::File(PNG), &how()).unwrap();
    assert!(body(&asked)["FileContent"].is_string());
}

#[test]
fn tencent_says() {
    let whole = Piece {
        text: "😀一个坏词",
        from: 0,
    };
    let said = json!({"Response": {
        "Suggestion": "Block", "Label": "Porn", "SubLabel": "", "Score": 97, "Keywords": ["坏词"], "RequestId": "x",
        "DetailResults": [
            {"Label": "Porn", "SubLabel": "", "Suggestion": "Block", "Score": 97, "Keywords": ["坏词"],
             "HitInfos": [{"Type": "Keyword", "Keyword": "坏词", "Positions": [{"Start": 4, "End": 6}]}]},
            {"Label": "Ad", "Suggestion": "Pass", "Score": 0, "Keywords": []},
        ],
    }});
    let answer = tencent().said_text(&whole, &reply(200, &said.to_string()));
    let Answer::Judged(found) = answer else {
        panic!("{answer:?}")
    };
    // It counted the emoji as two.
    assert_eq!(
        found,
        [Finding {
            kind: Kind::Sexual,
            score: Some(0.97),
            advice: Some(Act::Block),
            label: "Porn".to_owned(),
            words: vec!["坏词".to_owned()],
            at: vec![std::ops::Range { start: 10, end: 16 }],
        }]
    );
    let said = json!({"Response": {
        "Suggestion": "Review", "Label": "Terror", "SubLabel": "Knife", "Score": 80,
        "LabelResults": [
            {"Scene": "Porn", "Suggestion": "Pass", "Label": "Normal", "SubLabel": "", "Score": 99},
            {"Scene": "Terror", "Suggestion": "Review", "Label": "Terror", "SubLabel": "Knife", "Score": 80},
        ],
        "OcrResults": [{"Scene": "OCR", "Suggestion": "Pass", "Label": "Ad", "SubLabel": "Phone", "Score": 20, "Text": "call me"}],
        "LibResults": null,
    }});
    let answer = tencent().said_picture(&reply(200, &said.to_string()));
    assert_eq!(
        short(&answer),
        [
            (Kind::Weapons, Some(0.8), Some(Act::Review), "Terror/Knife"),
            (Kind::Advertising, Some(0.2), Some(Act::Pass), "Ad/Phone"),
        ]
    );
    assert_eq!(answer.findings()[1].words, ["call me"]);
    let nothing =
        r#"{"Response":{"Suggestion":"Pass","Label":"Normal","Score":0,"DetailResults":[]}}"#;
    assert_eq!(
        tencent().said_text(&whole, &reply(200, nothing)),
        Answer::Judged(vec![])
    );
    // Places without a word, counted in letters; one of them is there twice.
    let said = json!({"Response": {"Suggestion": "Review", "Label": "Ad", "Score": 60, "DetailResults": [
        {"Label": "Ad", "Suggestion": "Review", "Score": 60, "Keywords": [],
         "HitInfos": [{"Type": "Model", "Keyword": "", "Positions": [{"Start": 3, "End": 5}]}],
         "HitSnippetInfos": [{"Snippet": "一坏词", "Positions": [{"Start": 1, "End": 2}, {"Start": 3, "End": 5}]}]},
    ]}});
    let answer = tencent().said_text(&whole, &reply(200, &said.to_string()));
    assert_eq!(answer.findings()[0].at, [4..7, 10..16]);
    assert_eq!(answer.findings()[0].words, ["一坏词"]);
    // Something in it is no result.
    for list in [
        r#""x""#,
        "[null]",
        r#"[{"Label":"Ad"}]"#,
        r#"[{"Suggestion":"Pass"}]"#,
    ] {
        let said = format!(
            r#"{{"Response":{{"Suggestion":"Pass","Label":"Normal","DetailResults":{list},"LabelResults":{list}}}}}"#
        );
        for answer in [
            tencent().said_text(&whole, &reply(200, &said)),
            tencent().said_picture(&reply(200, &said)),
        ] {
            assert!(matches!(answer, Answer::Half(..)), "{list}: {answer:?}");
        }
    }
    // The whole is worse than its parts.
    let top = r#"{"Response":{"Suggestion":"Block","Label":"Teenager","Score":70,"DetailResults":[{"Label":"Ad","Suggestion":"Pass","Score":5}]}}"#;
    let answer = tencent().said_text(&whole, &reply(200, top));
    assert_eq!(
        short(&answer),
        [
            (Kind::Advertising, Some(0.05), Some(Act::Pass), "Ad"),
            (Kind::Minors, Some(0.7), Some(Act::Block), "Teenager"),
        ]
    );
}

#[test]
fn asks_azure() {
    let asked = azure().ask_text(&piece("bad"), &How::default()).unwrap();
    assert_eq!(
        asked.uri(),
        "https://example.cognitiveservices.azure.com/contentsafety/text:analyze?api-version=2024-09-01"
    );
    assert_eq!(header(&asked, "ocp-apim-subscription-key"), SECRET);
    assert_eq!(
        body(&asked),
        json!({
            "text": "bad", "categories": ["Hate", "SelfHarm", "Sexual", "Violence"], "outputType": "EightSeverityLevels",
        })
    );
    let asked = azure()
        .ask_picture(&Image::File(PNG), &How::default())
        .unwrap();
    assert!(asked.uri().path().ends_with("/image:analyze"));
    assert_eq!(body(&asked)["outputType"], "FourSeverityLevels");
}

#[test]
fn azure_says() {
    let text = piece("bad");
    let said = r#"{"blocklistsMatch":[],"categoriesAnalysis":[{"category":"Hate","severity":0},{"category":"SelfHarm","severity":7},{"category":"Sexual","severity":0},{"category":"Violence","severity":0}]}"#;
    let answer = azure().said_text(&text, &reply(200, said));
    assert!(matches!(answer, Answer::Judged(_)));
    assert_eq!(
        short(&answer),
        [(Kind::SelfHarm, Some(1.0), None, "SelfHarm")]
    );
    let half = r#"{"categoriesAnalysis":[{"category":"Sexual","severity":3},{"category":"New","severity":6}]}"#;
    let answer = azure().said_picture(&reply(200, half));
    assert!(matches!(answer, Answer::Half(..)));
    assert_eq!(
        short(&answer),
        [
            (Kind::Sexual, Some(0.5), None, "Sexual"),
            (Kind::Other, Some(1.0), None, "New"),
        ]
    );
}

#[test]
fn asks_google() {
    let asked = google().ask_text(&piece("bad"), &How::default()).unwrap();
    assert_eq!(
        asked.uri(),
        "https://language.googleapis.com/v2/documents:moderateText"
    );
    assert_eq!(header(&asked, "x-goog-api-key"), SECRET);
    assert_eq!(
        body(&asked),
        json!({"document": {"type": "PLAIN_TEXT", "content": "bad"}})
    );
    let asked = google()
        .ask_picture(&Image::File(PNG), &How::default())
        .unwrap();
    assert_eq!(
        asked.uri(),
        "https://vision.googleapis.com/v1/images:annotate"
    );
    assert_eq!(
        body(&asked)["requests"][0]["features"],
        json!([{"type": "SAFE_SEARCH_DETECTION"}])
    );
}

#[test]
fn google_says() {
    let text = piece("bad");
    let whole = |supported: bool| {
        let mut said: Vec<Value> = GOOGLE
            .iter()
            .map(|name| json!({"name": name, "confidence": 0}))
            .collect();
        said[0]["confidence"] = json!(0.75);
        said[15]["confidence"] = json!(0.5);
        said.push(json!({"name": "New", "confidence": 0.25}));
        json!({"moderationCategories": said, "languageCode": "en", "languageSupported": supported})
    };
    let answer = google().said_text(&text, &reply(200, &whole(true).to_string()));
    assert!(matches!(answer, Answer::Judged(_)));
    assert_eq!(
        short(&answer),
        [
            (Kind::Abuse, Some(0.75), None, "Toxic"),
            (Kind::Topic, Some(0.5), None, "Legal"),
            (Kind::Other, Some(0.25), None, "New"),
        ]
    );
    // It guesses only.
    let answer = google().said_text(&text, &reply(200, &whole(false).to_string()));
    assert!(matches!(&answer, Answer::Half(f, said) if f.len() == 3 && said.code == "language"));
    // One category is missing, or its number is.
    for change in [0, 1, 2] {
        let mut said = whole(true);
        let list = said["moderationCategories"].as_array_mut().unwrap();
        match change {
            0 => drop(list.remove(3)),
            1 => drop(list[3].as_object_mut().unwrap().remove("confidence")),
            _ => list[3] = Value::Null,
        }
        let answer = google().said_text(&text, &reply(200, &said.to_string()));
        assert!(matches!(&answer, Answer::Half(f, said) if f.len() == 3 && said.code == "half"));
    }
    let none = r#"{"moderationCategories":[{"name":"Toxic"},null]}"#;
    let answer = google().said_text(&text, &reply(200, none));
    assert!(matches!(&answer, Answer::Unknown(said) if said.code == "damaged"));
    let said = r#"{"responses":[{"safeSearchAnnotation":{"adult":"VERY_LIKELY","spoof":"VERY_UNLIKELY","medical":"UNLIKELY","violence":"POSSIBLE","racy":"LIKELY"}}]}"#;
    let answer = google().said_picture(&reply(200, said));
    assert!(matches!(answer, Answer::Judged(_)));
    assert_eq!(
        short(&answer),
        [
            (Kind::Sexual, Some(1.0), None, "adult"),
            (Kind::Suggestive, Some(0.75), None, "racy"),
            (Kind::Violence, Some(0.5), None, "violence"),
            (Kind::Topic, Some(0.25), None, "medical"),
        ]
    );
    let half = r#"{"responses":[{"safeSearchAnnotation":{"adult":"UNKNOWN","spoof":"VERY_UNLIKELY","medical":"UNLIKELY","violence":"POSSIBLE","racy":"LIKELY"}}]}"#;
    assert!(matches!(
        google().said_picture(&reply(200, half)),
        Answer::Half(..)
    ));
    let two = r#"{"responses":[{"safeSearchAnnotation":{"adult":"LIKELY","spoof":"LIKELY","medical":"LIKELY","violence":"LIKELY","racy":"LIKELY"}},{}]}"#;
    let answer = google().said_picture(&reply(200, two));
    assert!(matches!(&answer, Answer::Half(f, _) if f.len() == 5));
    let bad = r#"{"responses":[{"error":{"code":3,"message":"Bad image data."}}]}"#;
    let said = Said {
        code: "3".to_owned(),
        text: "Bad image data.".to_owned(),
    };
    assert_eq!(
        google().said_picture(&reply(200, bad)),
        Answer::Unreadable(said)
    );
    let busy = r#"{"responses":[{"error":{"code":14,"message":"x"}}]}"#;
    assert!(matches!(
        google().said_picture(&reply(200, busy)),
        Answer::Unknown(_)
    ));
}

#[test]
fn asks_rekognition() {
    let asked = rekognition()
        .ask_picture(&Image::File(PNG), &how())
        .unwrap();
    assert_eq!(
        asked.uri(),
        "https://rekognition.eu-central-1.amazonaws.com/"
    );
    assert_eq!(
        header(&asked, "x-amz-target"),
        "RekognitionService.DetectModerationLabels"
    );
    assert_eq!(header(&asked, "x-amz-date"), "20261223T042640Z");
    let who = header(&asked, "authorization");
    let signed = "AWS4-HMAC-SHA256 Credential=id/20261223/eu-central-1/rekognition/aws4_request, SignedHeaders=content-type;host;x-amz-date;x-amz-security-token;x-amz-target, Signature=";
    assert!(who.starts_with(signed), "{who}");
    assert_eq!(body(&asked)["MinConfidence"], 0);
    let gif = rekognition().ask_picture(&Image::File(b"GIF89a and more bytes"), &how());
    assert_eq!(gif.unwrap_err(), Error::BadPicture("format"));
    let china = RekognitionKeys {
        id: "id".to_owned(),
        secret: SECRET.to_owned(),
        token: String::new(),
        region: "cn-north-1".to_owned(),
    };
    let asked = Rekognition::new(&china)
        .unwrap()
        .ask_picture(&Image::File(PNG), &how())
        .unwrap();
    assert_eq!(
        asked.uri(),
        "https://rekognition.cn-north-1.amazonaws.com.cn/"
    );
    assert!(!asked.headers().contains_key("x-amz-security-token"));
}

#[test]
fn rekognition_says() {
    let said = r#"{"ModerationLabels":[{"Confidence":99.0,"Name":"Violence","ParentName":"","TaxonomyLevel":1},{"Confidence":99.0,"Name":"Weapons","ParentName":"Violence","TaxonomyLevel":2},{"Confidence":50,"Name":"Brand New","ParentName":"Gambling"}],"ModerationModelVersion":"7.0"}"#;
    let answer = rekognition().said_picture(&reply(200, said));
    assert!(matches!(answer, Answer::Judged(_)));
    assert_eq!(
        short(&answer),
        [
            (Kind::Violence, Some(0.99), None, "Violence"),
            (Kind::Weapons, Some(0.99), None, "Violence/Weapons"),
            (Kind::Gambling, Some(0.5), None, "Gambling/Brand New"),
        ]
    );
    let nothing = r#"{"ModerationLabels":[],"ModerationModelVersion":"7.0"}"#;
    assert_eq!(
        rekognition().said_picture(&reply(200, nothing)),
        Answer::Judged(vec![])
    );
}

/// What went wrong, for a text and for a picture of each service.
#[test]
fn errors() {
    let text = piece("bad");
    let sort = |answer: Answer| match answer {
        Answer::Judged(_) => "judged",
        Answer::Half(..) => "half",
        Answer::Unreadable(_) => "unreadable",
        Answer::Broken(_) => "broken",
        Answer::Unknown(_) => "unknown",
    };
    let ali = |code: u16| json!({"Code": code, "Msg": "m"}).to_string();
    for (code, want) in [
        (400, "broken"),
        (408, "broken"),
        (406, "unreadable"),
        (407, "unreadable"),
        (403, "unknown"),
        (404, "unknown"),
        (500, "unknown"),
        (588, "unknown"),
    ] {
        assert_eq!(
            sort(aliyun().said_picture(&reply(200, &ali(code)))),
            want,
            "{code}"
        );
    }
    let ali = r#"{"Code":"InvalidAccessKeyId.NotFound","Message":"m"}"#;
    assert_eq!(sort(aliyun().said_text(&text, &reply(404, ali))), "broken");
    let ali = r#"{"Code":"Throttling.User","Message":"m"}"#;
    assert_eq!(sort(aliyun().said_text(&text, &reply(400, ali))), "unknown");

    for (code, want) in [
        ("AuthFailure.SignatureFailure", "broken"),
        ("UnauthorizedOperation.Unauthorized", "broken"),
        ("InvalidParameterValue.InvalidContent", "broken"),
        ("InvalidParameterValue.InvalidImageContent", "unreadable"),
        ("InvalidParameter.ImageAspectRatioTooLarge", "unreadable"),
        ("InvalidParameterValue.InvalidFileContentSize", "unreadable"),
        ("ResourceUnavailable.InvalidImageContent", "unreadable"),
        ("ResourceUnavailable.ImageDownloadError", "unknown"),
        ("RequestLimitExceeded", "unknown"),
        ("InternalError.ErrTextTimeOut", "unknown"),
    ] {
        let said = json!({"Response": {"Error": {"Code": code, "Message": "m"}, "RequestId": "x"}});
        let answer = tencent().said_picture(&reply(200, &said.to_string()));
        assert_eq!(sort(answer), want, "{code}");
    }

    let said = r#"{"error":{"code":"InvalidRequestBody","message":"m"}}"#;
    assert_eq!(sort(azure().said_picture(&reply(400, said))), "unreadable");
    assert_eq!(sort(azure().said_text(&text, &reply(400, said))), "broken");
    assert_eq!(sort(azure().said_text(&text, &reply(401, said))), "broken");
    assert_eq!(sort(azure().said_text(&text, &reply(429, said))), "unknown");
    assert_eq!(sort(azure().said_text(&text, &reply(503, said))), "unknown");

    let said =
        r#"{"error":{"code":400,"message":"API key not valid.","status":"INVALID_ARGUMENT"}}"#;
    assert_eq!(sort(google().said_text(&text, &reply(400, said))), "broken");
    assert_eq!(sort(google().said_picture(&reply(403, said))), "broken");
    assert_eq!(sort(google().said_picture(&reply(429, said))), "unknown");

    for (code, want) in [
        ("InvalidImageFormatException", "unreadable"),
        ("ImageTooLargeException", "unreadable"),
        ("ThrottlingException", "unknown"),
        (
            "com.amazonaws.rekognition#ProvisionedThroughputExceededException",
            "unknown",
        ),
        ("AccessDeniedException", "broken"),
        ("UnrecognizedClientException", "broken"),
    ] {
        let said = json!({"__type": code, "Message": "m"}).to_string();
        assert_eq!(
            sort(rekognition().said_picture(&reply(400, &said))),
            want,
            "{code}"
        );
    }
}

/// Whatever is no answer never looks like "nothing found".
#[test]
fn never_clean_by_mistake() {
    let text = piece("bad");
    let large = format!("{{\"a\":\"{}\"}}", "a".repeat(5 * 1024 * 1024));
    for provider in all() {
        for body in [
            "",
            "{}",
            "[]",
            "null",
            "<html>",
            "{\"Code\":200}",
            "{\"Response\":{}}",
            "{\"responses\":[]}",
            "{\"responses\":[{}]}",
            "{\"Code\":200,\"Data\":{}}",
            "{\"categoriesAnalysis\":[]}",
            "{\"moderationCategories\":[]}",
            &large,
        ] {
            for status in [200, 204, 302, 400, 404, 500, 502] {
                let answers = [
                    provider.said_text(&text, &reply(status, body)),
                    provider.said_picture(&reply(status, body)),
                ];
                for answer in answers {
                    let clean = matches!(&answer, Answer::Judged(_));
                    assert!(
                        !clean,
                        "{} {status} {body:.40}: {answer:?}",
                        provider.name()
                    );
                }
            }
        }
    }
}

#[test]
fn long_texts() {
    let azure = azure();
    let long = "Many words, and then some more. ".repeat(1000);
    let pieces = azure.pieces(&long).unwrap();
    assert_eq!(pieces.len(), 4);
    let mut end = 0;
    for piece in &pieces {
        assert!(piece.text.chars().count() <= 10_000);
        assert_eq!(&long[piece.from..piece.from + piece.text.len()], piece.text);
        assert!(piece.from <= end, "a gap");
        assert!(end == 0 || end - piece.from >= 100, "nothing in common");
        end = piece.from + piece.text.len();
        assert!(piece.text.trim_end().ends_with('.'));
    }
    assert_eq!(end, long.len());
    // No place to cut, letters of three bytes.
    let long = "坏".repeat(25_000);
    let pieces = azure.pieces(&long).unwrap();
    assert_eq!(
        pieces.iter().map(|p| p.text.chars().count()).max(),
        Some(10_000)
    );
    let last = pieces.last().unwrap();
    assert_eq!(last.from + last.text.len(), long.len());
    assert_eq!(azure.pieces("short").unwrap(), [piece("short")]);
    assert_eq!(azure.pieces(" \n").unwrap(), []);
    // Of long blanks there is none either, and nothing is lost.
    for provider in all().iter().take(4) {
        let most = provider.letters();
        for blank in [most / 2, most - 1, most, most + 50, most * 2, most * 3] {
            for (first, last) in [("start", "end"), ("", "end"), ("start", "")] {
                let text = format!("{first}{}{last}", " ".repeat(blank));
                let pieces = provider.pieces(&text).unwrap();
                for piece in &pieces {
                    provider.ask_text(piece, &how()).unwrap();
                    assert_eq!(&text[piece.from..piece.from + piece.text.len()], piece.text);
                }
                for word in [first, last] {
                    assert!(pieces.iter().any(|p| p.text.contains(word)), "{word}");
                }
            }
        }
    }
    assert_eq!(
        azure.pieces(&"a".repeat(1024 * 1024 + 1)).unwrap_err(),
        Error::TooMuch("text")
    );
}

#[test]
fn not_offered() {
    let how = how();
    assert_eq!(
        rekognition().pieces("a").unwrap_err(),
        Error::NotOffered("text")
    );
    assert_eq!(
        rekognition().ask_text(&piece("a"), &how).unwrap_err(),
        Error::NotOffered("text")
    );
    let at = Image::At(PLACE);
    for provider in [
        Box::new(azure()) as Box<dyn Provider>,
        Box::new(google()),
        Box::new(rekognition()),
    ] {
        assert_eq!(
            provider.ask_picture(&at, &how).unwrap_err(),
            Error::NotOffered("address")
        );
    }
    let takes: Vec<_> = all()
        .iter()
        .map(|p| (p.name(), p.letters() > 0, p.fit().is_some()))
        .collect();
    assert_eq!(
        takes,
        [
            ("aliyun", true, false),
            ("tencent", true, true),
            ("azure", true, true),
            ("google", true, true),
            ("rekognition", false, true),
        ]
    );
}

#[test]
fn bad_questions() {
    let how = how();
    for provider in all().iter().take(4) {
        let ask = |text: &str| provider.ask_text(&piece(text), &how).unwrap_err();
        assert_eq!(ask(" "), Error::BadField("text"));
        assert_eq!(ask(&"a".repeat(10_001)), Error::TooMuch("text"));
    }
    for provider in all().iter().skip(1) {
        let ask = |file: &[u8]| provider.ask_picture(&Image::File(file), &how).unwrap_err();
        assert_eq!(ask(b"tiny"), Error::BadPicture("damaged"));
        assert_eq!(ask(&vec![0; 11_000_000]), Error::TooMuch("picture"));
    }
    for at in ["ftp://example.com/a", "/a.jpg", "https://example.com/a b"] {
        let error = tencent().ask_picture(&Image::At(at), &how).unwrap_err();
        assert_eq!(error, Error::BadField("address"));
    }
    let never = How {
        now: Timestamp::UNIX_EPOCH,
        ..how
    };
    assert_eq!(
        tencent().ask_text(&piece("a"), &never).unwrap_err(),
        Error::BadField("now")
    );
}

#[test]
fn bad_keys() {
    let ali = |change: fn(&mut AliyunKeys)| {
        let mut keys = AliyunKeys {
            id: "id".to_owned(),
            secret: SECRET.to_owned(),
            ..AliyunKeys::default()
        };
        change(&mut keys);
        Aliyun::new(&keys).err()
    };
    assert_eq!(ali(|_| ()), None);
    assert_eq!(ali(|k| k.id.clear()), Some(Error::BadKey("id")));
    assert_eq!(ali(|k| k.secret.push('\n')), Some(Error::BadKey("secret")));
    assert_eq!(
        ali(|k| k.region = "a.b".to_owned()),
        Some(Error::BadKey("region"))
    );
    assert_eq!(ali(|k| k.text.clear()), Some(Error::BadKey("text")));
    assert_eq!(ali(|k| k.picture.clear()), Some(Error::BadKey("picture")));
    assert_eq!(ali(|k| k.frames = 0), Some(Error::BadKey("frames")));
    let keys = TencentKeys {
        id: "id".to_owned(),
        secret: SECRET.to_owned(),
        frames: 101,
        ..TencentKeys::default()
    };
    assert_eq!(Tencent::new(&keys).err(), Some(Error::BadKey("frames")));
    for endpoint in [
        "",
        "http://example.com",
        "https://",
        "https://example.com/a",
        "https://a@b",
    ] {
        let keys = AzureKeys {
            key: SECRET.to_owned(),
            endpoint: endpoint.to_owned(),
        };
        assert_eq!(
            Azure::new(&keys).err(),
            Some(Error::BadKey("endpoint")),
            "{endpoint}"
        );
    }
    assert_eq!(
        Google::new(&GoogleKeys::default()).err(),
        Some(Error::BadKey("key"))
    );
    assert_eq!(
        Tencent::new(&TencentKeys::default()).err(),
        Some(Error::BadKey("id"))
    );
    let mut keys = RekognitionKeys {
        id: "id".to_owned(),
        secret: SECRET.to_owned(),
        token: "a b".to_owned(),
        region: String::new(),
    };
    let error = |keys: &RekognitionKeys| Rekognition::new(keys).err();
    assert_eq!(error(&keys), Some(Error::BadKey("token")));
    keys.token.clear();
    assert_eq!(error(&keys), Some(Error::BadKey("region")));
    assert_eq!(
        Rekognition::new(&RekognitionKeys::default()).err(),
        Some(Error::BadKey("id"))
    );
}

#[test]
fn keys_are_not_shown() {
    let how = how();
    let shown = [
        format!(
            "{:?}{:?}{:?}{:?}{:?}",
            aliyun(),
            tencent(),
            azure(),
            google(),
            rekognition()
        ),
        format!("{:?}", azure().ask_text(&piece("a"), &how).unwrap()),
        format!("{:?}", google().ask_text(&piece("a"), &how).unwrap()),
        format!(
            "{:?}",
            rekognition().ask_picture(&Image::File(PNG), &how).unwrap()
        ),
    ];
    for shown in shown {
        assert!(
            !shown.contains(SECRET) && !shown.contains("not-a-real-token"),
            "{shown}"
        );
    }
}

#[test]
fn no_answer() {
    let Answer::Unknown(said) = Answer::none() else {
        panic!()
    };
    assert_eq!(said.code, "no_answer");
    assert_eq!(Answer::none().findings(), []);
}
