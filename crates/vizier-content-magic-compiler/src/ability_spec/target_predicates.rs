#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetSpecControllerRelation {
    Any,
    SourceController,
    OpponentOfSourceController,
    ControllerControlsBasicLand(crate::BasicLandType),
    NotSourceController,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetSpecOwnerRelation {
    Any,
    SourceController,
    OpponentOfSourceController,
}
