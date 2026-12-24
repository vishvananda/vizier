//! Enforce shared instruction-choice staging at the cardpack admission boundary.

use std::collections::BTreeMap;

use vizier_content_magic::DefinitionCatalog;
use vizier_rules::{
    ActionKind, HandLibraryTransfer, Program, ProgramInvocations, hand_shuffle_players,
    inspect_invocations,
};

use crate::CardPackError;

#[path = "resolution_attached_source_return_admission.rs"]
mod attached_source_return;
#[path = "resolution_condition_admission.rs"]
mod condition;
#[path = "resolution_hand_discard_admission.rs"]
pub(super) mod hand_discard;
#[path = "resolution_optional_hand_discard_admission.rs"]
pub(super) mod optional_hand_discard;

#[path = "resolution_resource_admission.rs"]
mod resource;
#[path = "resolution_target_hand_discard_admission.rs"]
mod target_hand_discard;
#[path = "resolution_whole_effect_admission.rs"]
mod whole;

pub(crate) fn verify_invocations(catalog: &DefinitionCatalog) -> Result<(), CardPackError> {
    verify_invocations_from(catalog, 0)
}

/// The caller must prove that every earlier ability and its referenced programs
/// are unchanged from an admitted runtime pack. This gate depends only on those
/// rows; new abilities must be checked even when they reference an old program.
pub(crate) fn verify_invocations_from(
    catalog: &DefinitionCatalog,
    first_ability: usize,
) -> Result<(), CardPackError> {
    debug_assert!(first_ability <= catalog.abilities.len());
    let mut inspected = BTreeMap::new();
    for definition in catalog.abilities.iter().skip(first_ability) {
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_resolution_abilities_verified_at_load(1);
        for id in condition::programs(definition) {
            if catalog
                .program(id)
                .is_some_and(|program| !condition::answered(program))
            {
                return Err(CardPackError::UnansweredCondition {
                    ability: definition.id,
                    program: id,
                });
            }
        }
        let modes = definition
            .mode_choice
            .iter()
            .flat_map(|choice| choice.modes.iter().map(|mode| mode.program));
        let payment_branches = definition.resolution_payment.iter().flat_map(|payment| {
            [payment.preparation_program, payment.alternate_program]
                .into_iter()
                .flatten()
        });
        for id in definition
            .programs
            .resolution
            .into_iter()
            .chain(modes)
            .chain(payment_branches)
        {
            let Some(program) = catalog.program(id) else {
                // Catalog linking validates references; this gate checks the
                // runtime staging of linked resolution programs.
                continue;
            };
            let invocations = inspected
                .entry(id)
                .or_insert_with(|| inspect_invocations(program));
            if attached_source_return::supports(definition, id, program, invocations) {
                continue;
            }
            if definition.programs.resolution == Some(id)
                && vizier_content_magic::aura_reattachment::host_policy(catalog, definition)
                    .is_some()
            {
                continue;
            }
            if hand_discard::supports(definition, id, program, invocations) == Some(true) {
                continue;
            }
            if optional_hand_discard::supports(definition, id, program, invocations) == Some(true)
                || target_hand_discard::supports(definition, id, program, invocations) == Some(true)
            {
                continue;
            }
            if optional_hand_discard::supports(definition, id, program, invocations) == Some(false)
                || hand_discard::supports(definition, id, program, invocations) == Some(false)
                || !whole::supports_invocation(definition, id, program, invocations)
                || !resource::supports_invocation(definition, id, program, invocations)
                || !supports_hand_transfers(program, invocations)
                || (invocations
                    .actions
                    .iter()
                    .any(|action| action.kind == ActionKind::ExileTopForPlay)
                    && vizier_rules::top_exile_play(program).is_none())
                || (super::requirements::requires_evaluator(invocations)
                    && !super::supports_invocation(definition, program)
                    && !super::supports_optional_color_invocation(definition, program)
                    && !super::asks_after_decision(definition, id, program))
                // Outside the cursor the created set would stay empty, and so
                // would the running totals.
                || ((super::creation_result::required(program)
                    || super::requirements::reads_performed_totals(program)
                    || super::reads_committed(program))
                    && !super::supports_invocation(definition, program))
            {
                return Err(CardPackError::UnsupportedResolutionInvocation {
                    ability: definition.id,
                    program: id,
                });
            }
        }
    }
    Ok(())
}

fn supports_hand_transfers(program: &Program, invocations: &ProgramInvocations) -> bool {
    invocations
        .actions
        .iter()
        .filter(|action| action.kind == ActionKind::MoveHandsToLibraries)
        .all(|action| {
            let mode = super::requirements::hand_transfer_mode(action);
            match mode {
                Some(HandLibraryTransfer::HandAndGraveyard) => action.integer_inputs.len() == 2,
                Some(HandLibraryTransfer::HandWithRestock) => {
                    hand_shuffle_players(program).is_some()
                }
                None => false,
            }
        })
}
