//! Modal instructions reuse ordinary decoders and renderers, without Oracle text.
use vizier_rules::{
    ActionKind, Operation, Program, ProgramKind, ProposalKind, SelectorKind, ValueType,
};

use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TargetChooser, TargetGroupDefinition,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if crate::cloak_program::decode(program).is_some_and(|instruction| {
        instruction.procedure == vizier_rules::CloakProcedure::Cards
            && instruction.amount == 1
            && instruction.bound == 1
            && !instruction.tapped
    }) {
        return Ok(vec![RulesTextToken::Text(
            "Cloak the top card of your library.".to_owned(),
        )]);
    }
    if let Some(instruction) = crate::cloak_program::decode(program) {
        match instruction.procedure {
            vizier_rules::CloakProcedure::Hand => {
                let mut output = super::fragments::TokenBuilder::default();
                output.text("Cloak a card from your hand.");
                return Ok(output.finish());
            }
            vizier_rules::CloakProcedure::Cards => {
                return super::contract_render::render_manifest(catalog, face, ability, false);
            }
            vizier_rules::CloakProcedure::TargetAndLibrary
            | vizier_rules::CloakProcedure::InspectedLibraryTop
            | vizier_rules::CloakProcedure::DisguiseSubset
            | vizier_rules::CloakProcedure::ManifestPile => {}
        }
    }
    if is_fixed_damage_then_life(program) {
        return super::numeric_render::render_targeted_damage_and_controller_life_gain(
            catalog, face, ability,
        );
    }
    if is_tap_mode(program) {
        return super::action_render::render_set_tapped(catalog, face, ability);
    }
    if has_single_required_target(ability) {
        if let Ok(tokens) = super::modifier_tap_render::untap_then_modifier(catalog, face, ability)
            .or_else(|_| super::modifier_tap_render::target(catalog, face, ability))
        {
            return Ok(tokens);
        }
        if is_fixed_target_counter_mode(program) {
            return super::misc_render::render_counter_change(catalog, face, ability);
        }
        if is_target_pump_keyword_mode(catalog, ability, program) {
            return super::continuous_render::render_pump_and_grant_keyword(catalog, face, ability);
        }
    }
    if let Ok(tokens) = super::ordered_object_effects_render::render_mode(catalog, face, ability) {
        return Ok(tokens);
    }
    if matches!(
        program.operations.as_slice(),
        [
            Operation::ConstInt { .. },
            Operation::ConstInt { .. },
            Operation::ConstBool { .. },
            Operation::ApplyAction {
                kind: ActionKind::DrawThenDiscardChosen,
                ..
            },
            Operation::Return,
        ],
    ) {
        return super::numeric_render::render_draw_then_discard_chosen(catalog, face, ability);
    }
    if program.operations.iter().any(|op| {
        matches!(
            op,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Draw,
                ..
            }
        )
    }) && program.operations.iter().any(|op| {
        matches!(
            op,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CreateToken,
                ..
            }
        )
    }) {
        return super::misc_draw_token_render::render_draw_then_token_creation(
            catalog, face, ability,
        );
    }
    super::hand_discard_render::render_spell_types(catalog, face, ability)
        .or_else(|_| super::render::life_loss::render_modal_life_loss_and_gain(catalog, ability))
        .or_else(|_| super::goad_render::render_target(catalog, face, ability))
        .or_else(|_| super::library_selected_effects_render::render_mode(catalog, program))
        .or_else(|_| super::inspected_library_move_render::render(catalog, face, ability))
        .or_else(|_| super::cloak_pile_render::render(catalog, face, ability))
        .or_else(|_| super::fixed_draw_life_render::render(catalog, face, ability))
        .or_else(|_| super::group_life_loss_render::render(catalog, face, ability))
        .or_else(|_| super::counter_set_render::render(catalog, face, ability))
        .or_else(|_| super::zone_render::render_mill_target_player(catalog, face, ability))
        .or_else(|_| super::airbend_render::render(catalog, face, ability))
        .or_else(|_| super::populate_render::render(catalog, face, ability))
        .or_else(|_| super::proliferate_render::render_mode(catalog, face, ability))
        .or_else(|_| super::target_phasing_render::render(catalog, face, ability))
        .or_else(|_| super::action_render::render_chosen_discard(catalog, face, ability))
        .or_else(|_| super::action_render::render_pump(catalog, face, ability))
        .or_else(|_| super::continuous_render::render_grant_keyword_pair(catalog, face, ability))
        .or_else(|_| super::continuous_render::render_grant_keyword(catalog, face, ability))
        .or_else(|_| super::action_render::render_object_set_pump_pair(catalog, face, ability))
        .or_else(|_| super::action_render::render_object_set_pump(catalog, face, ability))
        .or_else(|_| super::prevention_render::render_prevention(catalog, face, ability))
        .or_else(|_| super::action_render::render_counter(catalog, face, ability))
        .or_else(|_| super::hand_discard_render::render_prefix(ability, program))
        .or_else(|_| super::tap_opponents_render::render(catalog, face, ability))
        .or_else(|_| super::action_render::render_zone_move(catalog, face, ability))
        .or_else(|_| super::two_target_return_render::render_bounded(catalog, face, ability))
        .or_else(|_| super::library_search_staged_render::render(catalog, face, ability))
        .or_else(|_| super::food_render::render_spell(catalog, face, ability))
        .or_else(|_| {
            super::misc_draw_token_render::render_draw_then_token_creation(catalog, face, ability)
        })
        .or_else(|_| super::misc_render::render_token_creation(catalog, face, ability))
        .or_else(|_| {
            super::numeric_render::render_draw(catalog, face, ability, !ability.targets.is_empty())
        })
        .or_else(|_| {
            super::numeric_render::render_life_gain(
                catalog,
                face,
                ability,
                !ability.targets.is_empty()
                    && super::object_count_render::life_gain(catalog, program, false).is_none(),
            )
        })
}

fn has_single_required_target(ability: &AbilityDefinition) -> bool {
    matches!(
        ability.targets.as_slice(),
        [TargetGroupDefinition {
            minimum: 1,
            maximum: 1,
            distinct: true,
            maximum_source_counter: None,
            chooser: TargetChooser::AbilityController,
            ..
        }]
    )
}

fn is_fixed_target_counter_mode(program: &Program) -> bool {
    let [
        setup @ ..,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [target, counter, amount] = inputs.as_slice() else {
        return false;
    };
    if target.value_type != ValueType::Target
        || program.parameters.as_slice() != [*target]
        || !program.captures.is_empty()
    {
        return false;
    }
    let constants = match setup {
        [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            rest @ ..,
        ] if validated == target => rest,
        _ if program.kind == ProgramKind::Resolution => setup,
        _ => return false,
    };
    let [
        Operation::ConstInt {
            out: first,
            value: first_value,
        },
        Operation::ConstInt {
            out: second,
            value: second_value,
        },
    ] = constants
    else {
        return false;
    };
    (first == counter && second == amount && *second_value > 0)
        || (first == amount && second == counter && *first_value > 0)
}

fn is_target_pump_keyword_mode(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    program: &Program,
) -> bool {
    let [pump, keyword] = ability.programs.continuous.as_slice() else {
        return false;
    };
    let is_pump = catalog
        .program(*pump)
        .and_then(|p| crate::decode_static_operation(p).ok())
        .is_some_and(|op| {
            matches!(
                op,
                crate::StaticOperation::ModifyCapturedPowerToughness { .. }
            )
        });
    let is_keyword = catalog
        .program(*keyword)
        .and_then(|p| crate::decode_static_operation(p).ok())
        .is_some_and(|op| matches!(op, crate::StaticOperation::GrantCapturedKeyword { .. }));
    is_pump
        && is_keyword
        && matches!(
            program.operations.as_slice(),
            [
                Operation::ValidateTarget { target_spec: 1, .. },
                captures @ ..,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    continuation_slot: None,
                    item_bound: 1,
                    ..
                },
                Operation::Return,
            ] if captures.iter().all(|operation| matches!(operation,
                Operation::ConstInt { .. } | Operation::Capture { .. } | Operation::ConstDuration { .. }))
        )
}

fn is_tap_mode(program: &Program) -> bool {
    let action = |operation: &Operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                continuation_slot: None,
                item_bound: 1,
                ..
            }
        )
    };
    match program.operations.as_slice() {
        [
            Operation::ValidateTarget { target_spec: 1, .. },
            Operation::ConstBool { .. },
            effect,
            Operation::Return,
        ] => action(effect),
        [
            Operation::Select {
                selector: SelectorKind::LegalTargets,
                ..
            },
            Operation::ConstBool { .. },
            Operation::ForEach { operations, .. },
            Operation::Return,
        ] => {
            matches!(operations.as_slice(), [effect] if action(effect))
        }
        _ => false,
    }
}

fn is_fixed_damage_then_life(program: &Program) -> bool {
    matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) && program.parameters.len() == 2
        && program.captures.is_empty()
        && matches!(
            program.operations.as_slice(),
            [
                Operation::ValidateTarget { target_spec: 1, .. },
                Operation::ConstInt { value: 1.., .. },
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    ..
                },
                Operation::ConstInt { value: 1.., .. },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    ..
                },
                Operation::Return,
            ]
        )
}
