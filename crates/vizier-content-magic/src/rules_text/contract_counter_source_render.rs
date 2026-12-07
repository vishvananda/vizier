use vizier_rules::{
    ActionKind, IntegerComparison, Operation, Program, ProgramKind, ProposalKind, QueryKind,
    SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AdditionalCostDefinition, DefinitionCatalog,
    GrantedKeyword, ResolutionPaymentCost, ResolutionPaymentOutcome, SourceTapCondition,
    TargetPredicate, TermCase, TriggerControllerScope, TriggerEventKind, TriggerPlayer,
    TriggerStep, TriggerSubject, ZoneChangeReasonFilter,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, counter_indefinite_article,
    object_subject,
};
use super::super::token::{
    NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, SemanticTokenKind,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
    decoder: &ProgramDecoder<'_>,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    match mechanic {
        "counter.remove_source_then_sacrifice_at_zero" => {
            render_counter_removal_then_sacrifice(catalog, face, ability, decoder).map(Some)
        }
        "counter.remove_source_and_subtype_bonus" => {
            render_sacrifice_counter_subtype_bonus(catalog, face, ability, decoder).map(Some)
        }
        "trigger.resolution_mill_or_sacrifice_source" => {
            render_mill_or_sacrifice_source(catalog, face, ability, decoder).map(Some)
        }
        "untap.source_next_step_restriction_and_keyword" => {
            render_self_keyword_next_untap_and_tap(catalog, face, ability, decoder).map(Some)
        }
        _ => Ok(None),
    }
}

pub(super) fn render_counter_removal_then_sacrifice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    require_source_upkeep_trigger(ability, "source counter-removal trigger")?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.additional_costs.is_empty()
        || !ability.targets.is_empty()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid("source counter-removal ability"));
    }
    let counter = counter_removal_then_sacrifice(decoder.program)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, remove ");
    output.text(counter_indefinite_article(counter));
    output.token(RulesTextToken::Counter(counter));
    output.text(" from ");
    output.extend(object_subject(catalog, face, false));
    output.text(". If there are no ");
    output.token(RulesTextToken::Counter(counter));
    output.text("s on ");
    output.extend(object_subject(catalog, face, false));
    output.text(", sacrifice it.");
    Ok(output.finish())
}

pub(super) fn render_sacrifice_counter_subtype_bonus(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::MissingSemanticToken(SemanticTokenKind::CardType),
    )?;
    if ability.kind != AbilityKind::Activated
        || ability.trigger.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_sacrifice.is_some()
        || ability.additional_costs.as_slice()
            != [AdditionalCostDefinition::SacrificePermanent(
                TargetPredicate::PermanentTypes(vec![creature]),
            )]
    {
        return Err(invalid("sacrifice creature counter bonus ability"));
    }
    let (removed, subtype, bonus) = sacrifice_counter_subtype_bonus(decoder.program)?;
    let subtype = catalog.registries.subtypes.id_for(&subtype).ok_or(
        RulesTextErrorKind::MissingSemanticToken(SemanticTokenKind::Subtype),
    )?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Remove ");
    output.text(counter_indefinite_article(removed));
    output.token(RulesTextToken::Counter(removed));
    output.text(" from ");
    output.extend(object_subject(catalog, face, false));
    output.text(". If the sacrificed creature was a ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(", put ");
    output.text(counter_indefinite_article(bonus));
    output.token(RulesTextToken::Counter(bonus));
    output.text(" on ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    output.extend(activation_suffix(
        catalog,
        face,
        ability
            .activation
            .as_ref()
            .ok_or(invalid("activated ability"))?,
    ));
    Ok(output.finish())
}

fn render_mill_or_sacrifice_source(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    require_source_upkeep_trigger(ability, "optional upkeep mill trigger")?;
    let Some(payment) = ability.resolution_payment.as_ref() else {
        return Err(invalid("optional mill payment stage"));
    };
    let ResolutionPaymentCost::MillCards { count } = payment.cost else {
        return Err(invalid("optional mill payment cost"));
    };
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.additional_costs.is_empty()
        || !ability.targets.is_empty()
        || ability.resolution_sacrifice.is_some()
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Declined
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
    {
        return Err(invalid("optional mill payment contract"));
    }
    let program = decoder.program;
    let [source] = program.parameters.as_slice() else {
        return Err(invalid("source sacrifice parameter"));
    };
    let [
        Operation::ValidateTarget {
            target,
            target_spec: vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC,
        },
        Operation::ApplyAction {
            kind: ActionKind::SacrificeObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid("source sacrifice program"));
    };
    if program.kind != ProgramKind::TriggerResolution
        || source.value_type != ValueType::Target
        || source != target
        || inputs.as_slice() != [*source]
    {
        return Err(invalid("source sacrifice operands"));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, sacrifice ");
    output.extend(object_subject(catalog, face, false));
    output.text(" unless you mill ");
    if count == 1 {
        output.text("a card.");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(i64::from(count)),
            style: NumberStyle::Word,
        }));
        output.text(" cards.");
    }
    Ok(output.finish())
}

pub(super) fn render_self_keyword_next_untap_and_tap(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Activated
        || ability.trigger.is_some()
        || !ability.additional_costs.is_empty()
        || !ability.targets.is_empty()
        || ability.resolution_sacrifice.is_some()
        || !matches!(
            crate::decode_created_replacement(decoder.program),
            Some(crate::CreatedReplacement::UntapDuringControllersUntapStep { .. })
        )
    {
        return Err(invalid("self keyword next-untap restriction ability"));
    }
    let [Operation::ConstInt { value, .. }, ..] = decoder.program.operations.as_slice() else {
        return Err(invalid("captured granted keyword"));
    };
    let keyword =
        GrantedKeyword::from_runtime_tag(*value).ok_or(invalid("registered granted keyword"))?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(object_subject(catalog, face, true));
    output.text(" gains ");
    output.text(keyword.oracle_name().to_ascii_lowercase());
    output.text(" until end of turn and doesn't untap during your next untap step. Tap ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    output.extend(activation_suffix(
        catalog,
        face,
        ability
            .activation
            .as_ref()
            .ok_or(invalid("activated ability"))?,
    ));
    Ok(output.finish())
}

fn require_source_upkeep_trigger(
    ability: &AbilityDefinition,
    shape: &'static str,
) -> Result<(), RulesTextErrorKind> {
    let Some(trigger) = ability.trigger.as_ref() else {
        return Err(invalid(shape));
    };
    if trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Any
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
    {
        return Err(invalid(shape));
    }
    Ok(())
}

fn counter_removal_then_sacrifice(
    program: &Program,
) -> Result<crate::CounterKind, RulesTextErrorKind> {
    let [source] = program.parameters.as_slice() else {
        return Err(invalid("source counter-removal parameter"));
    };
    let [
        Operation::ConstInt {
            out: counter,
            value,
        },
        Operation::ConstInt {
            out: amount,
            value: -1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: change,
        },
        Operation::Query {
            out: current,
            kind: QueryKind::ObjectCounterCount,
            inputs: queried,
        },
        Operation::ConstInt {
            out: threshold,
            value: 1,
        },
        Operation::CompareInt {
            out: remains,
            left: compared,
            right: compared_threshold,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid("source counter-removal program"));
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || source.value_type != ValueType::Target
        || queried.as_slice() != [*source, *counter]
        || (*compared, *compared_threshold) != (*current, *threshold)
        || *condition != *remains
        || !then_operations.is_empty()
        || change.as_slice() != [*source, *counter, *amount]
        || !matches!(
            else_operations.as_slice(),
            [Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            }] if inputs.as_slice() == [*source]
        )
    {
        return Err(invalid("source counter-removal operands"));
    }
    crate::CounterKind::from_runtime_tag(*value).ok_or(invalid("registered counter kind"))
}

fn sacrifice_counter_subtype_bonus(
    program: &Program,
) -> Result<(crate::CounterKind, String, crate::CounterKind), RulesTextErrorKind> {
    let [object, source, ability] = program.parameters.as_slice() else {
        return Err(invalid("sacrifice counter bonus parameters"));
    };
    let [
        Operation::AsObjectSet {
            out: objects,
            input: object_input,
        },
        Operation::ConstSubtype {
            out: subtype_register,
            value: subtype,
        },
        Operation::Select {
            out: matching,
            selector: SelectorKind::ObjectsInSetWithSubtype,
            inputs: selected,
            maximum: 1,
        },
        Operation::Query {
            out: matching_count,
            kind: QueryKind::ObjectSetSize,
            inputs: query,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: is_subtype,
            left: comparison_left,
            right: comparison_right,
            comparison: IntegerComparison::GreaterThan,
        },
        Operation::AsTarget {
            out: source_target,
            input: target_input,
        },
        Operation::ConstInt {
            out: removed_kind,
            value: removed_tag,
        },
        Operation::ConstInt {
            out: removed_amount,
            value: -1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: removed_change,
        },
        Operation::ConstInt {
            out: bonus_kind,
            value: bonus_tag,
        },
        Operation::ConstInt {
            out: bonus_amount,
            value: 1,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid("sacrifice counter bonus program"));
    };
    if program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || object.value_type != ValueType::Object
        || source.value_type != ValueType::Object
        || ability.value_type != ValueType::Ability
        || *object_input != *object
        || selected.as_slice() != [*objects, *subtype_register]
        || query.as_slice() != [*matching]
        || (*comparison_left, *comparison_right) != (*matching_count, *zero)
        || *target_input != *source
        || removed_change.as_slice() != [*source_target, *removed_kind, *removed_amount]
        || *condition != *is_subtype
        || !else_operations.is_empty()
        || !matches!(
            then_operations.as_slice(),
            [Operation::ProposeEvent { kind: ProposalKind::CounterChange, inputs }]
                if inputs.as_slice() == [*source_target, *bonus_kind, *bonus_amount]
        )
    {
        return Err(invalid("sacrifice counter bonus operands"));
    }
    let removed = crate::CounterKind::from_runtime_tag(*removed_tag)
        .ok_or(invalid("registered removed counter kind"))?;
    let bonus = crate::CounterKind::from_runtime_tag(*bonus_tag)
        .ok_or(invalid("registered bonus counter kind"))?;
    Ok((removed, subtype.clone(), bonus))
}

fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}
