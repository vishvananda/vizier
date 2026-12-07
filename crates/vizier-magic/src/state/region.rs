//! Magic's zone vocabulary over the kernel's region model.

pub use vizier_engine::region::{
    ObjectLocation, RegionContainerRef, RegionOrder, RegionScope, VisibilityPolicy,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ZoneKind {
    Library,
    Hand,
    Graveyard,
    Battlefield,
    Stack,
    Exile,
    Command,
    Ante,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionContainerKind {
    PlanarDeck,
    SchemeDeck,
    AttractionDeck,
    FaceDownGroup,
    Sprocket,
}

pub type RegionContainerState = vizier_engine::region::RegionContainerState<RegionContainerKind>;
pub type RegionState = vizier_engine::region::RegionState<ZoneKind, RegionContainerKind>;
