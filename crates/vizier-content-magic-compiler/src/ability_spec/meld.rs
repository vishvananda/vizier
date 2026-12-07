//! The printed names are validated against the single typed meld relationship.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeldSpec {
    pub partner: String,
    pub result: String,
    pub attacking: bool,
}
