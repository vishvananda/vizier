use super::decode::{DecodedDestroySelector, ProgramDecoder};
use super::fragments::{
    TokenBuilder, ability_activation_prefix, attached_target_card_type, effect_recipient,
    mana_cost_tokens, object_subject, source_subject,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, AbilityZone, CounterKind, DefinitionCatalog,
    ManaKind, ManaSymbol, NumberExpr, ResolutionPaymentCost, ResolutionPaymentOutcome,
    SourceTapCondition, StaticOperation, TargetPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerDefinition, TriggerEventKind,
    TriggerPlayer, TriggerStep, TriggerSubject, decode_static_operation,
};
use vizier_rules::{
    ActionKind, ObjectRelationKind, Operation, ProposalKind, QueryKind, RegionKind, SelectorKind,
    ValueType,
};
#[path = "trigger_render_attached_detach.rs"]
mod attached_detach;
#[path = "trigger_attached_fixed_damage_render.rs"]
mod attached_fixed_damage;
#[path = "trigger_countered_draw_render.rs"]
mod countered_draw;
#[path = "trigger_source_death_render.rs"]
mod source_death;
pub(super) use source_death::event as source_death_event;
#[path = "trigger_source_life_render.rs"]
mod source_life;
pub(super) use source_life::render_source_life_change_trigger;
#[path = "trigger_render_damage.rs"]
mod damage;
#[path = "trigger_entry_cards_render.rs"]
mod entry_cards;
#[path = "trigger_entry_damage_render.rs"]
mod entry_damage;
#[path = "trigger_entry_damage_source.rs"]
pub(super) mod entry_damage_source;
#[path = "trigger_entry_divided_damage_render.rs"]
mod entry_divided_damage;
#[path = "trigger_extremal_destruction_render.rs"]
mod extremal_destruction;
#[path = "trigger_opponent_damage_render.rs"]
mod opponent_damage;
pub(super) use attached_fixed_damage::render as render_attached_fixed_damage;
pub(super) use damage::render_source_tap_controller_and_creature_damage;
pub use entry_damage::decode_source_entry_damage;
pub(super) use entry_damage::render_source_entry_damage;
pub(super) use extremal_destruction::render as render_extremal_destruction_trigger;
pub(super) use opponent_damage::render as render_opponent_damage;
#[path = "trigger_double_life_render.rs"]
mod double_life;
#[path = "trigger_step_prefix_render.rs"]
mod step_prefix;
#[path = "trigger_turn_lived_mana_render.rs"]
mod turn_lived_mana;
use step_prefix::append_simple_step_prefix;
pub(super) use step_prefix::{
    SimpleTriggerContext, append_simple_trigger_prefix, append_source_controller_step_prefix,
    append_source_entry_or_attack_prefix,
};
pub(super) use turn_lived_mana::render_face_up as render_face_up_turn_lived_mana;
pub(super) fn render_cumulative_upkeep(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "cumulative-upkeep trigger",
        ))?;
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "cumulative-upkeep payment",
            ))?;
    let uses_dash_wording = matches!(
        payment.cost,
        ResolutionPaymentCost::PerSourceCounterLife { .. }
            | ResolutionPaymentCost::PerSourceCounterAndLife { .. }
            | ResolutionPaymentCost::PerSourceCounterPlacement { .. }
    );
    let (sacrificed, payment_text) = match &payment.cost {
        ResolutionPaymentCost::MoveSelectedPermanents {
            mandatory: false,
            destination,
            selection,
            quantity_variable,
            minimum,
            maximum,
            exact_source_counter,
        } => {
            let land = catalog.registries.card_types.id_for("Land").ok_or(
                RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::CardType),
            )?;
            let creature = catalog.registries.card_types.id_for("Creature").ok_or(
                RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::CardType),
            )?;
            if *destination != AbilityZone::Graveyard
                || (selection.card_types != [land] && selection.card_types != [creature])
                || selection.color.is_some()
                || selection.tapped.is_some()
                || selection.controller != Some(TriggerPlayer::AbilityController)
                || selection.creator.is_some()
                || selection.object.is_some()
                || *quantity_variable != 0
                || *minimum != 0
                || *maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
                || *exact_source_counter != Some(crate::CounterKind::Age)
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "cumulative-upkeep sacrifice cost",
                ));
            }
            let noun = if selection.card_types == [land] {
                "land"
            } else {
                "creature"
            };
            (Some(noun), Vec::new())
        }
        ResolutionPaymentCost::PerSourceCounter { cost, .. } => {
            let mut text = TokenBuilder::default();
            text.extend(mana_cost_tokens(catalog, *cost)?);
            (None, text.finish())
        }
        ResolutionPaymentCost::PerSourceCounterLife {
            amount,
            counter: CounterKind::Age,
        } => (
            None,
            vec![RulesTextToken::Text(format!("—Pay {amount} life."))],
        ),
        ResolutionPaymentCost::PerSourceCounterPlacement {
            counter: CounterKind::Age,
            placed_counter,
            amount,
        } if *amount > 0 => {
            let mut text = TokenBuilder::default();
            text.text("—Put ");
            if *amount == 1 {
                text.text(placed_counter.source_article());
            } else {
                text.text(format!("{amount} "));
            }
            text.text(placed_counter.source_name());
            text.text(if *amount == 1 {
                " counter on "
            } else {
                " counters on "
            });
            text.extend(object_subject(catalog, face, false));
            text.text(".");
            (None, text.finish())
        }
        ResolutionPaymentCost::PerSourceCounterAndLife { cost, life, .. } => {
            let mut text = TokenBuilder::default();
            text.text("—Pay ");
            text.extend(mana_cost_tokens(catalog, *cost)?);
            text.text(" and ");
            text.token(RulesTextToken::Number(NumberToken {
                expression: NumberExpr::Constant(i64::from(*life)),
                style: NumberStyle::Digits,
            }));
            text.text(" life.");
            (None, text.finish())
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "cumulative-upkeep cost",
            ));
        }
    };
    if trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Any
        || !trigger.captures.is_empty()
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on
            != if sacrificed.is_some() {
                ResolutionPaymentOutcome::Paid
            } else {
                ResolutionPaymentOutcome::Declined
            }
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-controller cumulative-upkeep trigger",
        ));
    }
    if let Some(noun) = sacrificed {
        if payment.preparation_program.is_none() || payment.alternate_program.is_none() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "cumulative-upkeep sacrifice follow-up",
            ));
        }
        return Ok(vec![RulesTextToken::Text(format!(
            "Cumulative upkeep—Sacrifice a {noun}."
        ))]);
    }
    let mut output = TokenBuilder::default();
    if uses_dash_wording {
        output.text("Cumulative upkeep");
    } else {
        output.text("Cumulative upkeep ");
    }
    output.extend(payment_text);
    Ok(output.finish())
}
pub(super) fn render_upkeep_basic_land_type_landwalk(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "chosen-landwalk upkeep trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Any
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen-landwalk upkeep trigger",
        ));
    }
    let mut output = TokenBuilder::default();
    append_simple_step_prefix(&mut output, catalog, face, ability, trigger)?;
    output.text(", choose a land type. ");
    output.extend(object_subject(catalog, face, true));
    output.text(" gains landwalk of the chosen type until end of turn.");
    Ok(output.finish())
}
pub(super) fn render_music_counter_and_ability(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one music-counter target",
        ));
    };
    if target.minimum != 1 || target.maximum != 1 || !target.distinct {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "required music-counter target",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "music-counter resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [target_parameter, ..] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "music-counter target parameter",
        ));
    };
    let [proposal_target, counter, amount] = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            vizier_rules::Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs,
            } => Some(inputs.as_slice()),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "music-counter proposal operands",
        ))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "music-counter proposal operands",
        ));
    };
    if proposal_target != target_parameter
        || decoder.integer(*counter)? != CounterKind::Music.runtime_tag()
        || decoder.integer(*amount)? != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "music-counter proposal",
        ));
    }
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one granted music ability",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered music ability contribution",
            ))?;
    let StaticOperation::GrantAbility {
        independent: false,
        ordinal,
        only_if_no_rampage: false,
    } = decode_static_operation(continuous)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("music ability contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "granted music ability contribution",
        ));
    };
    let granted = catalog
        .abilities
        .iter()
        .find(|candidate| candidate.owner == face.id && candidate.ordinal == ordinal)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered music ability",
        ))?;
    let granted_text = render_music_upkeep_text(catalog, face, granted)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Put a ");
    output.token(RulesTextToken::Counter(CounterKind::Music));
    output.text(" on target ");
    output.extend(super::fragments::target_phrase(catalog, target)?);
    output.text(". If it doesn't have \"");
    output.extend(granted_text);
    output.text("\" it gains that ability.");
    Ok(output.finish())
}
fn render_music_upkeep_text(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_cumulative_upkeep(catalog, face, ability)?;
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "music ability payment",
            ))?;
    let ResolutionPaymentCost::PerSourceCounter { cost, counter } = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "music ability per-counter payment",
        ));
    };
    if counter != CounterKind::Music
        || catalog
            .cost(cost)
            .is_none_or(|value| value.symbols != [ManaSymbol::Generic(1)])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "music ability upkeep cost",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "music ability resolution program",
        ))?;
    if !ProgramDecoder::new(program)?.destroy_target()? {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "music ability declined destroy",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, destroy this creature unless you pay ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(" for each ");
    output.token(RulesTextToken::Counter(CounterKind::Music));
    output.text(" on it,");
    Ok(output.finish())
}
pub(super) fn is_simple_trigger_mechanic(mechanic: &str) -> bool {
    matches!(
        mechanic,
        "discard.each_opponent"
            | "trigger.upkeep_attached_controller_damage"
            | "trigger.end_step_attached_controller_damage"
            | "trigger.upkeep_controller_surveil"
            | "trigger.upkeep_controller_scry"
            | "trigger.upkeep_controller_mill"
            | "trigger.upkeep_active_player_damage"
            | "trigger.upkeep_ability_controller_damage"
            | "trigger.source_death_controller_life"
            | "trigger.source_death_controller_mana"
            | "trigger.source_death_controller_draw"
            | "trigger.death_observer_draw"
            | "trigger.resolution_turn_lived_mana_by_damage"
            | "trigger.attached_combat_double_life"
            | "trigger.attached_controller_upkeep_draw"
            | "trigger.attached_death_draw"
            | "trigger.attached_tap_draw"
            | "zone.destroy_related_objects"
            | "zone.destroy_tapped_payment_subtype"
            | "trigger.zone_change_damage_subject_controller"
            | "trigger.mana_activation_player_damage"
            | "trigger.source_tap_controller_damage"
            | "trigger.attached_permanent_tap_controller_damage"
            | "trigger.draw_step_ability_controller_damage"
            | "trigger.later_land_play_controller_damage"
            | "trigger.opponent_permanent_tap_controller_life"
            | "trigger.opponent_permanent_tap_controller_may_gain_life"
            | "trigger.attacker_unblocked_controller_life"
            | "trigger.zone_entry_life"
            | "trigger.source_enters_controller_damage"
            | "trigger.enters_draw_countered_creatures"
            | "trigger.source_enters_draw"
            | "trigger.draw_on_controlled_entry"
            | "trigger.draw_on_controlled_entry_group"
            | "trigger.source_enters_mill"
            | "trigger.source_enters_unattach_equipment"
            | "trigger.source_enters_mill_then_may_move_region_card"
            | "trigger.source_enters_scry"
            | "trigger.source_attacks_scry"
            | "trigger.source_attacks_tap_target"
            | "trigger.source_enters_surveil"
            | "trigger.source_attacks_surveil"
            | "trigger.source_card_flow_draw"
            | "trigger.source_card_flow_mill"
            | "trigger.source_card_flow_surveil"
            | "trigger.source_card_flow_scry"
            | "trigger.source_event_gain_life"
            | "explore"
            | "trigger.draw_step_active_player_draw"
            | "trigger.end_step_source_sacrifice"
            | "trigger.state_sacrifice_source"
            | "trigger.state_source_counter_clear"
    )
}
pub(super) fn render_simple_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(tokens) = double_life::render(catalog, face, ability)? {
        return Ok(tokens);
    }
    if let Some(tokens) = turn_lived_mana::render(catalog, face, ability)? {
        return Ok(tokens);
    }
    if ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.intervening_condition.as_ref())
        == Some(&crate::TriggerConditionDefinition::SourceWasWebSlung)
    {
        return super::web_slinging_render::entry(catalog, face, ability);
    }
    if ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.intervening_condition.as_ref())
        == Some(&crate::TriggerConditionDefinition::SourceSpectaclePaid)
    {
        return super::spectacle_render::entry(catalog, face, ability);
    }
    if ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.intervening_condition.as_ref())
        == Some(&crate::TriggerConditionDefinition::SourceProwlPaid)
    {
        return super::prowl_render::entry(catalog, face, ability);
    }
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "trigger definition",
        ))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "trigger resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let mut output = TokenBuilder::default();
    let context = append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?;
    if attached_detach::append(&mut output, catalog, face, trigger, context, &decoder)? {
        return Ok(output.finish());
    }
    if context == SimpleTriggerContext::SourceAttacks
        && decoder.unique_set_object_tapped() == Ok(true)
    {
        let [target] = ability.targets.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one attack-tap target",
            ));
        };
        output.text(", tap target ");
        output.extend(super::fragments::target_phrase(catalog, target)?);
        output.text(".");
        return Ok(output.finish());
    }
    if let Some((group, count)) = crate::decode_group_discard(program) {
        output.text(", ");
        entry_cards::group_discard(&mut output, group, count);
    } else if let Ok((count, recovery)) = super::mill_decode::decode_entry_mill(program) {
        entry_cards::mill(&mut output, context, count, recovery)?;
    } else if let Ok(count) = decoder.scry_count(false) {
        if !matches!(
            context,
            SimpleTriggerContext::SourceEnters
                | SimpleTriggerContext::ControllerUpkeep
                | SimpleTriggerContext::ControllerEnd
                | SimpleTriggerContext::SourceAttacks
                | SimpleTriggerContext::SourceDies
                | SimpleTriggerContext::SourceLeaves
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source scry trigger context",
            ));
        }
        output.text(format!(", scry {count}."));
    } else if let Ok(count) = decoder.surveil_count() {
        if !matches!(
            context,
            SimpleTriggerContext::SourceEnters
                | SimpleTriggerContext::ControllerUpkeep
                | SimpleTriggerContext::SourceAttacks
                | SimpleTriggerContext::SourceDies
                | SimpleTriggerContext::SourceLeaves
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source surveil trigger context",
            ));
        }
        output.text(format!(", surveil {count}."));
    } else if let Ok([explorer, controller]) = decoder.action(vizier_rules::ActionKind::Explore) {
        if context != SimpleTriggerContext::SourceEnters
            || decoder.program.parameters.as_slice() != [*explorer, *controller]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source explores on entry",
            ));
        }
        output.text(", it explores.");
    } else if let Ok([_, amount]) = decoder.proposal(ProposalKind::Damage) {
        append_simple_damage(
            &mut output,
            catalog,
            face,
            ability,
            context,
            decoder.number(*amount)?,
        )?;
    } else if let Ok([_, amount]) = decoder.proposal(ProposalKind::LifeChange) {
        append_simple_life_change(&mut output, context, decoder.number(*amount)?)?;
    } else if let Ok(amount) = decoder.optional_life_gain() {
        if context != SimpleTriggerContext::OpponentSubtypeTapped {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "opponent permanent optional life-gain trigger",
            ));
        }
        output.text(", you may gain ");
        output.token(number(crate::NumberExpr::Constant(amount)));
        output.text(" life.");
    } else if let Ok([_, amount]) = decoder.proposal(ProposalKind::Draw) {
        if let Some(draw) = super::object_count_render::decode_draw(catalog, decoder.program) {
            output.text(", ");
            draw.append_draw(&mut output, catalog, true);
            output.text(".");
        } else if let Some(counter) = countered_draw::decode(decoder.program, *amount)? {
            output.text(", draw a card for each creature you control with a ");
            output.token(RulesTextToken::Counter(counter));
            output.text(" on it.");
        } else {
            append_simple_draw(&mut output, context, &decoder.number(*amount)?)?;
        }
    } else if decoder.sacrificed_target().is_ok() {
        append_simple_sacrifice(&mut output, catalog, face, ability, context)?;
    } else if let Ok(counter) = decoder.remove_all_source_counters() {
        if context != SimpleTriggerContext::StateCondition {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-counter clear state trigger",
            ));
        }
        output.text(", remove all ");
        output.token(RulesTextToken::Counter(counter));
        output.text("s from it.");
    } else if let Ok(mana) = decoder.add_resource() {
        if context != SimpleTriggerContext::SourceDies || mana.amount <= 0 {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-death fixed mana trigger",
            ));
        }
        let kind = mana.kind.ok_or(RulesTextErrorKind::InvalidProgramShape(
            "fixed mana trigger kind",
        ))?;
        output.text(", add ");
        for _ in 0..mana.amount {
            output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
        }
        output.text(".");
    } else if let Ok(regeneration_allowed) =
        decoder.destroy_related_objects(ObjectRelationKind::CombatOpponent)
    {
        if context != SimpleTriggerContext::SourceDies || regeneration_allowed {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-death nonregenerable combat-opponent destruction",
            ));
        }
        output
            .text(", destroy all creatures blocking or blocked by it. They can't be regenerated.");
    } else if let Ok(destroyed) = decoder.destroy_objects() {
        let DecodedDestroySelector::PermanentSubtypesTappedForAbilityThisTurn(subtypes) =
            destroyed.selector
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-death tapped-payment destruction",
            ));
        };
        let [subtype] = subtypes.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one source-death tapped-payment subtype",
            ));
        };
        if context != SimpleTriggerContext::SourceDies || !destroyed.regeneration_allowed {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-death tapped-payment destruction",
            ));
        }
        let subtype = catalog.registries.subtypes.id_for(subtype).ok_or(
            RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::Subtype),
        )?;
        output.text(", destroy all ");
        output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
        output.text(" tapped this turn to pay for its abilities.");
    } else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "supported simple trigger effect",
        ));
    }
    Ok(output.finish())
}

pub(super) fn render_discard_exile(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    validate_controller_discard_trigger(ability)?;
    validate_discard_exile_program(ability_program(catalog, ability)?)?;
    Ok(vec![RulesTextToken::Text(
        "Whenever you discard a card, exile that card from your graveyard.".to_owned(),
    )])
}

pub(super) fn render_discard_source_modifier(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    validate_controller_discard_trigger(ability)?;
    let mut output = TokenBuilder::default();
    output.text("Whenever you discard a card, ");
    output.extend(super::source_trigger_effect_render::render(
        catalog, ability,
    )?);
    Ok(output.finish())
}

fn validate_controller_discard_trigger(
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let Some(trigger) = &ability.trigger else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "discard trigger definition",
        ));
    };
    if trigger.event != TriggerEventKind::ZoneChange
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone != Some(AbilityZone::Hand)
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Discard
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Any
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "discard trigger axes",
        ));
    }
    Ok(())
}

fn ability_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered discard trigger resolution program",
        ))
}

fn validate_discard_exile_program(
    program: &vizier_rules::Program,
) -> Result<(), RulesTextErrorKind> {
    let [object, controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "discarded object and controller parameters",
        ));
    };
    if program.kind != vizier_rules::ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || object.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed discard trigger parameters",
        ));
    }
    let [
        Operation::ResolveRegion {
            out: graveyard,
            kind: RegionKind::Graveyard,
            owner: Some(graveyard_owner),
        },
        Operation::Query {
            out: present,
            kind: QueryKind::ObjectInRegion,
            inputs: present_inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "discard trigger resolution program",
        ));
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ResolveRegion {
            out: exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: move_inputs,
        },
    ] = then_operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "discard trigger exile branch",
        ));
    };
    if graveyard_owner != controller
        || present_inputs.as_slice() != [*object, *graveyard]
        || condition != present
        || !else_operations.is_empty()
        || input != object
        || move_inputs.as_slice() != [*target, *exile, *controller]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "discard trigger resolution operands",
        ));
    }
    Ok(())
}

pub(super) fn render_source_death_exile(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability_program(catalog, ability)?;
    if program.kind != vizier_rules::ProgramKind::TriggerResolution
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
            )
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-death exile resolution program",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "When this creature dies, exile it.".to_owned(),
    )])
}

pub(super) fn render_permanent_tap_or_nontap_activation_player_change(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "permanent interaction trigger",
        ))?;
    let Some(TargetPredicate::PermanentTypes(types)) = &trigger.object_filter else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "permanent interaction type filter",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one permanent interaction type",
        ));
    };
    if trigger.event != TriggerEventKind::PermanentTapped
        || trigger.additional_events != [TriggerEventKind::AbilityActivated]
        || trigger.activation_cost_filter != TriggerActivationCostFilter::DoesNotTapSource
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "permanent tap-or-activation trigger axes",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    match (trigger.controller_scope, trigger.subject) {
        (TriggerControllerScope::Any, TriggerSubject::AttachedObject)
            if ability.traits.contains(&AbilityTrait::UsesAttachedObject) =>
        {
            output.text("enchanted ");
            output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
            output.text(" becomes tapped or a player activates an ability of enchanted ");
            output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
        }
        (TriggerControllerScope::Any, TriggerSubject::Any) => {
            output.text("an ");
            output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
            output.text(" becomes tapped or a player activates an ");
            output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
            output.text("'s ability");
        }
        (TriggerControllerScope::OpponentOfSourceController, TriggerSubject::Any) => {
            output.text("an ");
            output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
            output.text(" an opponent controls becomes tapped or an opponent activates an ");
            output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
            output.text("'s ability");
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "permanent interaction controller and subject",
            ));
        }
    }
    output.text(" without ");
    output.token(RulesTextToken::TapSymbol);
    output.text(" in its activation cost, ");

    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "permanent interaction resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    if let Ok([_, amount]) = decoder.proposal(ProposalKind::Damage) {
        output.extend(object_subject(catalog, face, false));
        output.text(" deals ");
        output.token(number(decoder.number(*amount)?));
        output.text(" damage to that ");
        output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
        output.text("'s controller.");
    } else if let Ok([_, amount]) = decoder.proposal(ProposalKind::LifeChange) {
        output.text("you gain ");
        output.token(number(decoder.number(*amount)?));
        output.text(" life.");
    } else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "permanent interaction player change",
        ));
    }
    Ok(output.finish())
}

pub(super) fn render_scheduled_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    super::schedule_trigger_render::render(catalog, face, ability)
}

fn append_simple_zone_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Result<SimpleTriggerContext, RulesTextErrorKind> {
    if let Some(
        mechanic @ ("trigger.draw_on_controlled_entry" | "trigger.draw_on_controlled_entry_group"),
    ) = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|term| term.external_id.as_str())
    {
        super::controlled_entry_counter_render::append_draw_prefix(
            output,
            catalog,
            ability,
            mechanic == "trigger.draw_on_controlled_entry_group",
        )?;
        return Ok(SimpleTriggerContext::ControlledEntry);
    }
    if super::death_group_render::append_prefix(output, catalog, ability)? {
        return Ok(SimpleTriggerContext::SourceDies);
    }
    if trigger.subject == crate::TriggerSubject::AttachedObject
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Graveyard)
        && ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        // The Aura's enchanted object, even when the effect targets a player.
        output.text("When ");
        output.extend(super::fragments::attached_subject(catalog, face, false)?);
        output.text(" dies");
        return Ok(SimpleTriggerContext::AttachedDies);
    }
    if trigger.subject == crate::TriggerSubject::Source
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Graveyard)
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Sacrifice
        && trigger.controller_scope == TriggerControllerScope::SourceController
    {
        output.text("When you sacrifice ");
        output.extend(source_subject(catalog, face, ability, false));
        return Ok(SimpleTriggerContext::SourceDies);
    }
    if trigger.subject == crate::TriggerSubject::Source
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Graveyard)
    {
        output.text("When ");
        output.extend(source_subject(catalog, face, ability, false));
        output.text(source_death::event(
            catalog,
            face,
            super::granted_source_render::attached_granted_source_type_id(catalog, face, ability),
        ));
        return Ok(SimpleTriggerContext::SourceDies);
    }
    if trigger.subject == crate::TriggerSubject::Source
        && trigger.from_zone.is_none()
        && trigger.to_zone == Some(AbilityZone::Battlefield)
        && trigger.object_filter.is_none()
        && trigger.controller_scope == TriggerControllerScope::Any
    {
        output.text("When ");
        output.extend(source_subject(catalog, face, ability, false));
        output.text(" enters");
        return Ok(SimpleTriggerContext::SourceEnters);
    }
    if trigger.subject == crate::TriggerSubject::Source
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone.is_none()
        && trigger.object_filter.is_none()
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
    {
        output.text("When ");
        output.extend(source_subject(catalog, face, ability, false));
        output.text(" leaves the battlefield");
        return Ok(SimpleTriggerContext::SourceLeaves);
    }
    let Some(TargetPredicate::PermanentTypes(types)) = &trigger.object_filter else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "zone-change permanent-type filter",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one zone-change card type",
        ));
    };
    output.text("Whenever ");
    output.text(if trigger.exclude_source {
        "another "
    } else {
        "a "
    });
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    match (trigger.from_zone, trigger.to_zone) {
        (Some(AbilityZone::Battlefield), Some(AbilityZone::Graveyard)) => {
            output.text(" is put into a graveyard from the battlefield");
        }
        (_, Some(AbilityZone::Battlefield)) => {
            output.text(" enters");
            if trigger.controller_scope == TriggerControllerScope::SourceController {
                output.text(" the battlefield under your control");
            }
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "supported zone-change direction",
            ));
        }
    }
    Ok(SimpleTriggerContext::ZoneChange(*card_type))
}

fn append_simple_tapped_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Result<SimpleTriggerContext, RulesTextErrorKind> {
    if trigger.subject == crate::TriggerSubject::Source
        && trigger.controller_scope == TriggerControllerScope::SourceController
        && trigger.object_filter.is_none()
    {
        output.text("Whenever ");
        output.extend(source_subject(catalog, face, ability, false));
        output.text(" becomes tapped");
        return Ok(SimpleTriggerContext::SourceTapped);
    }
    if ability.traits.contains(&AbilityTrait::UsesAttachedObject) {
        let card_type = attached_target_card_type(catalog, face)?;
        output.text("Whenever ");
        output.extend(effect_recipient(catalog, face, ability, false)?);
        output.text(" becomes tapped");
        return Ok(SimpleTriggerContext::AttachedTapped(card_type));
    }
    let Some(TargetPredicate::PermanentSubtypes(subtypes)) = &trigger.object_filter else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent tapped subtype filter",
        ));
    };
    let [subtype] = subtypes.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one opponent tapped subtype",
        ));
    };
    let article = catalog
        .registries
        .subtypes
        .get(*subtype)
        .map_or("a ", |entry| {
            super::fragments::indefinite_article_for_text(&entry.external_id)
        });
    output.text("Whenever ");
    output.text(article);
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    output.text(" an opponent controls becomes tapped");
    Ok(SimpleTriggerContext::OpponentSubtypeTapped)
}

pub(super) fn append_source_tap_condition(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    condition: SourceTapCondition,
) {
    match condition {
        SourceTapCondition::Any => {}
        SourceTapCondition::Tapped | SourceTapCondition::Untapped => {
            output.text(", if ");
            output.extend(object_subject(catalog, face, false));
            output.text(if condition == SourceTapCondition::Tapped {
                " is tapped"
            } else {
                " is untapped"
            });
        }
    }
}

fn append_simple_damage(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    context: SimpleTriggerContext,
    amount: NumberExpr,
) -> Result<(), RulesTextErrorKind> {
    output.text(", ");
    if matches!(
        context,
        SimpleTriggerContext::ControllerDraw
            | SimpleTriggerContext::SourceTapped
            | SimpleTriggerContext::SourceEnters
    ) {
        output.text("it");
    } else {
        output.extend(source_subject(catalog, face, ability, false));
    }
    output.text(" deals ");
    output.token(number(amount));
    output.text(" damage to ");
    match context {
        SimpleTriggerContext::AttachedUpkeep
        | SimpleTriggerContext::EachUpkeep
        | SimpleTriggerContext::ManaActivation => output.text("that player"),
        SimpleTriggerContext::ControllerUpkeep
        | SimpleTriggerContext::SourceEnters
        | SimpleTriggerContext::ControllerDraw
        | SimpleTriggerContext::LaterLandPlay
        | SimpleTriggerContext::SourceTapped => output.text("you"),
        SimpleTriggerContext::ControllerEnd
            if ability.traits.contains(&AbilityTrait::UsesAttachedObject) =>
        {
            output.extend(effect_recipient(catalog, face, ability, false)?);
            output.text("'s controller");
        }
        SimpleTriggerContext::ZoneChange(card_type)
        | SimpleTriggerContext::AttachedTapped(card_type) => {
            output.text("that ");
            output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
            output.text("'s controller");
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "damage trigger recipient",
            ));
        }
    }
    output.text(".");
    Ok(())
}

fn append_simple_life_change(
    output: &mut TokenBuilder,
    context: SimpleTriggerContext,
    amount: NumberExpr,
) -> Result<(), RulesTextErrorKind> {
    if !matches!(
        context,
        SimpleTriggerContext::OpponentSubtypeTapped
            | SimpleTriggerContext::ZoneChange(_)
            | SimpleTriggerContext::SourceDies
            | SimpleTriggerContext::SourceLeaves
            | SimpleTriggerContext::SourceAttacks
            | SimpleTriggerContext::SourceEnters
            | SimpleTriggerContext::SourceDealtDamage
            | SimpleTriggerContext::SourceAttacksUnblocked
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "life-change trigger recipient",
        ));
    }
    output.text(", you gain ");
    output.token(number(amount));
    output.text(" life.");
    Ok(())
}

fn append_simple_draw(
    output: &mut TokenBuilder,
    context: SimpleTriggerContext,
    amount: &NumberExpr,
) -> Result<(), RulesTextErrorKind> {
    if context == SimpleTriggerContext::AttachedDies {
        let NumberExpr::Constant(count) = amount else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "fixed attached-creature death draw",
            ));
        };
        if *count <= 0 {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "positive attached-creature death draw",
            ));
        }
        output.text(", you draw ");
        if *count == 1 {
            output.text("a card.");
        } else {
            output.text(
                super::vocabulary::cardinal_word(*count)
                    .map_or_else(|| count.to_string(), str::to_owned),
            );
            output.text(" cards.");
        }
        return Ok(());
    }
    if matches!(
        context,
        SimpleTriggerContext::SourceEnters
            | SimpleTriggerContext::ControlledEntry
            | SimpleTriggerContext::SourceAttacks
            | SimpleTriggerContext::SourceDies
            | SimpleTriggerContext::SourceLeaves
    ) && let NumberExpr::Constant(count) = amount
        && *count > 1
    {
        output.text(", draw ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: amount.clone(),
            style: NumberStyle::Word,
        }));
        output.text(" cards.");
        return Ok(());
    }
    if *amount != NumberExpr::Constant(1) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "additional-card draw trigger",
        ));
    }
    match context {
        SimpleTriggerContext::EachDraw | SimpleTriggerContext::AttachedControllerDraw => {
            output.text(", that player draws an additional card.");
            Ok(())
        }
        SimpleTriggerContext::ControllerEnd
        | SimpleTriggerContext::SourceEnters
        | SimpleTriggerContext::ControlledEntry
        | SimpleTriggerContext::SourceDies
        | SimpleTriggerContext::SourceLeaves
        | SimpleTriggerContext::SourceAttacks
        | SimpleTriggerContext::SourceDealtDamage => {
            output.text(", draw a card.");
            Ok(())
        }
        SimpleTriggerContext::AttachedUpkeep => {
            output.text(", that player draws a card.");
            Ok(())
        }
        SimpleTriggerContext::AttachedTapped(_) => {
            output.text(", you draw a card.");
            Ok(())
        }
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "draw trigger context",
        )),
    }
}

fn append_simple_sacrifice(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    context: SimpleTriggerContext,
) -> Result<(), RulesTextErrorKind> {
    if context != SimpleTriggerContext::StateCondition {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "state-trigger sacrifice",
        ));
    }
    output.text(", sacrifice ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(".");
    Ok(())
}

pub(super) fn render_optional_payment_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.resolution_object_choice.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional trigger payment without an object choice",
        ));
    }
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "trigger definition",
        ))?;
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "resolution payment",
            ))?;
    let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed optional payment",
        ));
    };
    let effect = decode_effect(catalog, ability)?;
    let mut output = TokenBuilder::default();
    output.extend(trigger_prefix(catalog, face, ability, trigger)?);
    match payment.effect_on {
        ResolutionPaymentOutcome::Paid => {
            append_optional_payment(
                &mut output,
                catalog,
                payment.payer,
                cost,
                effect,
                face,
                ability,
            )?;
        }
        ResolutionPaymentOutcome::Declined => {
            append_unless_payment(
                &mut output,
                catalog,
                cost,
                effect,
                face,
                ability,
                trigger.event == TriggerEventKind::AttackersDeclared
                    && trigger.subject == crate::TriggerSubject::Source,
            )?;
        }
    }
    Ok(output.finish())
}
include!("trigger_optional_life_render.rs");
pub(super) fn render_optional_payment_trigger_that_creature(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut tokens = render_optional_payment_trigger(catalog, face, ability)?;
    for token in &mut tokens {
        if let RulesTextToken::Text(text) = token {
            *text = text.replace("untap the creature", "untap that creature");
        }
    }
    Ok(tokens)
}
include!("trigger_render_spell_cast.rs");
include!("trigger_render_damage_payment.rs");

pub(super) fn trigger_prefix(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unconditional optional-payment trigger",
        ));
    }
    let mut output = TokenBuilder::default();
    match trigger.event {
        TriggerEventKind::SpellCast => append_spell_cast_prefix(&mut output, catalog, trigger)?,
        TriggerEventKind::ZoneChange => append_death_trigger(&mut output, catalog, trigger)?,
        TriggerEventKind::AttackersDeclared
            if trigger.subject == crate::TriggerSubject::Source
                && trigger.step.is_none()
                && trigger.from_zone.is_none()
                && trigger.to_zone.is_none()
                && trigger.object_filter.is_none()
                && trigger.controller_scope == TriggerControllerScope::Any
                && !trigger.exclude_source =>
        {
            output.text("Whenever ");
            output.extend(object_subject(catalog, face, false));
            output.text(" attacks");
        }
        TriggerEventKind::StepOrPhase if trigger.step == Some(TriggerStep::Upkeep) => {
            append_upkeep_trigger(&mut output, catalog, face, ability, trigger)?;
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "supported optional-payment trigger event",
            ));
        }
    }
    Ok(output.finish())
}

#[path = "trigger_spell_cast_prefix.rs"]
mod spell_cast_prefix;
pub(super) use spell_cast_prefix::{append_spell_cast_prefix, append_spell_cast_prefix_lowercase};

fn append_death_trigger(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> Result<(), RulesTextErrorKind> {
    let Some(TargetPredicate::PermanentTypes(types)) = &trigger.object_filter else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "permanent death trigger filter",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one death trigger card type",
        ));
    };
    if trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "battlefield-to-graveyard death trigger",
        ));
    }
    let type_name = catalog
        .registries
        .card_types
        .get(*card_type)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered death-trigger card type",
        ))?
        .external_id
        .as_str();
    let starts_with_vowel = type_name
        .as_bytes()
        .first()
        .is_some_and(|first| matches!(first, b'A' | b'E' | b'I' | b'O' | b'U'));
    output.text(if starts_with_vowel {
        "Whenever an "
    } else {
        "Whenever a "
    });
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    match trigger.controller_scope {
        TriggerControllerScope::Any => {}
        TriggerControllerScope::SourceController => output.text(" you control"),
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "death-trigger controller scope",
            ));
        }
    }
    if trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Sacrifice {
        output.text(" is sacrificed");
    } else if type_name == "Creature" {
        output.text(" dies");
    } else {
        output.text(" is put into a graveyard from the battlefield");
    }
    if trigger.zone_change_reason == crate::ZoneChangeReasonFilter::NotSacrifice {
        output.text(", if it wasn't sacrificed");
    }
    Ok(())
}

fn append_upkeep_trigger(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Result<(), RulesTextErrorKind> {
    match trigger.controller_scope {
        TriggerControllerScope::SourceController => {
            output.text("At the beginning of your upkeep");
        }
        TriggerControllerScope::Any
            if ability.traits.contains(&AbilityTrait::UsesAttachedObject) =>
        {
            output.text("At the beginning of the upkeep of ");
            output.extend(effect_recipient(catalog, face, ability, false)?);
            output.text("'s controller");
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "controller or attached-controller upkeep trigger",
            ));
        }
    }
    Ok(())
}

fn append_optional_payment(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    payer: TriggerPlayer,
    cost: crate::CostExprId,
    effect: ResolutionEffect,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    match payer {
        TriggerPlayer::AbilityController => output.text(", you may pay "),
        TriggerPlayer::OpponentOfAbilityController => output.text(", an opponent may pay "),
        TriggerPlayer::ActivePlayer => output.text(", that player may pay "),
        TriggerPlayer::SubjectController
        | TriggerPlayer::EventActor
        | TriggerPlayer::FirstWillingOpponent
        | TriggerPlayer::AnyPlayer
        | TriggerPlayer::TargetOwner { .. }
        | TriggerPlayer::DefendingPlayer
        | TriggerPlayer::TargetPlayer { .. } => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "supported optional-payment payer",
            ));
        }
    }
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(if payer == TriggerPlayer::ActivePlayer {
        ". If the player does, "
    } else {
        ". If you do, "
    });
    append_effect(output, catalog, face, ability, effect, true, false)
}

include!("trigger_render_payment_tail.rs");
