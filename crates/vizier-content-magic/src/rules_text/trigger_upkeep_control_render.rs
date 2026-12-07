//! `At the beginning of your upkeep, sacrifice <count> <basic land>s. If you
//! can't, tap <source>, and an opponent may gain control of a creature you
//! control of their choice for as long as <source> remains on the battlefield.`
//!
//! The clause's count, land subtype and source-bounded control duration all
//! live in the resolution program, so this renderer reads them back from the
//! typed operations instead of keeping a second copy beside the catalog.

use super::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberStyle, NumberToken,
    RulesTextErrorKind, RulesTextToken, TargetPredicate, TermCase, TokenBuilder,
    TriggerControllerScope, TriggerEventKind, TriggerStep, decoder, object_subject, target_phrase,
    trigger,
};
use crate::SemanticTokenKind;
use crate::upkeep_opponent_control_program as shape;
use vizier_rules::{
    ActionKind, DurationKind, IntegerComparison, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, ProgramKind, QueryKind, RegionKind, SelectorKind, ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.subject != crate::TriggerSubject::Any
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep sacrifice and opponent-control trigger",
        ));
    }
    if shape::matches(decoder(catalog, ability)?.program) {
        if ability.active_zones.zones.as_slice() != [crate::AbilityZone::Battlefield]
            || ability.resolution_sacrifice.is_some()
            || ability.resolution_object_choice.is_some()
            || ability.resolution_number_choice.is_some()
            || ability.resolution_subgame.is_some()
            || !ability.resolution_objects.is_empty()
            || !ability.targets.is_empty()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "upkeep sacrifice and opponent-control ability",
            ));
        }
        let (count, subtype) = shape::sacrifice_cost(catalog, ability).ok_or(
            RulesTextErrorKind::InvalidProgramShape("mandatory upkeep sacrifice"),
        )?;
        let creature = catalog
            .registries
            .card_types
            .id_for(crate::PermanentType::Creature.oracle_name())
            .ok_or(RulesTextErrorKind::MissingSemanticToken(
                SemanticTokenKind::CardType,
            ))?;
        return Ok(render_clause(
            catalog,
            face,
            i64::from(count),
            subtype,
            [
                RulesTextToken::CardType(creature, TermCase::Lowercase),
                RulesTextToken::Text(" you control".to_owned()),
            ],
        ));
    }
    if ability.active_zones.zones.as_slice() != [crate::AbilityZone::Battlefield]
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some()
        || !ability.resolution_objects.is_empty()
        || ability.targets.len() != 2
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep sacrifice and opponent-control ability",
        ));
    }
    let [opponent, target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent and chosen-creature targets",
        ));
    };
    if opponent.minimum != 1
        || opponent.maximum != 1
        || !opponent.distinct
        || opponent.chooser != crate::TargetChooser::AbilityController
        || opponent.predicate != TargetPredicate::OpponentPlayer
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "single target opponent",
        ));
    }
    let creature = catalog
        .registries
        .card_types
        .id_for(crate::PermanentType::Creature.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            SemanticTokenKind::CardType,
        ))?;
    // "may gain control": the opponent fills this group with at most one
    // creature and may leave it empty.
    if target.minimum != 0
        || target.maximum != 1
        || !target.distinct
        || target.chooser != crate::TargetChooser::OpponentChosenByAbilityController
        || !matches!(
            &target.predicate,
            TargetPredicate::PermanentCharacteristics {
                required_types,
                required_supertypes: _,
                required_subtypes,
                required_keywords,
                required_colors,
                excluded_types,
                excluded_colors,
                excluded_supertypes,
                excluded_subtypes,
                excluded_keywords,
                controller: crate::TargetControllerRelation::SourceController,
                owner: crate::TargetOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: false,
                comparisons,
                ..
            } if required_types.as_slice() == [creature]
                && required_subtypes.is_empty()
                && required_keywords.is_empty()
                && required_colors.is_empty()
                && excluded_types.is_empty()
                && excluded_colors.is_empty()
                && excluded_supertypes.is_empty()
                && excluded_subtypes.is_empty()
                && excluded_keywords.is_empty()
                && comparisons.is_empty()
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent-chosen controlled creature",
        ));
    }

    let (count, subtype) = validate_upkeep_sacrifice_program(catalog, ability)?;
    let subtype = catalog.registries.subtypes.id_for(&subtype).ok_or(
        RulesTextErrorKind::MissingSemanticToken(SemanticTokenKind::Subtype),
    )?;
    Ok(render_clause(
        catalog,
        face,
        count,
        subtype,
        target_phrase(catalog, &ability.targets[1])?,
    ))
}

fn render_clause(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    count: i64,
    subtype: crate::SubtypeId,
    creature: impl IntoIterator<Item = RulesTextToken>,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, sacrifice ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(count),
        style: NumberStyle::Word,
    }));
    output.text(" ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(if count == 1 { ". " } else { "s. " });
    output.text("If you can't, tap ");
    output.extend(object_subject(catalog, face, false));
    output.text(", and an opponent may gain control of a ");
    output.extend(creature);
    output.text(" of their choice for as long as ");
    output.extend(object_subject(catalog, face, false));
    output.text(" remains on the battlefield.");
    output.finish()
}

/// The sacrificed count and land subtype this ability's resolution names.
fn validate_upkeep_sacrifice_program(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(i64, String), RulesTextErrorKind> {
    let decoder = decoder(catalog, ability)?;
    let program = decoder.program;
    if program.kind != ProgramKind::TriggerResolution {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep sacrifice resolution kind",
        ));
    }
    let [source, controller, opponent, ability_register] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep sacrifice resolution parameters",
        ));
    };
    if source.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || opponent.value_type != ValueType::Target
        || ability_register.value_type != ValueType::Ability
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep sacrifice resolution parameter types",
        ));
    }
    let mut conditionals = program
        .operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::If {
                condition,
                then_operations,
                else_operations,
            } => Some((
                *condition,
                then_operations.as_slice(),
                else_operations.as_slice(),
            )),
            _ => None,
        })
        .collect::<Vec<_>>();
    if conditionals.len() != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep sacrifice conditional resolution",
        ));
    }
    let (condition, then_operations, else_operations) =
        conditionals.pop().expect("one conditional checked above");
    let Some([actual_controller, objects, count]) =
        crate::selected_sacrifice::operands(then_operations)
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep sacrifice action operands",
        ));
    };
    let has_size_check = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                out: size,
                kind: QueryKind::ObjectSetSize,
                inputs,
            } if inputs.as_slice() == [objects]
                && program.operations.iter().any(|comparison| {
                    matches!(
                        comparison,
                        Operation::CompareInt {
                            out: result,
                            left,
                            right,
                            comparison: IntegerComparison::GreaterThanOrEqual,
                        } if *result == condition && *left == *size && *right == count
                    )
                })
        )
    });
    let sacrificed = decoder.integer(count)?;
    let subtype = selector_subtype(program, *controller, objects);
    let Some(subtype) = subtype.filter(|_| {
        actual_controller == *controller
            && sacrificed > 0
            && has_size_check
            && has_upkeep_control_fallback(else_operations, *source, *opponent, *ability_register)
    }) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep sacrifice typed branches",
        ));
    };
    Ok((sacrificed, subtype))
}

/// The land subtype the sacrifice set selects, when the program narrows the
/// controller's battlefield permanents by card type and then by one subtype.
fn selector_subtype(
    program: &vizier_rules::Program,
    controller: vizier_rules::Register,
    objects: vizier_rules::Register,
) -> Option<String> {
    let region = program.operations.iter().find_map(|operation| {
        if let Operation::ResolveRegion {
            out,
            kind: RegionKind::Battlefield,
            owner: None,
        } = operation
        {
            (out.value_type == ValueType::Region).then_some(*out)
        } else {
            None
        }
    });
    let region = region?;
    let typed = program.operations.iter().find_map(|operation| {
        if let Operation::Select {
            out,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs,
            maximum,
        } = operation
        {
            (*maximum == MAXIMUM_BOUNDED_ITEMS
                && inputs.as_slice().first() == Some(&region)
                && inputs.len() == 2)
                .then_some(*out)
        } else {
            None
        }
    });
    let typed = typed?;
    let filtered = program.operations.iter().find_map(|operation| {
        if let Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetControlledByPlayer,
            inputs,
            maximum,
        } = operation
        {
            (*maximum == MAXIMUM_BOUNDED_ITEMS && inputs.as_slice() == [typed, controller])
                .then_some(*out)
        } else {
            None
        }
    });
    let filtered = filtered?;
    program.operations.iter().find_map(|operation| {
        let Operation::ConstSubtype { out, value } = operation else {
            return None;
        };
        program
            .operations
            .iter()
            .any(|selection| {
                matches!(
                    selection,
                    Operation::Select {
                        out: selected,
                        selector: SelectorKind::ObjectsInSetWithSubtype,
                        inputs,
                        maximum: MAXIMUM_BOUNDED_ITEMS,
                    } if *selected == objects && inputs.as_slice() == [filtered, *out]
                )
            })
            .then(|| value.clone())
    })
}

fn has_upkeep_control_fallback(
    operations: &[Operation],
    source: vizier_rules::Register,
    opponent: vizier_rules::Register,
    ability: vizier_rules::Register,
) -> bool {
    let source_target = operations.iter().find_map(|operation| {
        if let Operation::AsTarget { out, input } = operation {
            (*input == source).then_some(*out)
        } else {
            None
        }
    });
    let tapped = operations.iter().find_map(|operation| {
        if let Operation::ConstBool { out, value: true } = operation {
            Some(*out)
        } else {
            None
        }
    });
    let Some(source_target) = source_target else {
        return false;
    };
    let Some(tapped) = tapped else { return false };
    let set_tapped = operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            } if inputs.as_slice() == [source_target, tapped]
        )
    });
    let validated_opponent = operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ValidateTarget { target, target_spec: 1 } if *target == opponent
        )
    });
    let duration = operations.iter().find_map(|operation| {
        if let Operation::ConstDuration {
            out,
            value: DurationKind::WhileSource,
        } = operation
        {
            Some(*out)
        } else {
            None
        }
    });
    let Some(duration) = duration else {
        return false;
    };
    set_tapped
        && validated_opponent
        && has_optional_control_gain(operations, opponent, ability, duration)
}

/// Whether the fallback hands the opponent at most one creature they chose for
/// the second target group, which is the typed form of "may gain control".
fn has_optional_control_gain(
    operations: &[Operation],
    opponent: vizier_rules::Register,
    ability: vizier_rules::Register,
    duration: vizier_rules::Register,
) -> bool {
    let group = operations.iter().find_map(|operation| {
        if let Operation::ConstInt { out, value: 2 } = operation {
            Some(*out)
        } else {
            None
        }
    });
    let Some(group) = group else { return false };
    let chosen = operations.iter().find_map(|operation| {
        if let Operation::Select {
            out,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs,
            maximum: 1,
        } = operation
        {
            (inputs.as_slice() == [ability, group]).then_some(*out)
        } else {
            None
        }
    });
    let Some(chosen) = chosen else { return false };
    operations.iter().any(|operation| {
        let Operation::ForEach {
            collection,
            item,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations,
        } = operation
        else {
            return false;
        };
        *collection == chosen
            && matches!(
                operations.as_slice(),
                [
                    Operation::Capture {
                        capture_tag: 0,
                        value: captured_target,
                    },
                    Operation::Capture {
                        capture_tag: 1,
                        value: captured_controller,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        inputs,
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ] if *captured_target == *item
                    && *captured_controller == opponent
                    && inputs.as_slice() == [ability, duration]
            )
    })
}
