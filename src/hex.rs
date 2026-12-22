use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::hmac::{HMAC_SHA256, Key, sign};

pub(crate) fn hex(bytes: &[u8]) -> String {
    let digit = |n: u8| char::from_digit(u32::from(n), 16).unwrap_or('0');
    let both = |b: &u8| [digit(b >> 4), digit(b & 15)];
    bytes.iter().flat_map(both).collect()
}

/// SHA-256 in small letters.
pub(crate) fn hash(text: &str) -> String {
    hex(digest(&SHA256, text.as_bytes()).as_ref())
}

/// HMAC with SHA-256, each result the key for the next part.
pub(crate) fn chain(key: &[u8], parts: &[&str]) -> Vec<u8> {
    let mut key = key.to_vec();
    for part in parts {
        key = sign(&Key::new(HMAC_SHA256, &key), part.as_bytes())
            .as_ref()
            .to_vec();
    }
    key
}
