//! Decode the typed meld operands and catalog relationship, without Oracle text.
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, source_subject,
};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilityOwner, AbilitySource, DefinitionCatalog,
    TriggerControllerScope, TriggerStep,
};
use vizier_rules::{ActionKind, Operation, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("meld source and chosen physical partner");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [source, player, definition, chosen] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if source.value_type != ValueType::Object
        || player.value_type != ValueType::Player
        || definition.value_type != ValueType::Ability
        || chosen.value_type != ValueType::ObjectSet
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let prefix = crate::meld_attack_life_prefix(*player);
    let attacking_shape = program.operations.starts_with(&prefix);
    let operations = if attacking_shape {
        &program.operations[prefix.len()..]
    } else {
        program.operations.as_slice()
    };
    let [
        Operation::AsTarget {
            out: source_target,
            input,
        },
        Operation::ConstBool {
            out: attacks,
            value: attacking,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: 1,
            operations,
            ..
        },
        Operation::Return,
    ] = operations
    else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget {
            out: partner_target,
            input: partner,
        },
        Operation::ApplyAction {
            kind: ActionKind::MeldObjects,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    if input != source
        || collection != chosen
        || item != partner
        || inputs.as_slice()
            != [
                *source_target,
                *partner_target,
                *definition,
                *player,
                *attacks,
            ]
    {
        return Err(invalid());
    }
    let AbilityOwner::Face(source_face) = ability.owner else {
        return Err(invalid());
    };
    let source_card = catalog.face(source_face).ok_or_else(invalid)?.card;
    let source_name = catalog.card(source_card).ok_or_else(invalid)?.name;
    let (parts, result) = catalog
        .meld_component_names(source_card)
        .ok_or_else(invalid)?;
    let partner = parts
        .into_iter()
        .find(|name| *name != source_name)
        .ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Activated => {
            let activation = ability.activation.as_ref().ok_or_else(invalid)?;
            output.extend(ability_activation_prefix(catalog, face, ability)?);
            output.text("If you both own and control ");
            output.extend(source_subject(catalog, face, ability, false));
            output.text(" and a creature named ");
            output.extend(vec![RulesTextToken::LiteralCardName(partner)]);
            output.text(", exile them, then meld them into ");
            output.extend(vec![RulesTextToken::LiteralCardName(result)]);
            output.text(".");
            output.extend(activation_suffix(catalog, face, activation));
        }
        AbilityKind::Triggered => {
            let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
            if trigger.controller_scope != TriggerControllerScope::SourceController
                || (!attacking_shape && trigger.condition_program.is_none())
            {
                return Err(invalid());
            }
            if attacking_shape {
                if trigger.event != crate::TriggerEventKind::AttackersDeclared
                    || trigger.subject != crate::TriggerSubject::Any
                    || trigger.condition_program.is_some()
                    || !*attacking
                {
                    return Err(invalid());
                }
                output.text("Whenever you attack, each opponent loses X life and you gain X life, where X is the number of attacking creatures. If ");
                output.extend(source_subject(catalog, face, ability, false));
                output.text(" and a creature named ");
                output.extend(vec![RulesTextToken::LiteralCardName(partner)]);
                output.text(" are attacking, and you both own and control them, exile them, then meld them into ");
                output.extend(vec![RulesTextToken::LiteralCardName(result)]);
                output.text(".");
            } else {
                output.text(match trigger.step {
                    Some(TriggerStep::BeginningOfCombat) => {
                        "At the beginning of combat on your turn, if you both own and control "
                    }
                    Some(TriggerStep::End) => {
                        "At the beginning of your end step, if you both own and control "
                    }
                    Some(TriggerStep::Upkeep) => {
                        "At the beginning of your upkeep, if you both own and control "
                    }
                    _ => return Err(invalid()),
                });
                output.extend(source_subject(catalog, face, ability, false));
                output.text(" and a creature named ");
                output.extend(vec![RulesTextToken::LiteralCardName(partner)]);
                output.text(", exile them, then meld them into ");
                output.extend(vec![RulesTextToken::LiteralCardName(result)]);
                output.text(".");
            }
        }
        _ => return Err(invalid()),
    }
    if *attacking {
        output.text(" It enters tapped and attacking.");
    }
    Ok(output.finish())
}
