use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, BasicLandType, DefinitionCatalog,
    ResolutionPaymentCost, ResolutionPaymentOutcome, ResolutionSacrificeChooser,
    ResolutionSacrificeOutcome, SourceTapCondition, TargetPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerPlayer, TriggerStep, TriggerSubject,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, object_subject};
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render_creature_death_sacrifice_land(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let sacrifice = sacrifice(ability, "creature death land sacrifice")?;
    let creature = card_type(catalog, "Creature", "creature card type")?;
    let land = card_type(catalog, "Land", "land card type")?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != crate::TriggerSubject::Any
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || sacrifice.predicate != TargetPredicate::PermanentTypes(vec![land])
        || sacrifice.controller != TriggerPlayer::SubjectController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || sacrifice.minimum != 1
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Sacrificed
    {
        return Err(invalid("creature death land sacrifice"));
    }
    Ok(vec![RulesTextToken::Text(
        "Whenever a creature dies, that creature's controller sacrifices a land of their choice."
            .to_owned(),
    )])
}

pub(in crate::rules_text) fn render_enters_sacrifice_creature(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability
        .resolution_sacrifice
        .as_ref()
        .is_some_and(|s| s.unless_opponent_counters.is_some())
    {
        return super::super::corrupted_render::sacrifice(catalog, ability);
    }
    let trigger = trigger(ability)?;
    let sacrifice = sacrifice(ability, "enters sacrifice creature")?;
    let creature = card_type(catalog, "Creature", "creature card type")?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Source
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || sacrifice.predicate != TargetPredicate::PermanentTypes(vec![creature])
        || sacrifice.controller != TriggerPlayer::AbilityController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || sacrifice.minimum != 1
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Sacrificed
    {
        return Err(invalid("enters sacrifice creature"));
    }
    Ok(vec![RulesTextToken::Text(
        "When this creature enters, sacrifice a creature.".to_owned(),
    )])
}

pub(super) fn render_enters_sacrifice_land(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let sacrifice = sacrifice(ability, "land-entry sacrifice")?;
    let land = card_type(catalog, "Land", "land card type")?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![land]))
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.exclude_source
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || sacrifice.predicate != TargetPredicate::PermanentTypes(vec![land])
        || sacrifice.controller != TriggerPlayer::AbilityController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || sacrifice.minimum != 1
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Always
    {
        return Err(invalid("land-entry sacrifice"));
    }
    Ok(vec![RulesTextToken::Text(
        "When this land enters, sacrifice a land.".to_owned(),
    )])
}

pub(super) fn render_spell_cast_counter_unless_sacrifice_permanent(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let sacrifice = sacrifice(ability, "spell-cast sacrifice counter")?;
    let permanent_type = one_permanent_type(catalog, &sacrifice.predicate, "spell-cast cost")?;
    if trigger.event != TriggerEventKind::SpellCast
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter != Some(TargetPredicate::Spell)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Any
        || ability.active_zones.zones.as_slice() != [AbilityZone::Stack]
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || sacrifice.controller != TriggerPlayer::AbilityController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || sacrifice.minimum != 0
        || sacrifice.effect_on != ResolutionSacrificeOutcome::DeclinedOrUnavailable
        || !ability.targets.is_empty()
    {
        return Err(invalid("spell-cast counter unless sacrifice permanent"));
    }
    resolution_decoder(catalog, ability)?
        .require_action(vizier_rules::ActionKind::CounterStackObject)?;
    Ok(vec![
        RulesTextToken::Text(
            "When you cast this spell, counter it unless you sacrifice a ".to_owned(),
        ),
        RulesTextToken::CardType(permanent_type, TermCase::Lowercase),
        RulesTextToken::Text(".".to_owned()),
    ])
}

pub(super) fn render_each_player_upkeep_sacrifice_permanent(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let sacrifice = sacrifice(ability, "each-player upkeep sacrifice")?;
    let permanent_type = one_permanent_type(catalog, &sacrifice.predicate, "upkeep sacrifice")?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Any
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || sacrifice.controller != TriggerPlayer::ActivePlayer
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || sacrifice.minimum != 1
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Always
        || !ability.targets.is_empty()
    {
        return Err(invalid("each-player upkeep sacrifice permanent"));
    }
    Ok(vec![
        RulesTextToken::Text(
            "At the beginning of each player's upkeep, that player sacrifices a ".to_owned(),
        ),
        RulesTextToken::CardType(permanent_type, TermCase::Lowercase),
        RulesTextToken::Text(" of their choice.".to_owned()),
    ])
}

pub(super) fn render_upkeep_basic_land_sacrifice_untap(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let payment = ability
        .resolution_payment
        .as_ref()
        .ok_or_else(|| invalid("upkeep basic-land sacrifice payment"))?;
    let ResolutionPaymentCost::MoveSelectedPermanents {
        mandatory: false,
        destination,
        selection,
        quantity_variable,
        minimum,
        maximum,
        exact_source_counter,
    } = &payment.cost
    else {
        return Err(invalid("upkeep basic-land sacrifice payment cost"));
    };
    let land = card_type(catalog, "Land", "land card type")?;
    let [subtype] = selection.required_subtypes.as_slice() else {
        return Err(invalid("one basic-land subtype"));
    };
    let subtype_name = catalog
        .registries
        .subtypes
        .get(*subtype)
        .map(|value| value.external_id.as_str())
        .ok_or_else(|| invalid("basic-land subtype"))?;
    if !BasicLandType::ALL
        .into_iter()
        .any(|land_type| land_type.oracle_name() == subtype_name)
        || trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Any
        || *destination != AbilityZone::Graveyard
        || selection.card_types.as_slice() != [land]
        || selection.color.is_some()
        || selection.tapped.is_some()
        || !selection.excluded_keywords.is_empty()
        || selection.controller != Some(TriggerPlayer::AbilityController)
        || selection.creator.is_some()
        || selection.object.is_some()
        || *quantity_variable != 0
        || *minimum == 0
        || minimum != maximum
        || exact_source_counter.is_some()
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(invalid("upkeep basic-land sacrifice untap"));
    }
    resolution_decoder(catalog, ability)?
        .require_action(vizier_rules::ActionKind::SetObjectTapped)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, you may sacrifice ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(*minimum)),
        style: NumberStyle::Word,
    }));
    output.text(" ");
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    if *minimum != 1 {
        output.text("s");
    }
    output.text(". If you do, untap ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}

fn trigger(ability: &AbilityDefinition) -> Result<&crate::TriggerDefinition, RulesTextErrorKind> {
    ability
        .trigger
        .as_deref()
        .ok_or(invalid("triggered registered contract"))
}

fn sacrifice<'a>(
    ability: &'a AbilityDefinition,
    shape: &'static str,
) -> Result<&'a crate::ResolutionSacrificeDefinition, RulesTextErrorKind> {
    ability
        .resolution_sacrifice
        .as_deref()
        .ok_or(invalid(shape))
}

fn card_type(
    catalog: &DefinitionCatalog,
    name: &str,
    shape: &'static str,
) -> Result<crate::CardTypeId, RulesTextErrorKind> {
    catalog
        .registries
        .card_types
        .id_for(name)
        .ok_or(invalid(shape))
}

fn one_permanent_type(
    catalog: &DefinitionCatalog,
    predicate: &TargetPredicate,
    shape: &'static str,
) -> Result<crate::CardTypeId, RulesTextErrorKind> {
    let TargetPredicate::PermanentTypes(types) = predicate else {
        return Err(invalid(shape));
    };
    let [card_type] = types.as_slice() else {
        return Err(invalid(shape));
    };
    catalog
        .registries
        .card_types
        .get(*card_type)
        .is_some()
        .then_some(*card_type)
        .ok_or_else(|| invalid(shape))
}

fn resolution_decoder<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<ProgramDecoder<'a>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(|| invalid("trigger resolution program"))?;
    ProgramDecoder::new(program)
}

const fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}
