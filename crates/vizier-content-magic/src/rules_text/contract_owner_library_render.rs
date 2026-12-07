//! Render owner-library placement from the checked movement program.
use crate::{AbilityZone, TargetPredicate};

use super::super::{
    fragments::target_zone_card_phrase,
    trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix},
};
use super::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, RulesTextErrorKind, RulesTextToken,
    TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase,
};
use vizier_rules::{
    ActionKind, IterationAuthority, Operation, Program, QueryKind, RegionKind, Register,
    SelectorKind,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
    bottom: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("target to owner library edge");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if target.maximum != 1 || !matches_program(program, target.minimum, bottom) {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if let Some(trigger) = ability.trigger.as_deref() {
        if !matches!(
            append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?,
            SimpleTriggerContext::SourceEnters
                | SimpleTriggerContext::SourceDies
                | SimpleTriggerContext::SourceLeaves
        ) {
            return Err(invalid());
        }
        output.text(", put ");
    } else {
        output.text("Put ");
    }
    if target.minimum == 0 {
        output.text("up to one ");
    }
    output.text("target ");
    let your_library = match &target.predicate {
        TargetPredicate::SourceControllerZoneCards {
            zone: AbilityZone::Graveyard,
            ..
        }
        | TargetPredicate::SourceControllerZoneCardsWithAnySubtype {
            zone: AbilityZone::Graveyard,
            ..
        } => {
            output.extend(target_zone_card_phrase(catalog, target, "from")?);
            true
        }
        TargetPredicate::ZoneCards {
            zone: AbilityZone::Graveyard,
            ..
        } => {
            output.extend(target_zone_card_phrase(catalog, target, "from")?);
            false
        }
        predicate => {
            output.extend(target_phrase(catalog, target)?);
            bottom
                && matches!(
                    predicate,
                    TargetPredicate::PermanentCharacteristics {
                        owner: crate::TargetOwnerRelation::SourceController,
                        ..
                    }
                )
        }
    };
    output.text(if bottom {
        " on the bottom of "
    } else {
        " on top of "
    });
    output.text(if your_library {
        "your library."
    } else {
        "its owner's library."
    });
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(in crate::rules_text) fn render_bottom_mode(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    let [target] = ability.targets.as_slice() else {
        return None;
    };
    matches_program(program, target.minimum, true)
        .then(|| render(catalog, face, ability, program, true))
}

fn matches_program(program: &Program, minimum: u16, bottom: bool) -> bool {
    if !program.captures.is_empty() {
        return false;
    }
    let Some((Operation::Return, operations)) = program.operations.split_last() else {
        return false;
    };
    match (minimum, program.parameters.as_slice(), operations) {
        (1, [target, controller, ability], body) => {
            matches_move(body, *target, *controller, *ability, bottom)
        }
        (
            0,
            [controller, ability],
            [
                Operation::Select {
                    out: targets,
                    selector: SelectorKind::LegalTargets,
                    inputs,
                    maximum: 1,
                },
                Operation::ForEach {
                    collection,
                    item: target,
                    maximum: 1,
                    authority: IterationAuthority::FiniteCollection,
                    operations: body,
                },
            ],
        ) => {
            !bottom
                && targets == collection
                && inputs.as_slice() == [*ability]
                && matches_move(body, *target, *controller, *ability, false)
        }
        _ => false,
    }
}

fn matches_move(
    body: &[Operation],
    target: Register,
    controller: Register,
    ability: Register,
    bottom: bool,
) -> bool {
    let [
        Operation::ValidateTarget {
            target: moved,
            target_spec: 1,
        },
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(library_owner),
        },
        placement @ ..,
    ] = body
    else {
        return false;
    };
    if *moved != target || owner_inputs.as_slice() != [target] || library_owner != owner {
        return false;
    }
    if bottom {
        return matches!(
            placement,
            [Operation::ApplyAction {
                kind: ActionKind::PlaceTargetAtLibraryBottom,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            }] if inputs.as_slice() == [target, *library, controller]
        );
    }
    let [
        Operation::ConstInt {
            out: ordinal,
            value: 0,
        },
        Operation::ConstBool {
            out: grant,
            value: false,
        },
        Operation::ConstBool {
            out: exile,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::RelocateObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = placement
    else {
        return false;
    };
    inputs.as_slice()
        == [
            target, *library, controller, ability, *ordinal, *grant, *exile,
        ]
}
