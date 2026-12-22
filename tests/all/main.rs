//! Everything in one program: it is linked once.

mod rules;
mod seen;
mod signs;
mod words;

#[cfg(all(
    feature = "aliyun",
    feature = "tencent",
    feature = "azure",
    feature = "google",
    feature = "rekognition"
))]
mod online;
#[cfg(feature = "pictures")]
mod picture;
