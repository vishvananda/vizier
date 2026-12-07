//! Complete mode bodies shared with the ordinary standalone effect renderers.
use vizier_rules::{
    ActionKind, DurationKind, Operation, Program, ProposalKind, RegionKind, SelectorKind,
};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TargetChooser, TargetGroupDefinition,
    TargetPredicate,
};

use super::super::{
    action_render, each_opponent_damage_render, fixed_draw_life_render, numeric_render,
    ordered_render,
    token::{RulesTextErrorKind, RulesTextToken},
};

pub(super) fn render_compound(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    if !ability.additional_costs.is_empty()
        || !ability.programs.continuous.is_empty()
        || !program.captures.is_empty()
    {
        return None;
    }
    let renderer = match program.operations.as_slice() {
        [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt { out: amount, value },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDyingCreatureExileReplacement,
                inputs: replacement,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: damage,
            },
            Operation::Return,
        ] if *value >= 0
            && program.parameters.as_slice() == [*target]
            && replacement.as_slice() == [*target, *duration]
            && damage.as_slice() == [*target, *amount]
            && matches!(ability.targets.as_slice(), [TargetGroupDefinition {
                minimum: 1, maximum: 1, maximum_source_counter: None, distinct: true,
                chooser: TargetChooser::AbilityController, predicate: TargetPredicate::PermanentTypes(types),
            }] if types.len() == 1 && catalog.registries.card_types.id_for("Creature") == types.first().copied()) =>
        {
            ordered_render::render_damage_and_exile
        }
        [
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt { out: types, .. },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: selection,
                ..
            },
            Operation::ConstBool {
                out: regeneration, ..
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: destruction,
                continuation_slot: None,
                ..
            },
            Operation::Return,
        ] if ability.targets.is_empty()
            && program.parameters.is_empty()
            && selection.as_slice() == [*region, *types]
            && destruction.as_slice() == [*objects, *regeneration] =>
        {
            action_render::render_destroy_all
        }
        _ => return None,
    };
    Some(renderer(catalog, face, ability))
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
    reminder: bool,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    if !ability.programs.continuous.is_empty() {
        if ability.programs.continuous.len() != 1 {
            return None;
        }
        let result = if ability.targets.is_empty() {
            action_render::render_object_set_pump(catalog, face, ability)
        } else {
            action_render::render_pump(catalog, face, ability)
        };
        return result.ok().map(Ok);
    }
    if matches!(
        vizier_rules::top_exile_play(program),
        Some(vizier_rules::TopExilePlay::Timed { .. })
    ) {
        let mut output = super::super::fragments::TokenBuilder::default();
        return Some(
            super::super::venture_render::exile_play_render::render_timed(
                &mut output,
                program,
                ability,
            )
            .map(|()| output.finish()),
        );
    }
    if !ability.additional_costs.is_empty() {
        return None;
    }
    if let Some(rendered) =
        super::super::earthbend_render::render_mode(catalog, face, ability, program, reminder)
    {
        return Some(rendered);
    }
    if let Some(rendered) = render_prepared_status(catalog, ability, program, reminder) {
        return Some(rendered);
    }
    if let Some(rendered) =
        super::super::action_render::render_announced_destruction(catalog, ability, program)
    {
        return Some(rendered);
    }
    if let Some(rendered) =
        super::super::contract_render::render_library_bottom_mode(catalog, face, ability, program)
    {
        return Some(rendered);
    }
    if crate::CounterPaymentSpec::fixed_mana_mode(program).is_some() {
        return Some(
            super::super::decode::ProgramDecoder::new(program).and_then(|decoder| {
                super::super::contract_render::render_counter_payment(
                    catalog,
                    face,
                    ability,
                    &decoder,
                    "stack.counter_unless_payment",
                )
            }),
        );
    }
    if ability.targets.is_empty() && mass_creature_damage(program) {
        return Some(numeric_render::render_mass_damage(catalog, face, ability));
    }
    // Route only complete mode programs to the single-effect renderers.
    let renderer = match program.operations.as_slice() {
        [
            Operation::ResolveRegion {
                kind: RegionKind::Battlefield,
                ..
            },
            Operation::ConstInt { .. },
            Operation::Select {
                selector: SelectorKind::ObjectsInRegionByCardType,
                ..
            },
            Operation::Select {
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                ..
            },
            Operation::ConstBool { value: false, .. },
            Operation::ForEach { .. },
            Operation::Return,
        ] => super::super::planeswalker_effect_render::untap,
        [
            Operation::ConstInt { .. },
            Operation::Select {
                selector: SelectorKind::PlayersInTurnOrder,
                ..
            },
            Operation::Simultaneous { .. },
            Operation::Return,
        ] => each_opponent_damage_render::render,
        [
            Operation::ValidateTarget { target_spec: 1, .. },
            Operation::ConstInt { .. },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            },
            Operation::ConstInt { .. },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                ..
            },
            Operation::Return,
        ] if matches!(
            ability.targets.as_slice(),
            [TargetGroupDefinition {
                minimum: 1,
                maximum: 1,
                maximum_source_counter: None,
                distinct: true,
                chooser: TargetChooser::AbilityController,
                predicate: TargetPredicate::Player,
            }]
        ) =>
        {
            fixed_draw_life_render::render
        }
        [
            Operation::ValidateTarget { target_spec: 1, .. },
            Operation::ConstInt { value, .. },
            Operation::CheckedNegate { .. },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                ..
            },
            Operation::Return,
        ] if *value > 0
            && matches!(
                ability.targets.as_slice(),
                [TargetGroupDefinition {
                    minimum: 1,
                    maximum: 1,
                    maximum_source_counter: None,
                    distinct: true,
                    chooser: TargetChooser::AbilityController,
                    predicate: TargetPredicate::Player | TargetPredicate::OpponentPlayer,
                }]
            ) =>
        {
            return Some(
                super::super::render::life_loss::render_targeted_life_loss_tokens(
                    catalog, face, ability, false,
                ),
            );
        }
        _ => return None,
    };
    Some(renderer(catalog, face, ability))
}

fn mass_creature_damage(program: &Program) -> bool {
    let operations = match program.operations.as_slice() {
        [Operation::ConstInt { .. }, rest @ ..] => rest,
        operations => operations,
    };
    let [
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt { .. },
        Operation::Select {
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs,
            ..
        },
        filters @ ..,
        Operation::Simultaneous { .. },
        Operation::Return,
    ] = operations
    else {
        return false;
    };
    if inputs.first() != Some(region) {
        return false;
    }
    let remaining = match filters {
        [
            Operation::ConstInt { .. },
            Operation::Select {
                selector:
                    SelectorKind::ObjectsInSetWithKeyword | SelectorKind::ObjectsInSetWithoutKeyword,
                ..
            },
            remaining @ ..,
        ] => remaining,
        filters => filters,
    };
    let remaining = if let [
        Operation::Select {
            selector: SelectorKind::ObjectsInSetAttacking,
            ..
        },
        rest @ ..,
    ] = remaining
    {
        rest
    } else {
        remaining
    };
    matches!(
        remaining,
        [] | [Operation::Select {
            selector: SelectorKind::ObjectsInSetOtherThanObject,
            ..
        }]
    )
}

// Only complete target programs qualify. A target's creature restriction and
// the typed operand must match before returning the corresponding wording.
fn render_prepared_status(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    program: &Program,
    reminder: bool,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    use super::super::fragments::TokenBuilder;
    let [
        TargetGroupDefinition {
            minimum: 1,
            maximum: 1,
            maximum_source_counter: None,
            distinct: true,
            chooser: TargetChooser::AbilityController,
            predicate: TargetPredicate::PermanentTypes(types),
            ..
        },
    ] = ability.targets.as_slice()
    else {
        return None;
    };
    if types.len() != 1
        || catalog.registries.card_types.id_for("Creature") != types.first().copied()
        || !program.captures.is_empty()
    {
        return None;
    }
    let prepared = match program.operations.as_slice() {
        [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::PrepareObject,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] if program.parameters.as_slice() == [*target] && inputs.as_slice() == [*target] => true,
        [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt { out, value },
            Operation::ApplyAction {
                kind: ActionKind::ClearObjectStatus,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] if program.parameters.as_slice() == [*target]
            && inputs.as_slice() == [*target, *out]
            && *value == vizier_rules::ObjectStatusRemoval::Prepared.operand() =>
        {
            false
        }
        _ => return None,
    };
    let mut output = TokenBuilder::default();
    output.text(if prepared {
        "Target creature becomes prepared."
    } else {
        "Target creature becomes unprepared."
    });
    if prepared && reminder {
        output.text(" (Only creatures with prepare spells can become prepared.)");
    }
    Some(Ok(output.finish()))
}
