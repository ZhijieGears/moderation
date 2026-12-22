/// What pictures a service takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit {
    /// The longest side, in pixels.
    pub most: u32,
    /// The shortest side, in pixels.
    pub least: u32,
    /// The largest file, in bytes.
    pub bytes: usize,
}
