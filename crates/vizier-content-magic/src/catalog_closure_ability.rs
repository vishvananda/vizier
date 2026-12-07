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
        named_conjure_definition,
        mechanic: _,
        programs,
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
    } = programs;
    for id in [*condition, *cost, *resolution, *replacement]
        .into_iter()
        .flatten()
        .chain(continuous.iter().copied())
    {
        add(DefinitionRow::Program(id));
    }
    for entry in static_contributions {
        add(DefinitionRow::Program(entry.program));
    }
    for definition in [emblem_definition, named_conjure_definition]
        .into_iter()
        .flatten()
    {
        add(DefinitionRow::Card(*definition));
    }
    for &token in token_definitions {
        add(DefinitionRow::Token(token));
    }
    if let Some(id) = activation.as_ref().and_then(|a| a.mana_cost) {
        add(DefinitionRow::Cost(id));
    }
    if let Some(increase) = target_count_cost_increase {
        add(DefinitionRow::Cost(increase.cost));
    }
    if let Some(trigger) = trigger {
        if let Some(id) = trigger.condition_program {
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
        commander_both: _,
        allow_repetition: _,
        spree_costs,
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
        TriggerCapture::ReplicatePayments(crate::ReplicateCost::Energy(_))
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
        | TriggerCapture::DefendingPlayer
        | TriggerCapture::GiftRecipient
        | TriggerCapture::SpellManaSpent
        | TriggerCapture::PriorSpellsCastThisTurn
        | TriggerCapture::ConspirePaid
        | TriggerCapture::PaidCounterAmount
        | TriggerCapture::SourceCastFromHand
        | TriggerCapture::ZoneChangePredecessor
        | TriggerCapture::AttackingPlayer
        | TriggerCapture::DamageRecipientObject
        | TriggerCapture::StepAttachedObject
        | TriggerCapture::BattlefieldEntryActor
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
        ResolutionPaymentCost::CollectEvidence {
            minimum_mana_value: _,
            reflexive_ordinal: _,
        }
        | ResolutionPaymentCost::AnyAmount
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
        | ResolutionPaymentCost::Life { amount: _ }
        | ResolutionPaymentCost::AnteTopCardOfLibrary => {}
    }
}
