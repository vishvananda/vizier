#![forbid(clippy::wildcard_enum_match_arm)]
//! Announcement values share production vocabularies. Target occurrence IDs are
//! replaced by group positions; reconstruction allocates fresh local occurrences.
use std::collections::BTreeMap;

use super::{SemanticObjectReferences, SemanticReferenceTarget, SimulationError};
use crate::state::{
    DivisionAssignment, GameInt, ModeId, StackChoices, TargetGroup, TargetOccurrenceId, TargetRef,
    TargetSpecId, VariableId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticDivision {
    pub group: u16,
    pub target: u16,
    pub amount: GameInt,
}

/// Immutable splice text and the chooser-visible source until casting commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticSplicedText {
    pub face: vizier_content_magic::FaceDefId,
    pub ability_ordinal: u32,
    pub source: Option<super::SemanticObjectReference>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the announcement flags track independent elections"
)]
pub struct SemanticAnnouncementChoices {
    pub collect_evidence: Option<(u16, Vec<super::SemanticObjectReference>)>,
    pub splices: Vec<SemanticSplicedText>,
    pub gift: crate::state::GiftPromise,
    pub mode_chooser: Option<vizier_core::PlayerId>,
    pub target_chooser: Option<vizier_core::PlayerId>,
    pub cost_recipient: Option<vizier_core::PlayerId>,
    /// Caster of this spell in their own main phase; copies were never cast.
    pub main_phase_caster: Option<vizier_core::PlayerId>,
    pub held_as_cast: bool,
    pub cast_outside_sorcery_timing: crate::state::CastTiming,
    pub times_kicked: u32,
    pub second_kicker: crate::state::SecondKickerPayment,
    pub replicate_payments: BTreeMap<vizier_content_magic::AbilityDefId, u32>,
    pub teamwork_paid: crate::state::TeamworkPayment,
    pub bargained: crate::state::BargainPayment,
    pub casualty_paid: crate::state::CasualtyPayment,
    pub offspring: crate::state::OffspringCost,
    pub buyback_paid: bool,
    pub evoked: bool,
    /// The surge alternative cost was elected before this spell was counted.
    pub web_slinging: bool,
    pub surged: crate::state::SurgeCost,
    pub offered: Option<vizier_content_magic::AbilityDefId>,
    pub waiver_declined: bool,
    pub emerged: crate::state::EmergeCost,
    pub warped: crate::state::WarpCost,
    pub blitzed: crate::state::BlitzCost,
    pub dashed: crate::state::DashCost,
    /// The spell elected its conditional freerunning alternative mana cost.
    pub freerunning: crate::state::FreerunningCost,
    pub prowl: crate::state::ProwlCost,
    pub spectacle: crate::state::SpectacleCost,
    pub sneak: Option<crate::state::SneakCostElection>,
    pub modes: Vec<ModeId>,
    pub empty_modes_selected: bool,
    pub variables: Vec<(VariableId, GameInt)>,
    /// Production target-spec IDs, in the reference component's group order.
    pub restrictions: Vec<TargetSpecId>,
    pub divisions: Vec<SemanticDivision>,
}

pub(super) fn export(
    choices: &StackChoices,
    ordered_permitted: bool,
    mut reference: impl FnMut(
        &crate::state::ObjectReference,
    ) -> Result<super::SemanticObjectReference, SimulationError>,
) -> Result<SemanticAnnouncementChoices, SimulationError> {
    validate(choices, ordered_permitted)?;
    let groups = choices
        .target_groups
        .iter()
        .zip(0u16..)
        .map(|(group, index)| (group.occurrence, index))
        .collect::<BTreeMap<_, _>>();
    Ok(SemanticAnnouncementChoices {
        collect_evidence: choices
            .collect_evidence()
            .map(|(minimum, selected)| {
                Ok::<_, SimulationError>((
                    *minimum,
                    selected
                        .iter()
                        .map(&mut reference)
                        .collect::<Result<_, _>>()?,
                ))
            })
            .transpose()?,
        splices: choices
            .splices()
            .iter()
            .map(|text| {
                Ok(SemanticSplicedText {
                    face: text.face,
                    ability_ordinal: text.ability_ordinal,
                    source: text
                        .announcement_source
                        .map(|id| reference(&crate::state::ObjectReference::Live(id)))
                        .transpose()?,
                })
            })
            .collect::<Result<_, SimulationError>>()?,
        gift: choices.gift,
        mode_chooser: choices.mode_chooser(),
        target_chooser: choices.target_chooser(),
        cost_recipient: choices.cost_recipient(),
        main_phase_caster: choices.main_phase_caster(),
        held_as_cast: choices.held_as_cast,
        cast_outside_sorcery_timing: choices.cast_outside_sorcery_timing,
        times_kicked: choices.times_kicked,
        second_kicker: choices.second_kicker,
        replicate_payments: choices.replicate_payments().clone(),
        teamwork_paid: choices.teamwork_paid,
        bargained: choices.bargained,
        casualty_paid: choices.casualty_paid,
        offspring: choices.offspring,
        buyback_paid: choices.buyback_paid,
        evoked: choices.evoked,
        web_slinging: choices.web_slinging,
        surged: choices.surged,
        offered: choices.offered,
        waiver_declined: choices.waiver_declined,
        emerged: choices.emerged,
        warped: choices.warped,
        blitzed: choices.blitzed,
        dashed: choices.dashed,
        freerunning: choices.freerunning,
        prowl: choices.prowl,
        spectacle: choices.spectacle,
        sneak: choices.sneak,
        modes: choices.modes.clone(),
        empty_modes_selected: choices.empty_modes_selected,
        variables: choices
            .variables
            .iter()
            .map(|(id, value)| (*id, *value))
            .collect(),
        restrictions: choices
            .target_groups
            .iter()
            .map(|group| group.restriction)
            .collect(),
        divisions: choices
            .divisions
            .iter()
            .map(|division| SemanticDivision {
                group: groups[&division.occurrence],
                target: division.target_index,
                amount: division.amount,
            })
            .collect(),
    })
}

pub(super) fn validate(
    choices: &StackChoices,
    ordered_permitted: bool,
) -> Result<(), SimulationError> {
    if choices.splices().len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choices
            .collect_evidence()
            .is_some_and(|(_, rows)| rows.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS)
    {
        return Err(SimulationError::WorkBudget);
    }
    check_size(
        choices.modes.len(),
        choices.variables.len(),
        choices.target_groups.len(),
        choices.divisions.len(),
    )?;
    // The reference graph binds each selected object. The caller supplies
    // the rule-specific permission for this recipient to see the selection.
    if !choices.ordered_objects.is_empty() && !ordered_permitted {
        return Err(SimulationError::IncompleteKnowledge);
    }
    crate::state::validate_stack_choices(choices)
        .map_err(|_| SimulationError::InvalidObservation)?;
    if choices
        .target_groups
        .iter()
        .map(|group| group.targets.len())
        .fold(0usize, usize::saturating_add)
        > crate::MAX_ENUMERATED_TARGET_POSITIONS
    {
        return Err(SimulationError::WorkBudget);
    }
    Ok(())
}

impl SemanticAnnouncementChoices {
    /// Construct only the announcement choices using already-mapped local target
    /// identities. This does not validate current legality: historical targets
    /// may legitimately have departed. State/content validation and the real
    /// resolver retain those responsibilities. No mana or other cost is replayed.
    ///
    /// # Errors
    /// Rejects oversized, inconsistent or structurally invalid choices, and
    /// propagates missing independent-local target bindings from the callback.
    pub fn reconstruct(
        &self,
        references: &SemanticObjectReferences,
        mut target: impl FnMut(&SemanticReferenceTarget) -> Result<TargetRef, SimulationError>,
        mut object: impl FnMut(
            &super::SemanticObjectReference,
        ) -> Result<crate::state::ObjectReference, SimulationError>,
    ) -> Result<StackChoices, SimulationError> {
        if self
            .collect_evidence
            .as_ref()
            .is_some_and(|(_, rows)| rows.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS)
            || self.splices.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            || references.ordered.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
        {
            return Err(SimulationError::WorkBudget);
        }
        check_size(
            self.modes.len(),
            self.variables.len(),
            self.restrictions.len(),
            self.divisions.len(),
        )?;
        if self.restrictions.len() != references.target_groups.len() {
            return Err(SimulationError::InvalidObservation);
        }
        if references
            .target_groups
            .iter()
            .map(Vec::len)
            .fold(0usize, usize::saturating_add)
            > crate::MAX_ENUMERATED_TARGET_POSITIONS
        {
            return Err(SimulationError::WorkBudget);
        }
        let mut variables = BTreeMap::new();
        for (id, value) in &self.variables {
            if variables.insert(*id, *value).is_some() {
                return Err(SimulationError::InvalidObservation);
            }
        }
        let target_groups = references
            .target_groups
            .iter()
            .zip(&self.restrictions)
            .enumerate()
            .map(|(index, (targets, restriction))| {
                Ok(TargetGroup {
                    occurrence: TargetOccurrenceId(index as u64 + 1),
                    restriction: *restriction,
                    targets: targets.iter().map(&mut target).collect::<Result<_, _>>()?,
                })
            })
            .collect::<Result<_, SimulationError>>()?;
        let extras = crate::state::StackChoiceExtras {
            // A payment names its counters inside one command.
            counter_picks: Vec::new(),
            collect_evidence: self
                .collect_evidence
                .as_ref()
                .map(|(minimum, selected)| {
                    Ok::<_, SimulationError>((
                        *minimum,
                        selected.iter().map(&mut object).collect::<Result<_, _>>()?,
                    ))
                })
                .transpose()?,
            splices: self
                .splices
                .iter()
                .map(|text| {
                    Ok(crate::state::SplicedText {
                        face: text.face,
                        ability_ordinal: text.ability_ordinal,
                        announcement_source: text
                            .source
                            .as_ref()
                            .map(|source| match object(source)? {
                                crate::state::ObjectReference::Live(id) => Ok(id),
                                crate::state::ObjectReference::LastKnown(_) => {
                                    Err(SimulationError::InvalidObservation)
                                }
                            })
                            .transpose()?,
                    })
                })
                .collect::<Result<_, SimulationError>>()?,
            mode_chooser: self.mode_chooser,
            target_chooser: self.target_chooser,
            cost_recipient: self.cost_recipient,
            main_phase_caster: self.main_phase_caster,
            replicate_payments: self.replicate_payments.clone(),
            sneak_defender: super::super::sneak_recipient::reconstruct_defender(
                references.sneak_defender.as_ref(),
                &mut object,
            )?,
        };
        let choices = StackChoices {
            gift: self.gift,
            held_as_cast: self.held_as_cast,
            cast_outside_sorcery_timing: self.cast_outside_sorcery_timing,
            times_kicked: self.times_kicked,
            second_kicker: self.second_kicker,
            teamwork_paid: self.teamwork_paid,
            bargained: self.bargained,
            casualty_paid: self.casualty_paid,
            offspring: self.offspring,
            buyback_paid: self.buyback_paid,
            evoked: self.evoked,
            web_slinging: self.web_slinging,
            surged: self.surged,
            offered: self.offered,
            waiver_declined: self.waiver_declined,
            emerged: self.emerged,
            warped: self.warped,
            blitzed: self.blitzed,
            dashed: self.dashed,
            freerunning: self.freerunning,
            prowl: self.prowl,
            spectacle: self.spectacle,
            sneak: self.sneak,
            modes: self.modes.clone(),
            empty_modes_selected: self.empty_modes_selected,
            variables,
            target_groups,
            divisions: self
                .divisions
                .iter()
                .map(|division| DivisionAssignment {
                    occurrence: TargetOccurrenceId(u64::from(division.group) + 1),
                    target_index: division.target,
                    amount: division.amount,
                })
                .collect(),
            // A selection names the object itself rather than a target: it
            // may have left already, the sacrificed permanent being the
            // ordinary case, and a departed object is no legal target.
            ordered_objects: references
                .ordered
                .iter()
                .map(|entry| match entry {
                    SemanticReferenceTarget::Object(reference) => object(reference),
                    SemanticReferenceTarget::Player(_)
                    | SemanticReferenceTarget::Team(_)
                    | SemanticReferenceTarget::DepartedAbility => {
                        Err(SimulationError::InvalidObservation)
                    }
                })
                .collect::<Result<_, SimulationError>>()?,
            extras: (!extras.is_empty()).then(|| Box::new(extras)),
        };
        crate::state::validate_stack_choices(&choices)
            .map_err(|_| SimulationError::InvalidObservation)?;
        Ok(choices)
    }
}

fn check_size(
    modes: usize,
    variables: usize,
    groups: usize,
    divisions: usize,
) -> Result<(), SimulationError> {
    if modes > crate::MAX_ENUMERATED_DECISION_MODES
        || variables > crate::MAX_ENUMERATED_DECISION_VARIABLES
        || groups > crate::MAX_ENUMERATED_TARGET_GROUPS
        || divisions > crate::MAX_ENUMERATED_TARGET_POSITIONS
    {
        return Err(SimulationError::WorkBudget);
    }
    Ok(())
}

#[cfg(test)]
#[path = "semantic_announcements_tests.rs"]
mod tests;
