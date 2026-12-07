use serde::Serialize;

/// The one fixed amount and recipient decoded from a creature's compiled
/// source entry damage ability.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct EntersDamageShape {
    pub(super) amount: i64,
    pub(super) recipient: &'static str,
}
