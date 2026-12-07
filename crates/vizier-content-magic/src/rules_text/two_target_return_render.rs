use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};
use vizier_rules::{
    IterationAuthority, Operation, ProposalKind, QueryKind, RegionKind, SelectorKind, ValueType,
};

use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("registered creature card type"),
    )?;
    let [group] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one creature target group",
        ));
    };
    let graveyard_return = group.minimum == 0
        && group.predicate
            == TargetPredicate::SourceControllerZoneCards {
                zone: crate::AbilityZone::Graveyard,
                card_types: vec![creature],
            };
    if !(graveyard_return
        || group.minimum == 2 && group.predicate == TargetPredicate::PermanentTypes(vec![creature]))
        || group.maximum != 2
        || !group.distinct
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two distinct creature targets",
        ));
    }
    let drawn = decode_owned_hand_program(catalog, ability, group.maximum)?;
    if graveyard_return {
        let mut output = super::fragments::TokenBuilder::default();
        if let Some(trigger) = &ability.trigger {
            let context = super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )?;
            if context != super::trigger_render::SimpleTriggerContext::SourceEnters {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "source-entry graveyard return",
                ));
            }
            output
                .text(", return up to two target creature cards from your graveyard to your hand.");
        } else {
            if ability.activation.is_some() {
                output.extend(super::fragments::ability_activation_prefix(
                    catalog, face, ability,
                )?);
            }
            output.text("Return up to two target creature cards from your graveyard to your hand.");
        }
        append_draw(&mut output, drawn);
        if let Some(activation) = &ability.activation {
            output.extend(super::fragments::activation_suffix(
                catalog, face, activation,
            ));
        }
        Ok(output.finish())
    } else {
        let mut output = super::fragments::TokenBuilder::default();
        output.text("Return two target creatures to their owners' hands.");
        append_draw(&mut output, drawn);
        Ok(output.finish())
    }
}

fn append_draw(output: &mut super::fragments::TokenBuilder, drawn: Option<i64>) {
    if let Some(count) = drawn {
        output.text(" Draw ");
        super::zone_render::append_card_count(output, count);
        output.text(".");
    }
}

fn decode_owned_hand_program(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    maximum: u16,
) -> Result<Option<i64>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [ability_parameter, source, remaining_parameters @ ..] = program.parameters.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target set return parameters",
        ));
    };
    let [
        Operation::Query {
            out: player,
            kind: QueryKind::Controller,
            inputs: controller_query,
        },
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs: selection,
            maximum: selector_maximum,
        },
        Operation::Simultaneous {
            maximum: simultaneous_maximum,
            operations: simultaneous,
        },
        tail @ ..,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "simultaneous target set return",
        ));
    };
    let [
        Operation::ForEach {
            collection,
            item: target,
            maximum: iteration_maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
    ] = simultaneous.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "finite target set iteration",
        ));
    };
    let [
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_query,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(hand_owner),
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: movement,
        },
    ] = operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape("owned hand moves"));
    };
    if ability_parameter.value_type != ValueType::Ability
        || source.value_type != ValueType::Object
        || player.value_type != ValueType::Player
        || controller_query.as_slice() != [*source]
        || [*selector_maximum, *simultaneous_maximum, *iteration_maximum] != [maximum; 3]
        || selection.as_slice() != [*ability_parameter]
        || collection != targets
        || owner_query.as_slice() != [*target]
        || owner != hand_owner
        || movement.as_slice() != [*target, *hand, *player]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target set hand move operands",
        ));
    }
    match (remaining_parameters, tail) {
        ([], [Operation::Return]) => Ok(None),
        (
            [controller],
            [
                Operation::ConstInt { out, value },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs,
                },
                Operation::Return,
            ],
        ) if controller.value_type == ValueType::Player
            && inputs.as_slice() == [*controller, *out]
            && (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(value) =>
        {
            Ok(Some(*value))
        }
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "target set hand move follow-up",
        )),
    }
}

pub(super) fn render_bounded(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, number};
    use super::token::NumberStyle;

    let invalid = || RulesTextErrorKind::InvalidProgramShape("bounded targets to owner hands");
    let [group] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if !group.distinct
        || group.maximum_source_counter.is_some()
        || group.chooser != crate::TargetChooser::AbilityController
        || !matches!((group.minimum, group.maximum), (0, 1..=3) | (1, 2))
    {
        return Err(invalid());
    }
    let drawn = decode_owned_hand_program(catalog, ability, group.maximum)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if let Some(trigger) = ability.trigger.as_deref() {
        super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )?;
        output.text(", return ");
    } else {
        output.text("Return ");
    }
    if group.minimum == 0 {
        output.text("up to ");
    } else {
        output.text("one or ");
    }
    output.token(number(i64::from(group.maximum), NumberStyle::Word));
    output.text(" ");
    let mut group = group.clone();
    if let TargetPredicate::PermanentCharacteristics { exclude_source, .. } = &mut group.predicate
        && *exclude_source
    {
        output.text("other ");
        *exclude_source = false;
    }
    output.text("target ");
    append_bounded_target(catalog, &mut output, &group)?;
    output.text(".");
    append_draw(&mut output, drawn);
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn append_bounded_target(
    catalog: &DefinitionCatalog,
    output: &mut super::fragments::TokenBuilder,
    group: &crate::TargetGroupDefinition,
) -> Result<(), RulesTextErrorKind> {
    use super::fragments::{
        append_permanent_characteristics, append_permanent_types_phrase, append_subtypes,
        target_phrase, target_zone_card_phrase,
    };
    use super::token::TermCase;
    use crate::AbilityZone::Graveyard;

    let plural = group.maximum > 1;
    match &group.predicate {
        TargetPredicate::SourceControllerZoneCards {
            zone: Graveyard,
            card_types,
        } => {
            append_permanent_types_phrase(catalog, output, card_types);
            if !card_types.is_empty() {
                output.text(" ");
            }
            output.text(if plural { "cards" } else { "card" });
            output.text(" from your graveyard to your hand");
            return Ok(());
        }
        TargetPredicate::SourceControllerZoneCardsWithAnySubtype {
            zone: Graveyard,
            subtypes,
        } => {
            append_subtypes(output, subtypes, " and/or ");
            output.text(if plural { " cards" } else { " card" });
            output.text(" from your graveyard to your hand");
            return Ok(());
        }
        TargetPredicate::ZoneCards {
            zone: Graveyard, ..
        } if !plural => {
            output.extend(target_zone_card_phrase(catalog, group, "from")?);
        }
        TargetPredicate::PermanentTypes(types) if plural => {
            for (index, card_type) in types.iter().enumerate() {
                if index != 0 {
                    output.text(" and/or ");
                }
                output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
                output.text("s");
            }
        }
        predicate @ TargetPredicate::PermanentCharacteristics { .. } if plural => {
            append_permanent_characteristics(catalog, output, predicate, true);
        }
        _ if !plural => output.extend(target_phrase(catalog, group)?),
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "plural bounded movement target",
            ));
        }
    }
    output.text(if plural {
        " to their owners' hands"
    } else {
        " to its owner's hand"
    });
    Ok(())
}
