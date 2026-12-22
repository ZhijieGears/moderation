#![cfg_attr(
    all(
        feature = "pictures",
        feature = "aliyun",
        feature = "tencent",
        feature = "azure",
        feature = "google",
        feature = "rekognition"
    ),
    doc = include_str!("../README.md")
)]
#![cfg_attr(
    not(all(
        feature = "pictures",
        feature = "aliyun",
        feature = "tencent",
        feature = "azure",
        feature = "google",
        feature = "rekognition"
    )),
    doc = "Says whether what the public writes and uploads may be shown."
)]

mod error;
#[cfg(any(feature = "pictures", feature = "online"))]
mod fit;
mod fold;
#[cfg(any(feature = "aliyun", feature = "tencent", feature = "rekognition"))]
mod hex;
mod kind;
#[cfg(feature = "online")]
mod online;
#[cfg(feature = "pictures")]
mod picture;
mod rules;
mod seen;
mod signs;
#[cfg(feature = "online")]
#[cfg_attr(
    not(all(
        feature = "aliyun",
        feature = "tencent",
        feature = "azure",
        feature = "rekognition"
    )),
    allow(dead_code, reason = "each service needs only a part")
)]
mod wire;
mod words;

#[cfg(feature = "aliyun")]
mod aliyun;
#[cfg(feature = "azure")]
mod azure;
#[cfg(feature = "google")]
mod google;
#[cfg(feature = "rekognition")]
mod rekognition;
#[cfg(feature = "tencent")]
mod tencent;

#[cfg(feature = "aliyun")]
pub use aliyun::{Aliyun, AliyunKeys};
#[cfg(feature = "azure")]
pub use azure::{Azure, AzureKeys};
pub use error::Error;
#[cfg(any(feature = "pictures", feature = "online"))]
pub use fit::Fit;
#[cfg(feature = "google")]
pub use google::{Google, GoogleKeys};
pub use kind::{Act, Kind};
#[cfg(feature = "online")]
pub use online::{Answer, Finding, How, Image, Piece, Provider, Said};
#[cfg(feature = "pictures")]
pub use picture::{Picture, PicturePrint};
#[cfg(feature = "rekognition")]
pub use rekognition::{Rekognition, RekognitionKeys};
pub use rules::{Case, Reason, Rules, Seen, Source, Verdict};
pub use seen::TextPrint;
pub use signs::{Sign, SignKind, Signs};
#[cfg(feature = "tencent")]
pub use tencent::{Tencent, TencentKeys};
pub use words::{Hit, Word, Words};
