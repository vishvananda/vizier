//! Ability-owned programs, costs and generated definitions.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::DefinitionRow;
use crate::{
    AbilityDefinition, AbilityOwner, AbilityPrograms, ModeChoiceDefinition, ResolutionPaymentCost,
    TriggerCapture,
};

pub(super) fn ability(value: &AbilityDefinition, add: &mut impl FnMut(DefinitionRow)) {
    let AbilityDefinition {
        id: _,
        owner,
        ordinal: _,
        kind: _,
        active_zones: _,
        activation,
        additional_costs: _,
        target_count_cost_increase,
        variable_mana_requirement: _,
        variable_mana_life_gain_bound: _,
        variable_maximum: _,
        trigger,
        trigger_rule: _,
        resolution_payment,
        resolution_sacrifice: _,
        resolution_object_choice: _,
        resolution_number_choice: _,
        resolution_subgame: _,
        resolution_objects: _,
        resolution_mana_spend_restrictions: _,
        static_contributions,
        targets: _,
        mode_choice,
        traits: _,
        captures: _,
        link: _,
        token_definitions,
        emblem_definition,
        named_conjure_definitions,
        mechanic: _,
        programs,
        display: _,
    } = value;
    match owner {
        AbilityOwner::Face(id) => add(DefinitionRow::Face(*id)),
        AbilityOwner::Token(id) => add(DefinitionRow::Token(*id)),
    }
    let AbilityPrograms {
        condition,
        cost,
        resolution,
        replacement,
        continuous,
        event_body,
    } = programs;
    for id in [*condition, *cost, *resolution, *replacement, *event_body]
        .into_iter()
        .flatten()
        .chain(continuous.iter().copied())
    {
        add(DefinitionRow::Program(id));
    }
    for entry in static_contributions {
        add(DefinitionRow::Program(entry.program));
        if let Some(value) = entry.value {
            add(DefinitionRow::Program(value.program));
        }
    }
    for definition in emblem_definition.iter().chain(named_conjure_definitions) {
        add(DefinitionRow::Card(*definition));
    }
    for &token in token_definitions {
        add(DefinitionRow::Token(token));
    }
    if let Some(id) = activation.as_ref().and_then(|a| a.mana_cost) {
        add(DefinitionRow::Cost(id));
    }
    if let Some(adjustment) = activation.as_ref().and_then(|a| a.cost_adjustment) {
        add(DefinitionRow::Program(adjustment.program));
    }
    if let Some(value) = activation.as_ref().and_then(|a| a.variable_mana_cost_value) {
        add(DefinitionRow::Program(value.value.program));
    }
    if let Some(increase) = target_count_cost_increase {
        add(DefinitionRow::Cost(increase.cost));
    }
    if let Some(trigger) = trigger {
        if let Some(id) = trigger.condition_program {
            add(DefinitionRow::Program(id));
        }
        if let Some(crate::TriggerConditionDefinition::Program(id)) = trigger.intervening_condition
        {
            add(DefinitionRow::Program(id));
        }
        for capture in &trigger.captures {
            capture_cost(*capture, add);
        }
    }
    if let Some(payment) = resolution_payment {
        for id in [payment.preparation_program, payment.alternate_program]
            .into_iter()
            .flatten()
        {
            add(DefinitionRow::Program(id));
        }
        payment_cost(&payment.cost, add);
    }
    if let Some(choice) = mode_choice {
        modes(choice, add);
    }
}

fn modes(value: &ModeChoiceDefinition, add: &mut impl FnMut(DefinitionRow)) {
    let ModeChoiceDefinition {
        chooser: _,
        branch,
        unchosen: _,
        commander_both: _,
        maximum_condition,
        allow_repetition: _,
        spree_costs,
        weights: _,
        cleave,
        awaken,
        overload,
        entwine,
        escalate,
        minimum: _,
        maximum: _,
        modes,
    } = value;
    for id in spree_costs.iter().copied().chain(
        [
            *overload,
            cleave.as_ref().map(|c| c.mana_cost),
            awaken.as_ref().map(|c| c.mana_cost),
            entwine.as_ref().map(|c| c.mana_cost),
            escalate.as_ref().map(|c| c.mana_cost),
        ]
        .into_iter()
        .flatten(),
    ) {
        add(DefinitionRow::Cost(id));
    }
    match branch {
        Some(crate::CastingBranch::AdditionalCost(cost)) => {
            add(DefinitionRow::Cost(cost.mana_cost));
        }
        Some(
            crate::CastingBranch::Kicker
            | crate::CastingBranch::Gift
            | crate::CastingBranch::Madness
            | crate::CastingBranch::Teamwork
            | crate::CastingBranch::TeamworkBoth
            | crate::CastingBranch::KickerModes
            | crate::CastingBranch::Bargain,
        )
        | None => {}
    }
    if let Some(program) = maximum_condition.and_then(|count| count.test.program()) {
        add(DefinitionRow::Program(program));
    }
    for mode in modes {
        add(DefinitionRow::Program(mode.program));
        for &id in &mode.continuous_programs {
            add(DefinitionRow::Program(id));
        }
        for &id in &mode.token_definitions {
            add(DefinitionRow::Token(id));
        }
    }
}

fn capture_cost(value: TriggerCapture, add: &mut impl FnMut(DefinitionRow)) {
    match value {
        TriggerCapture::ReplicatePayments(crate::ReplicateCost::Mana(id))
        | TriggerCapture::SquadPayments(crate::SquadCost::Mana(id)) => add(DefinitionRow::Cost(id)),
        TriggerCapture::ReplicatePayments(
            crate::ReplicateCost::Energy(_)
            | crate::ReplicateCost::SpellMana
            | crate::ReplicateCost::Casualty(_),
        )
        | TriggerCapture::TimesKicked
        | TriggerCapture::ExploitedBySource
        | TriggerCapture::EnlistedCreature
        | TriggerCapture::ActivatedStackAbility
        | TriggerCapture::ActivatedObject
        | TriggerCapture::SourceZoneChangeSuccessor
        | TriggerCapture::ZoneChangeSuccessor
        | TriggerCapture::ActivePlayerUntappedLandsAtTurnStart
        | TriggerCapture::DamagedBySourceThisTurnDied
        | TriggerCapture::LifeLost
        | TriggerCapture::LifeGained
        | TriggerCapture::DefendingPlayer
        | TriggerCapture::GiftRecipient
        | TriggerCapture::SpellManaSpent
        | TriggerCapture::SpellColorsSpent
        | TriggerCapture::SpellColoredManaSpent
        | TriggerCapture::PriorSpellsCastThisTurn
        | TriggerCapture::PriorQualifiedCasts(_)
        | TriggerCapture::ConspirePaid
        | TriggerCapture::PaidCounterAmount
        | TriggerCapture::SourceCastFromHand
        | TriggerCapture::ZoneChangePredecessor
        | TriggerCapture::AttackingPlayer
        | TriggerCapture::DamageRecipientObject
        | TriggerCapture::StepAttachedObject
        | TriggerCapture::BattlefieldEntryActor
        | TriggerCapture::DrawingPlayer
        | TriggerCapture::BattlefieldEntryController
        | TriggerCapture::DiscardCauseController
        | TriggerCapture::DiscardingPlayer
        | TriggerCapture::EventMembers
        | TriggerCapture::BlockPairMembers
        | TriggerCapture::SpellCaster
        | TriggerCapture::SquadPayments(crate::SquadCost::ExileGraveyard(_)) => {}
    }
}

fn payment_cost(value: &ResolutionPaymentCost, add: &mut impl FnMut(DefinitionRow)) {
    match value {
        ResolutionPaymentCost::Fixed(id)
        | ResolutionPaymentCost::FixedReflexive {
            cost: id,
            reflexive_ordinal: _,
        }
        | ResolutionPaymentCost::PerSelectedPermanent {
            cost: id,
            selection: _,
        }
        | ResolutionPaymentCost::PerSourceCounter {
            cost: id,
            counter: _,
        }
        | ResolutionPaymentCost::PerSourceCounterAndLife {
            cost: id,
            counter: _,
            life: _,
        } => add(DefinitionRow::Cost(*id)),
        ResolutionPaymentCost::CostList { mana, parts: _ } => {
            if let Some(mana) = mana {
                add(DefinitionRow::Cost(*mana));
            }
        }
        ResolutionPaymentCost::CollectEvidence {
            exile_event_card: _,
            minimum_mana_value: _,
            reflexive_ordinal: _,
        }
        | ResolutionPaymentCost::AnyAmount
        | ResolutionPaymentCost::AnyLife { .. }
        | ResolutionPaymentCost::DynamicGeneric(_)
        | ResolutionPaymentCost::PlayerCounters { .. }
        | ResolutionPaymentCost::SourceCounters {
            counter: _,
            amount: _,
        }
        | ResolutionPaymentCost::MoveSelectedPermanents {
            destination: _,
            selection: _,
            quantity_variable: _,
            minimum: _,
            maximum: _,
            exact_source_counter: _,
            mandatory: _,
        }
        | ResolutionPaymentCost::MoveSelectedCards {
            zone: _,
            owner: _,
            object: _,
            count: _,
            destination: _,
        }
        | ResolutionPaymentCost::SourcePowerLife
        | ResolutionPaymentCost::PerSourceCounterLife {
            amount: _,
            counter: _,
        }
        | ResolutionPaymentCost::PerSourceCounterPlacement {
            counter: _,
            placed_counter: _,
            amount: _,
        }
        | ResolutionPaymentCost::DiscardCards { count: _ }
        | ResolutionPaymentCost::MillCards { count: _ }
        | ResolutionPaymentCost::FixedPlayerCounters { .. }
        | ResolutionPaymentCost::Life { amount: _ }
        | ResolutionPaymentCost::AnteTopCardOfLibrary => {}
    }
}
