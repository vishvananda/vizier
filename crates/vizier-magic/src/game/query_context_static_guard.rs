//! The guard of a static ability whose rule the engine reads from the ability
//! itself, not from a contribution (rules 604.1 and 611.3a).
//!
//! Each place that reads such a rule asks here first: the restrictions on an
//! object, the live restrictions of the battlefield, the land play
//! permissions and the costs of spells.

use vizier_content_magic::ProgramId;
use vizier_core::ObjectId;

use super::RulesQuery;
use crate::game::{EngineFault, condition_program};

impl RulesQuery<'_> {
    /// Whether the rule of a static ability of `source` applies now.
    /// `condition` is the ability's condition program; an ability without one
    /// always applies. One call runs at most one program.
    pub(in crate::game) fn static_guard_holds(
        &self,
        source: ObjectId,
        condition: Option<ProgramId>,
    ) -> Result<bool, EngineFault> {
        condition.map_or(Ok(true), |program| {
            condition_program::guard_holds(
                self.pack,
                self.state,
                self.characteristic_rules,
                source,
                program,
            )
            .map_err(|_| EngineFault::Characteristics)
        })
    }

    /// As [`Self::static_guard_holds`], for an ability of a card that has no
    /// controller.
    pub(in crate::game) fn static_zone_guard_holds(
        &self,
        source: ObjectId,
        condition: Option<ProgramId>,
    ) -> Result<bool, EngineFault> {
        condition.map_or(Ok(true), |program| {
            condition_program::zone_guard_holds(
                self.pack,
                self.state,
                self.characteristic_rules,
                source,
                program,
            )
            .map_err(|_| EngineFault::Characteristics)
        })
    }
}
