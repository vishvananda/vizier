//! Static region rules, shared by production topology construction and rebinding.
//! Object membership, order contents and knowledge epochs belong to region state.
//! The generic rules live in the kernel; these are Magic's instantiations.

use super::{FlowId, RegionContainerKind, ZoneKind};

pub type RegionConfiguration<F = FlowId> = vizier_engine::region::RegionConfiguration<ZoneKind, F>;
pub type RegionContainerConfiguration =
    vizier_engine::region::RegionContainerConfiguration<RegionContainerKind>;
