use vizier_rules::{
    ActionKind, IntegerComparison, IntegerDivisionRounding, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, ProposalKind, QueryKind, RegionKind, Register,
    SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, BasicLandType, DefinitionCatalog, ManaColor,
    NumberExpr, ResolutionPaymentCost, ResolutionPaymentOutcome, SourceTapCondition,
    StaticOperation, TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerCapture, TriggerConditionDefinition, TriggerControllerScope, TriggerEventKind,
    TriggerStep, TriggerSubject, decode_static_operation,
};

use super::decode::{DecodedCounterChange, ProgramDecoder};
use super::decode_trigger::DecodedHandSizeDifference;
use super::fragments::{
    TokenBuilder, counter_indefinite_article, effect_recipient, object_subject,
};
use super::object_set_decode::destruction;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
use super::trigger_render::append_spell_cast_prefix;

#[path = "trigger_dynamic_attached_threshold_render.rs"]
mod attached_threshold;
pub(super) use attached_threshold::render_attached_counter_threshold_trigger;

pub(super) fn render_optional_source_color(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "optional source-color trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-controller optional source-color trigger",
        ));
    }
    if *resolution_program(catalog, ability)? != crate::chosen_colors::trigger_resolution()
        || ability.programs.continuous.len() != 1
        || catalog.program(ability.programs.continuous[0])
            != Some(&crate::chosen_colors::contribution())
        || !ability.targets.is_empty()
        || !ability.traits.contains(&AbilityTrait::OptionalResolution)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional source-color choice program",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, you may have ");
    output.extend(object_subject(catalog, face, false));
    output.text(" become the color or colors of your choice.");
    Ok(output.finish())
}

pub(super) fn render_permanent_count_parity(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "permanent-count parity trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each-upkeep permanent-count parity trigger",
        ));
    }
    if ability.programs.continuous.len() != 3 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "permanent-count parity contributions",
        ));
    }
    let mut has_pump = false;
    let mut has_add = false;
    let mut has_replace = false;
    for program_id in &ability.programs.continuous {
        let program =
            catalog
                .program(*program_id)
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "registered permanent-count parity contribution",
                ))?;
        match decode_static_operation(program).map_err(|_| {
            RulesTextErrorKind::InvalidProgramShape("typed permanent-count parity contribution")
        })? {
            StaticOperation::ModifyCapturedPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            } => has_pump = true,
            StaticOperation::AddManaOnTap {
                land_type: BasicLandType::Mountain,
                output: ManaColor::Red,
                amount: 1,
                marker_capture: 4,
            } => has_add = true,
            StaticOperation::ReplaceManaProduction {
                land_type: Some(BasicLandType::Mountain),
                output: ManaColor::Colorless,
                marker_capture: 5,
            } => has_replace = true,
            _ => {}
        }
    }
    if !has_pump || !has_add || !has_replace {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "permanent-count parity contribution kinds",
        ));
    }
    let resolution = resolution_program(catalog, ability)?;
    decode_permanent_count_parity_resolution(resolution)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of each upkeep, count the number of permanents. If the number is odd, until end of turn, red creatures get +1/+1 and whenever a player taps a Mountain for mana, that player adds an additional {R}. If the number is even, until end of turn, red creatures get -1/-1 and if a player taps a Mountain for mana, that Mountain produces colorless mana instead of any other type.");
    Ok(output.finish())
}

fn decode_permanent_count_parity_resolution(
    program: &vizier_rules::Program,
) -> Result<(), RulesTextErrorKind> {
    let [ability] = program.parameters.as_slice() else {
        return Err(invalid_permanent_count_parity_resolution());
    };
    let [
        count @ ..,
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid_permanent_count_parity_resolution());
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.iter().any(|capture| capture.tag == 4)
        || !program.captures.iter().any(|capture| capture.tag == 5)
        || ability.value_type != ValueType::Ability
        || decode_permanent_count_parity_test(count) != Some((*condition, true))
        || !branch_has_marker(then_operations, 5)
        || !branch_has_marker(else_operations, 4)
        || count_create_continuous_actions(then_operations) < 2
        || count_create_continuous_actions(else_operations) < 2
    {
        return Err(invalid_permanent_count_parity_resolution());
    }
    Ok(())
}

pub(super) fn decode_permanent_count_parity_test(
    operations: &[Operation],
) -> Option<(vizier_rules::Register, bool)> {
    let [
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: permanents,
            selector: SelectorKind::ObjectsInRegion,
            inputs,
            maximum,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectSetSize,
            inputs: count_inputs,
        },
        Operation::ConstInt {
            out: divisor,
            value: 2,
        },
        Operation::CheckedDivide {
            out: half,
            dividend,
            divisor: divide_by,
            rounding: IntegerDivisionRounding::Floor,
        },
        Operation::CheckedMultiply {
            out: doubled,
            left,
            right: multiply_by,
        },
        Operation::CompareInt {
            out: parity,
            left: compared_left,
            right: compared_right,
            comparison,
        },
    ] = operations
    else {
        return None;
    };
    let even = match comparison {
        IntegerComparison::Equal => true,
        IntegerComparison::NotEqual => false,
        _ => return None,
    };
    (battlefield.value_type == ValueType::Region
        && permanents.value_type == ValueType::ObjectSet
        && count.value_type == ValueType::Int
        && half.value_type == ValueType::Int
        && doubled.value_type == ValueType::Int
        && parity.value_type == ValueType::Bool
        && inputs.as_slice() == [*battlefield]
        && *maximum == MAXIMUM_BOUNDED_ITEMS
        && count_inputs.as_slice() == [*permanents]
        && dividend == count
        && divide_by == divisor
        && left == half
        && multiply_by == divisor
        && compared_left == doubled
        && compared_right == count)
        .then_some((*parity, even))
}

fn branch_has_marker(operations: &[Operation], marker: u16) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Capture { capture_tag, .. } if *capture_tag == marker
        )
    })
}

fn count_create_continuous_actions(operations: &[Operation]) -> usize {
    operations
        .iter()
        .map(|operation| match operation {
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                ..
            } => 1,
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                count_create_continuous_actions(then_operations)
                    + count_create_continuous_actions(else_operations)
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                count_create_continuous_actions(operations)
            }
            _ => 0,
        })
        .sum()
}

const fn invalid_permanent_count_parity_resolution() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("typed permanent-count parity resolution")
}

pub(super) fn render_stored_integer_choice(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "stored integer trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-controller upkeep stored integer trigger",
        ));
    }
    let choice = crate::decode_object_stored_integer(resolution_program(catalog, ability)?)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("stored integer action"))?
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "stored integer action",
        ))?;
    if !choice.optional {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional stored integer choice",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, you may choose a number between ");
    output.text(choice.minimum.to_string());
    output.text(" and ");
    output.text(choice.maximum.to_string());
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_historical_damage_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "historical damage trigger definition",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.intervening_condition.is_some()
        || trigger.object_filter.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-controller historical damage trigger",
        ));
    }
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let recipients = Register::new(2, ValueType::TargetSet);
    let amount = Register::new(3, ValueType::Int);
    let recipient = Register::new(4, ValueType::Target);
    let expected = [
        Operation::Select {
            out: recipients,
            selector: SelectorKind::TargetsDamagedBySource,
            inputs: vec![source, controller],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ForEach {
            collection: recipients,
            item: recipient,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![recipient, amount],
            }],
        },
        Operation::Return,
    ];
    if resolution_program(catalog, ability)?.operations != expected {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "historical damage trigger program",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, ");
    output.extend(object_subject(catalog, face, false));
    output.text(
        " deals 1 damage to each opponent and planeswalker it has dealt damage to this game.",
    );
    Ok(output.finish())
}

pub(super) fn render_counter_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_counter_trigger_case(catalog, face, ability, true)
}

pub(super) fn render_counter_trigger_lowercase(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_counter_trigger_case(catalog, face, ability, false)
}

include!("trigger_dynamic_threshold_render.rs");

pub(super) fn render_draw_destroy_source(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    super::trigger_draw_destroy_render::render(catalog, face, ability)
}

fn render_counter_trigger_case(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    sentence_start: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "counter trigger definition",
        ))?;
    let change = ProgramDecoder::new(resolution_program(catalog, ability)?)?.counter_change()?;
    let mut output = TokenBuilder::default();
    if render_permanent_tapped_counter_trigger(&mut output, trigger, &change) {
        return Ok(output.finish());
    }
    if let Some(rendered) = render_end_step_damage_counter(catalog, face, trigger, &change)? {
        return Ok(rendered);
    }
    if let Some(tokens) =
        super::trigger_step_counter_render::render(catalog, face, ability, &change)?
    {
        return Ok(tokens);
    }
    match (trigger.event, trigger.subject, trigger.step) {
        (TriggerEventKind::StepOrPhase, TriggerSubject::Any, Some(TriggerStep::Upkeep))
            if trigger.controller_scope == TriggerControllerScope::AttachedController
                && ability.traits.contains(&AbilityTrait::UsesAttachedObject) =>
        {
            if change.amount != Some(NumberExpr::Constant(1)) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one attached-object upkeep counter",
                ));
            }
            output.text("At the beginning of the upkeep of ");
            output.extend(effect_recipient(catalog, face, ability, false)?);
            output.text("'s controller, put ");
            output.text(super::fragments::counter_indefinite_article(change.counter));
            output.token(RulesTextToken::Counter(change.counter));
            output.text(" on that ");
            output.token(RulesTextToken::CardType(
                super::fragments::attached_target_card_type(catalog, face)?,
                TermCase::Lowercase,
            ));
            output.text(".");
        }
        (TriggerEventKind::StepOrPhase, TriggerSubject::Any, Some(TriggerStep::Upkeep))
            if trigger.controller_scope == TriggerControllerScope::SourceController
                && change.amount == Some(NumberExpr::Constant(-1)) =>
        {
            output.text("At the beginning of your upkeep, remove ");
            output.text(super::fragments::counter_indefinite_article(change.counter));
            output.token(RulesTextToken::Counter(change.counter));
            output.text(" from ");
            output.extend(object_subject(catalog, face, false));
            output.text(".");
        }
        (TriggerEventKind::StepOrPhase, TriggerSubject::Any, Some(TriggerStep::EndOfCombat)) => {
            if trigger.intervening_condition
                != Some(TriggerConditionDefinition::SourceAttackedOrBlockedThisCombat)
                || change.amount != Some(NumberExpr::Constant(-1))
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "combat participation counter removal",
                ));
            }
            output.text("At end of combat, if ");
            output.extend(object_subject(catalog, face, false));
            output.text(" attacked or blocked this combat, remove ");
            output.text(super::fragments::counter_indefinite_article(change.counter));
            output.token(RulesTextToken::Counter(change.counter));
            output.text(" from it.");
        }
        (TriggerEventKind::Damage, TriggerSubject::DamageRecipientController, None) => {
            output.text("Whenever you're dealt damage, put that many ");
            output.token(RulesTextToken::Counter(change.counter));
            output.text("s on ");
            output.extend(object_subject(catalog, face, false));
            output.text(".");
        }
        (TriggerEventKind::Damage, TriggerSubject::DamageRecipientSource, None) => {
            render_single_counter_clause(&mut output, catalog, face, &change)?;
        }
        (
            TriggerEventKind::Damage,
            TriggerSubject::Source | TriggerSubject::SourceCombatDamage,
            None,
        ) if trigger.object_filter == Some(TargetPredicate::Player) => {
            let Some(NumberExpr::Constant(amount)) = change.amount else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "fixed damage-player counter amount",
                ));
            };
            output.text("Whenever ");
            output.extend(if trigger.subject == TriggerSubject::SourceCombatDamage {
                super::fragments::source_subject(catalog, face, ability, false)
            } else {
                object_subject(catalog, face, false)
            });
            output.text(if trigger.subject == TriggerSubject::SourceCombatDamage {
                " deals combat damage to a player, that player gets "
            } else {
                " deals damage to a player, that player gets "
            });
            if amount == 1 {
                output.text(super::fragments::counter_indefinite_article(change.counter));
            } else {
                output.token(RulesTextToken::Number(NumberToken {
                    expression: NumberExpr::Constant(amount),
                    style: NumberStyle::Word,
                }));
                output.text(" ");
            }
            output.token(RulesTextToken::Counter(change.counter));
            output.text(if amount == 1 { "." } else { "s." });
            if change.counter == crate::CounterKind::Poison {
                output.text(" (A player with ten or more poison counters loses the game.)");
            }
        }
        (TriggerEventKind::ZoneChange, TriggerSubject::DamagedBySourceThisTurn, None) => {
            let card_type = trigger_card_type(trigger.object_filter.as_ref())?;
            output.text("Whenever a ");
            output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
            output.text(" dealt damage by ");
            output.extend(object_subject(catalog, face, false));
            output.text(" this turn dies, put ");
            output.text(super::fragments::counter_indefinite_article(change.counter));
            output.token(RulesTextToken::Counter(change.counter));
            output.text(" on ");
            output.extend(object_subject(catalog, face, false));
            output.text(".");
        }
        (TriggerEventKind::ZoneChange, TriggerSubject::DamagedByAttachedSourceThisTurn, None) => {
            if change.amount != Some(NumberExpr::Constant(1)) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one attached damage-history counter",
                ));
            }
            let card_type = trigger_card_type(trigger.object_filter.as_ref())?;
            output.text("Whenever a ");
            output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
            output.text(" dealt damage by enchanted creature this turn dies, put ");
            output.text(super::fragments::counter_indefinite_article(change.counter));
            output.token(RulesTextToken::Counter(change.counter));
            output.text(" on that ");
            output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
            output.text(".");
        }
        (TriggerEventKind::SpellCast, TriggerSubject::Any, None)
            if change.amount == Some(NumberExpr::Constant(1)) =>
        {
            if sentence_start {
                append_spell_cast_prefix(&mut output, catalog, trigger)?;
            } else {
                super::trigger_render::append_spell_cast_prefix_lowercase(
                    &mut output,
                    catalog,
                    trigger,
                )?;
            }
            output.text(super::cast_counter_render::instruction(ability));
            output.text(super::fragments::counter_indefinite_article(change.counter));
            output.token(RulesTextToken::Counter(change.counter));
            output.text(" on ");
            output.extend(object_subject(catalog, face, false));
            output.text(".");
        }
        (TriggerEventKind::StepOrPhase, TriggerSubject::Any, Some(TriggerStep::End))
            if change.history_count =>
        {
            output.text("At the beginning of each end step, put ");
            output.text(super::fragments::counter_indefinite_article(change.counter));
            output.token(RulesTextToken::Counter(change.counter));
            output.text(" on ");
            output.extend(object_subject(catalog, face, false));
            output.text(" for each creature that died this turn.");
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "supported counter trigger",
            ));
        }
    }
    Ok(output.finish())
}

fn render_permanent_tapped_counter_trigger(
    output: &mut TokenBuilder,
    trigger: &crate::TriggerDefinition,
    change: &DecodedCounterChange,
) -> bool {
    if trigger.event != TriggerEventKind::PermanentTapped
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.object_filter.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || change.amount != Some(NumberExpr::Constant(1))
    {
        return false;
    }
    match (trigger.subject, change.counter) {
        (TriggerSubject::Any, crate::CounterKind::Wind) => {
            output.text("Whenever a permanent becomes tapped, put a ");
            output.token(RulesTextToken::Counter(change.counter));
            output.text(" on it.");
            true
        }
        (TriggerSubject::AttachedObject, crate::CounterKind::MinusZeroMinusTwo) => {
            output.text("Whenever enchanted creature becomes tapped, put a ");
            output.token(RulesTextToken::Counter(change.counter));
            output.text(" on it.");
            true
        }
        _ => false,
    }
}

fn render_end_step_damage_counter(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    trigger: &crate::TriggerDefinition,
    change: &DecodedCounterChange,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    super::end_step_damage_counter_render::render(
        catalog,
        trigger,
        change.counter,
        change.amount.as_ref(),
        object_subject(catalog, face, false),
    )
}

pub(super) fn render_conditional_source_counter_change(
    catalog: &DefinitionCatalog,
    face: AbilitySource,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "conditional source counter trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-controller upkeep conditional source counter",
        ));
    }
    let counter = ProgramDecoder::new(resolution_program(catalog, ability)?)?
        .conditional_source_counter_change()?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, put a ");
    output.token(RulesTextToken::Counter(counter));
    output.text(" on ");
    output.extend(object_subject(catalog, face, false));
    output.text(" if it has blocked or been blocked since your last upkeep. Otherwise, remove a ");
    output.token(RulesTextToken::Counter(counter));
    output.text(" from it.");
    Ok(output.finish())
}

fn render_single_counter_clause(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    change: &DecodedCounterChange,
) -> Result<(), RulesTextErrorKind> {
    if change.amount != Some(NumberExpr::Constant(1)) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one counter trigger change",
        ));
    }
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(" is dealt damage, put ");
    output.text(super::fragments::counter_indefinite_article(change.counter));
    output.token(RulesTextToken::Counter(change.counter));
    output.text(" on it.");
    Ok(())
}

fn trigger_card_type(
    predicate: Option<&TargetPredicate>,
) -> Result<crate::CardTypeId, RulesTextErrorKind> {
    let Some(TargetPredicate::PermanentTypes(types)) = predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "trigger permanent-type filter",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one trigger permanent type",
        ));
    };
    Ok(*card_type)
}

pub(super) fn render_player_set_counter_change(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source-counter player-set trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Draw)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller draw-step source-counter player change",
        ));
    }
    let change = ProgramDecoder::new(resolution_program(catalog, ability)?)?
        .set_change_by_source_counters()?;
    if !change.permanent_types.is_empty() || !change.players {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "player-only source-counter change",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your draw step, ");
    match change.proposal {
        ProposalKind::Damage => {
            output.extend(object_subject(catalog, face, false));
            output.text(" deals damage equal to the number of ");
            output.token(RulesTextToken::Counter(change.counter));
            output.text("s on it to each player.");
        }
        ProposalKind::LifeChange => {
            output.text("each player gains life equal to the number of ");
            output.token(RulesTextToken::Counter(change.counter));
            output.text("s on ");
            output.extend(object_subject(catalog, face, false));
            output.text(".");
        }
        _ => unreachable!("decoder restricts player-set counter changes"),
    }
    Ok(output.finish())
}

pub(super) fn render_staged_counter_payment(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.resolution_object_choice.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "counter payment without an object choice",
        ));
    }
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "staged counter payment trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller upkeep staged counter payment",
        ));
    }
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "staged resolution payment",
            ))?;
    let ResolutionPaymentCost::PerSourceCounter { cost, counter } = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "per-source-counter resolution cost",
        ));
    };
    if payment.payer != crate::TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller-paid staged resolution",
        ));
    }
    let preparation = catalog
        .program(
            payment
                .preparation_program
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "payment preparation program",
                ))?,
        )
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered payment preparation program",
        ))?;
    let preparation = ProgramDecoder::new(preparation)?.counter_change()?;
    if preparation.counter != counter || preparation.amount != Some(NumberExpr::Constant(1)) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one prepared source counter",
        ));
    }
    let alternate = catalog
        .program(
            payment
                .alternate_program
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "payment alternate program",
                ))?,
        )
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered payment alternate program",
        ))?;
    ProgramDecoder::new(alternate)?.sacrificed_target()?;
    let change = ProgramDecoder::new(resolution_program(catalog, ability)?)?
        .set_change_by_source_counters()?;
    if change.counter != counter
        || change.proposal != ProposalKind::Damage
        || change.permanent_types != [crate::PermanentType::Creature]
        || !change.players
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "creatures-and-players source-counter damage",
        ));
    }

    let subject = object_subject(catalog, face, false);
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, put ");
    output.text(super::fragments::counter_indefinite_article(counter));
    output.token(RulesTextToken::Counter(counter));
    output.text(" on ");
    output.extend(subject.clone());
    output.text(", then sacrifice ");
    output.extend(subject.clone());
    output.text(" unless you pay ");
    output.extend(super::fragments::mana_cost_tokens(catalog, cost)?);
    output.text(" for each ");
    output.token(RulesTextToken::Counter(counter));
    output.text(" on it. If you pay, ");
    output.extend(subject);
    output.text(" deals damage equal to the number of ");
    output.token(RulesTextToken::Counter(counter));
    output.text("s on it to each creature and each player.");
    Ok(output.finish())
}

pub(super) fn render_dynamic_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::Damage && trigger.subject == TriggerSubject::Source
    }) {
        return render_source_damage_life_gain(catalog, face, ability);
    }
    if ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::Damage
            && trigger.subject == TriggerSubject::Any
            && matches!(
                trigger.object_filter,
                Some(TargetPredicate::SpellOrCreatureColors(_))
            )
    }) {
        return render_colored_source_damage(catalog, face, ability);
    }
    if ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::AttackersDeclared
            && trigger.subject == TriggerSubject::Any
    }) {
        return render_attack_object_set_destroy(catalog, face, ability);
    }
    if ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::StepOrPhase
            && trigger.step == Some(TriggerStep::End)
            && trigger.subject == TriggerSubject::Any
    }) {
        return render_end_step_object_set_destroy(catalog, face, ability);
    }
    let program = resolution_program(catalog, ability)?;
    if has_query(program, QueryKind::PlayerHandSize) {
        return render_hand_size_change(catalog, face, ability, program);
    }
    if has_query(program, QueryKind::ControlledBasicLandCount) {
        return render_land_count_damage(catalog, face, program);
    }
    if ability.trigger.as_ref().is_some_and(|trigger| {
        trigger
            .captures
            .contains(&TriggerCapture::ActivePlayerUntappedLandsAtTurnStart)
    }) {
        return Ok(render_locked_land_damage(catalog, face));
    }
    if has_query(program, QueryKind::ObjectToughness) {
        return render_attached_toughness_damage(catalog, face, ability);
    }
    if has_query(program, QueryKind::ObjectOwner) && has_query(program, QueryKind::PlayerLifeTotal)
    {
        return render_owner_half_life_loss(catalog, face, ability, program);
    }
    Err(RulesTextErrorKind::InvalidProgramShape(
        "supported dynamic trigger query",
    ))
}

pub(super) fn render_attack_object_set_destroy(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attackers-declared object-set trigger",
        ))?;
    if trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::Any
        || trigger.step.is_some()
        || trigger.object_filter.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "global attackers-declared object-set trigger",
        ));
    }
    let payload = destruction(resolution_program(catalog, ability)?).ok_or(
        RulesTextErrorKind::InvalidProgramShape("attack-wide object-set destruction program"),
    )?;
    if !payload.selection.controlled() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attacking player's object set",
        ));
    }
    let noun = if payload.selection.types == [crate::PermanentType::Creature] {
        "creatures"
    } else {
        "permanents"
    };
    let mut output = TokenBuilder::default();
    output.text("Whenever a player attacks with one or more creatures, destroy all ");
    super::schedule_object_set_render::append_selection(&mut output, catalog, &payload.selection)?;
    for (kind, positive) in &payload.conditions {
        if matches!(
            kind,
            QueryKind::ObjectAttackedThisTurn | QueryKind::ObjectInSet
        ) {
            output.text(if *positive {
                " that attacked"
            } else {
                " that didn't attack"
            });
        }
    }
    for (kind, positive) in &payload.conditions {
        if *kind == QueryKind::ObjectContinuouslyControlledBySinceTurnStart {
            output.text(", except for ");
            output.text(noun);
            output.text(if *positive {
                " the player hasn't controlled continuously"
            } else {
                " the player has controlled continuously"
            });
            output.text(" since the beginning of the turn");
        }
    }
    output.text(".");
    if !payload.regeneration {
        output.text(" They can't be regenerated.");
    }
    Ok(output.finish())
}

fn render_end_step_object_set_destroy(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "end-step object-set trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "global end-step object-set trigger",
        ));
    }
    let payload = destruction(resolution_program(catalog, ability)?).ok_or(
        RulesTextErrorKind::InvalidProgramShape("end-step object-set destruction program"),
    )?;
    if !payload
        .conditions
        .iter()
        .any(|(kind, positive)| *kind == QueryKind::ObjectCouldAttackThisTurn && *positive)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "end-step object-set destruction eligibility condition",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of the end step, destroy all ");
    super::schedule_object_set_render::append_selection(&mut output, catalog, &payload.selection)?;
    for (kind, positive) in &payload.conditions {
        if *kind == QueryKind::ObjectAttackedThisTurn {
            output.text(if *positive {
                " that attacked"
            } else {
                " that didn't attack this turn"
            });
        }
    }
    output.text(", except for creatures that couldn't attack.");
    if !payload.regeneration {
        output.text(" They can't be regenerated.");
    }
    Ok(output.finish())
}

fn render_source_damage_life_gain(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source damage trigger",
        ))?;
    if trigger.controller_scope != TriggerControllerScope::Any
        || trigger.step.is_some()
        || trigger.object_filter.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unconditional source damage trigger",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [player, amount] = decoder.proposal(ProposalKind::LifeChange)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured player and damage amount",
        ));
    };
    if player.value_type != ValueType::Player
        || amount.value_type != ValueType::Int
        || decoder.number(*amount)? != NumberExpr::Variable(crate::NumberVariable::ChosenX)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured damage amount life gain",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    let current_controller = resolution_program(catalog, ability)?.operations.iter().any(|operation|
        matches!(operation, vizier_rules::Operation::Query {out, kind: vizier_rules::QueryKind::Controller, inputs}
            if *out == *player && inputs.len() == 1 && inputs[0].value_type == ValueType::Object));
    output.text(if current_controller {
        " deals damage, its controller gains that much life."
    } else {
        " deals damage, you gain that much life."
    });
    Ok(output.finish())
}

fn render_colored_source_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "colored source damage trigger",
        ))?;
    let Some(TargetPredicate::SpellOrCreatureColors(colors)) = &trigger.object_filter else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "colored source damage filter",
        ));
    };
    let [color] = colors.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one colored source damage filter",
        ));
    };
    if trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::Any
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || !trigger.additional_events.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || !trigger.captures.is_empty()
        || trigger.exclude_source
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "colored source damage trigger axes",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [player, amount] = decoder.proposal(ProposalKind::Damage)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured player and damage amount",
        ));
    };
    if player.value_type != ValueType::Player
        || amount.value_type != ValueType::Int
        || decoder.number(*amount)? != NumberExpr::Variable(crate::NumberVariable::ChosenX)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured damage amount source damage",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever a ");
    output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
    output.text(" creature or spell deals damage, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals that much damage to that creature's or spell's controller.");
    Ok(output.finish())
}

fn render_hand_size_change(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &vizier_rules::Program,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "chosen-player upkeep trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Any
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unconditional hand-size upkeep trigger",
        ));
    }
    let change = ProgramDecoder::new(program)?.hand_size_change()?;
    let mut output = TokenBuilder::default();
    let hand_owner = match (change.proposal, trigger.controller_scope) {
        (ProposalKind::Damage, TriggerControllerScope::ChosenPlayer) => {
            output.text("At the beginning of the chosen player's upkeep, ");
            output.extend(object_subject(catalog, face, false));
            output.text(" deals X damage to that player, where X is ");
            "their"
        }
        (ProposalKind::LifeChange, TriggerControllerScope::SourceController) => {
            output.text("At the beginning of your upkeep, you gain X life, where X is ");
            "your"
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "hand-size change recipient and trigger controller",
            ));
        }
    };
    match change.difference {
        DecodedHandSizeDifference::HandSizeMinus(value) => {
            output.text("the number of cards in ");
            output.text(hand_owner);
            output.text(" hand minus ");
            output.token(number(NumberExpr::Constant(value)));
        }
        DecodedHandSizeDifference::ConstantMinusHandSize(value) => {
            output.token(number(NumberExpr::Constant(value)));
            output.text(" minus the number of cards in ");
            output.text(hand_owner);
            output.text(" hand");
        }
    }
    output.text(".");
    Ok(output.finish())
}

fn render_land_count_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    program: &vizier_rules::Program,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let land_type = program.operations.iter().find_map(|operation| {
        let Operation::ConstInt { value, .. } = operation else {
            return None;
        };
        BasicLandType::ALL
            .into_iter()
            .find(|land_type| i64::from(land_type.runtime_bit()) == *value)
    });
    let land_type = land_type.ok_or(RulesTextErrorKind::InvalidProgramShape(
        "counted basic land type",
    ))?;
    let subtype = catalog
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Subtype,
        ))?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of each player's upkeep, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals damage to that player equal to the number of ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text("s they control.");
    Ok(output.finish())
}

/// Renders "At the beginning of each player's end step, tap all untapped
/// <lands> that player controls and <source> deals X damage to the player,
/// where X is the number of <lands> tapped this way."
pub(super) fn render_end_step_untapped_land_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("end step trigger"))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::Any
        || trigger.intervening_condition.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each-player end step trigger",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let subtype = untapped_land_damage_subtype(catalog, program)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of each player's end step, tap all untapped ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text("s that player controls and ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals X damage to the player, where X is the number of ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text("s tapped this way.");
    Ok(output.finish())
}

/// Reads the land subtype the program taps, after confirming it both taps that
/// set and deals the resulting count as damage.
fn untapped_land_damage_subtype(
    catalog: &DefinitionCatalog,
    program: &vizier_rules::Program,
) -> Result<crate::SubtypeId, RulesTextErrorKind> {
    let taps = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ForEach { operations, .. }
                if operations.iter().any(|nested| matches!(
                    nested,
                    Operation::ApplyAction { kind: vizier_rules::ActionKind::SetObjectTapped, .. }
                ))
        )
    });
    let counts = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectSetSize,
                ..
            }
        )
    });
    let damages = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                ..
            }
        )
    });
    let selects_untapped = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsInSetUntapped,
                ..
            }
        )
    });
    if !taps || !counts || !damages || !selects_untapped {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tap untapped lands then damage",
        ));
    }
    let land_type = program
        .operations
        .iter()
        .find_map(|operation| {
            let Operation::ConstInt { value, .. } = operation else {
                return None;
            };
            BasicLandType::ALL
                .into_iter()
                .find(|land_type| i64::from(land_type.runtime_bit()) == *value)
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "tapped basic land type",
        ))?;
    catalog
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Subtype,
        ))
}

fn render_locked_land_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("At the beginning of each player's upkeep, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals X damage to that player, where X is the number of untapped lands they controlled at the beginning of this turn.");
    output.finish()
}

fn render_attached_toughness_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !ability.traits.contains(&AbilityTrait::UsesAttachedObject) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-object toughness damage",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(effect_recipient(catalog, face, ability, false)?);
    output.text(" dies, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals damage equal to that creature's toughness to the creature's controller.");
    Ok(output.finish())
}

fn render_owner_half_life_loss(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &vizier_rules::Program,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let has_ceiling_half = match (program.parameters.as_slice(), program.operations.as_slice()) {
        (
            [source],
            [
                Operation::Query {
                    out: owner,
                    kind: QueryKind::ObjectOwner,
                    inputs,
                },
                body @ ..,
                Operation::Return,
            ],
        ) if inputs.as_slice() == [*source] => {
            crate::decode_life_fraction(body, *owner)
                == Some(crate::LifeFraction {
                    divisor: 2,
                    rounding: IntegerDivisionRounding::Ceiling,
                })
        }
        _ => false,
    };
    if !has_ceiling_half
        || ability.trigger.as_ref().is_none_or(|trigger| {
            trigger.event != TriggerEventKind::ZoneChange
                || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
                || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-death owner half-life loss",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" dies, its owner loses half their life, rounded up.");
    Ok(output.finish())
}

fn has_query(program: &vizier_rules::Program, query: QueryKind) -> bool {
    program
        .operations
        .iter()
        .any(|operation| matches!(operation, Operation::Query { kind, .. } if *kind == query))
}

include!("trigger_dynamic_tail.rs");
