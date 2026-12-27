use vizier_rules::Operation;

use crate::state::{CharacteristicRules, MagicState, ObjectRole, RegionOrder, TargetRef};

pub(super) fn objects_above_source_in(
    state: &MagicState,
    context: crate::state::FlowContext<'_>,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    source: &TargetRef,
    permanent_types: &[vizier_content_magic::PermanentType],
    next_only: bool,
) -> Result<i64, super::EngineFault> {
    let TargetRef::Object(source) = source else {
        return Ok(0);
    };
    let Some(object) = context.object(*source) else {
        return Ok(0);
    };
    if !matches!(object.role, ObjectRole::ZoneCard) || object.location.container.is_some() {
        return Ok(0);
    }
    let Some(region) = context.instance().regions.get(object.location.region) else {
        return Ok(0);
    };
    let Some(position) = region
        .loose_objects
        .iter()
        .position(|candidate| candidate == source)
    else {
        return Ok(0);
    };
    // The nearest card above is the first one toward the top.
    let reach = if next_only { 1 } else { usize::MAX };
    let candidates = match region.order {
        RegionOrder::TopAtEnd => {
            let above = &region.loose_objects[position + 1..];
            &above[..above.len().min(reach)]
        }
        RegionOrder::TopAtStart => {
            let above = &region.loose_objects[..position];
            &above[above.len().saturating_sub(reach)..]
        }
        _ => return Ok(0),
    };
    let required = permanent_types
        .iter()
        .filter_map(|permanent_type| {
            pack.catalog()
                .registries
                .card_types
                .id_for(permanent_type.oracle_name())
        })
        .collect::<Vec<_>>();
    if required.is_empty() {
        return Ok(0);
    }
    let mut count = 0_i64;
    for candidate in candidates {
        let current =
            crate::state::derive_characteristics(state, pack.catalog(), rules, *candidate)
                .map_err(|_| super::EngineFault::Characteristics)?;
        if current
            .type_line
            .card_types
            .iter()
            .any(|card_type| required.contains(card_type))
        {
            count = count
                .checked_add(1)
                .ok_or(super::EngineFault::ProgramEvaluation)?;
        }
    }
    Ok(count)
}

pub(super) fn definition_has_action(
    pack: &crate::CardPack,
    ability: &vizier_content_magic::AbilityDefinition,
    action: vizier_rules::ActionKind,
) -> bool {
    ability
        .programs
        .resolution
        .and_then(|program| pack.catalog().program(program))
        .is_some_and(|program| {
            program.operations.iter().any(|candidate| {
                matches!(
                    candidate,
                    Operation::ApplyAction { kind, .. } if *kind == action
                )
            })
        })
}
