//! The combined face supplies meld's as-enters declarations.
use crate::game::MagicEngine;
use crate::state::{ConditionalZoneMovePlan, DesignationState};
pub(super) fn designations(plan: &ConditionalZoneMovePlan) -> &[DesignationState] {
    let ConditionalZoneMovePlan::Meld {
        entry_designations, ..
    } = plan
    else {
        unreachable!("meld operand");
    };
    entry_designations
}
pub(super) fn answer(plan: &mut ConditionalZoneMovePlan, designation: DesignationState) {
    let ConditionalZoneMovePlan::Meld {
        entry_designations, ..
    } = plan
    else {
        unreachable!("meld operand");
    };
    entry_designations.push(designation);
}

pub(super) fn physical(view: &MagicEngine, plan: &ConditionalZoneMovePlan) -> bool {
    preview(view, plan).is_some()
}

fn preview(
    view: &MagicEngine,
    plan: &ConditionalZoneMovePlan,
) -> Option<(crate::state::MagicState, crate::state::MeldJoinPlan)> {
    let ConditionalZoneMovePlan::Meld {
        requests,
        result,
        controller,
        ..
    } = plan
    else {
        return None;
    };
    let pair = view.pack.catalog().meld_pair(*result)?;
    let definitions = requests
        .iter()
        .map(|request| {
            view.state
                .active_object(request.object)?
                .representation
                .card_like()?
                .card_definition()
        })
        .collect::<Option<Vec<_>>>();
    if !definitions.is_some_and(|definitions| {
        definitions.len() == 2
            && definitions[0] != definitions[1]
            && definitions
                .iter()
                .all(|definition| pair.parts.contains(definition))
    }) {
        return None;
    }
    // Ask entry questions only when the replacement-processed exile can join.
    // Preview uses the ordinary zone-change owner and commits no mutations.
    let Ok((state, _)) = view.preview_initial_mutations(
        &view.state,
        crate::state::RulesSource::Rule(crate::state::RuleTag(42)),
        crate::state::CauseRef::Command(vizier_core::ClientCommandId(0)),
        vec![crate::state::ResolutionMutation::ZoneChanges(
            requests.clone(),
        )],
    ) else {
        return None;
    };
    let objects = requests
        .iter()
        .map(|request| {
            let component = view
                .state
                .active_object(request.object)?
                .representation
                .card_like()?
                .components()
                .first()
                .copied()?;
            state.components.get(component)?.current_object
        })
        .collect::<Option<Vec<_>>>();
    let objects = objects?;
    let join = crate::state::propose_meld_join(
        &state,
        &crate::state::ZoneChangeContext {
            catalog: view.pack.catalog(),
            characteristic_rules: &view.characteristic_rules,
        },
        [objects[0], objects[1]],
        *result,
        *controller,
        false,
    )
    .ok()??;
    Some((state, join))
}

pub(super) fn entering(
    view: &MagicEngine,
    plan: &ConditionalZoneMovePlan,
    own: Vec<vizier_content_magic::AbilityDefId>,
) -> Result<Vec<vizier_content_magic::AbilityDefId>, crate::game::EngineFault> {
    let (state, join) =
        preview(view, plan).ok_or(crate::game::EngineFault::InvalidResolutionEffect)?;
    let mut staged = view.clone();
    staged.state = state;
    staged.rules_query().entering_abilities_of_meld(&join, own)
}
