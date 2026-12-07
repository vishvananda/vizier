//! Observe the declaration event after its costs, attacking facts and taps.
//! Preview uses the canonical reducer and leaves the authoritative root unchanged.
use super::super::command::BoundaryPlan;
use super::super::triggers::ObservedTrigger;
use super::super::{EngineFault, MagicCommandMeta, MagicEngine};
use crate::state::{AttackOrigin, RuleTag, RulesSource};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn observe(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    attackers: &[ObjectId],
    defender: PlayerId,
    boundary: &BoundaryPlan,
) -> Result<Vec<ObservedTrigger>, EngineFault> {
    if attackers.is_empty() {
        return Ok(Vec::new());
    }
    let caused_by = engine.state.next_event;
    let staged =
        engine.preview_boundary_prefix(meta, RulesSource::Rule(RuleTag(30)), boundary.clone())?;
    engine.query_staged_state(staged, |query| {
        let assignments = query
            .active_flow()
            .combat
            .as_ref()
            .map_or(&[][..], |combat| combat.attackers.as_slice());
        let declared: Vec<_> = assignments
            .iter()
            .filter(|assignment| {
                assignment.origin == AttackOrigin::Declared
                    && attackers.contains(&assignment.attacker)
            })
            .map(|assignment| assignment.attacker)
            .collect();
        super::super::combat_partition::observe_declared_attackers(
            query,
            &declared,
            defender,
            caused_by,
            assignments,
        )
    })
}
