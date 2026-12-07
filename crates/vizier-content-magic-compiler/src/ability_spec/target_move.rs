use crate::{AbilityAst, ZoneMoveDestination};

/// Effects applied to the successor only if a targeted move reaches its destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetMoveSpec {
    pub destination: ZoneMoveDestination,
    /// The ability controller chooses whether to perform this move at resolution.
    pub optional: bool,
    pub granted: Option<Box<GrantedMoveAbility>>,
    pub exile_on_departure: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantedMoveAbility {
    pub ability: AbilityAst,
    pub syntax: &'static str,
    pub mechanic: &'static str,
    pub ordinal: u32,
}

impl From<ZoneMoveDestination> for TargetMoveSpec {
    fn from(destination: ZoneMoveDestination) -> Self {
        Self {
            destination,
            optional: false,
            granted: None,
            exile_on_departure: false,
        }
    }
}
