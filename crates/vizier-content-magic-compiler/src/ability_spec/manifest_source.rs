#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestSource {
    LibraryTop,
    Hand,
    /// Inspect two library cards, manifest one and bury the remainder.
    Dread,
}
