//! Mana abilities that can fund the spell a controlled player must cast.

use std::collections::{BTreeSet, VecDeque};

use vizier_core::PlayerId;

use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::game::mana::{ManaSpendKind, ManaSpendPermissions, can_contribute};
use crate::game::{MagicEngine, ManaAbilityActivation};
use crate::state::{ManaRequirement, ManaUnit};

struct LandAbility {
    activation: ManaAbilityActivation,
    resources: Option<Vec<ManaUnit>>,
    activation_cost: Vec<ManaRequirement>,
    activation_spend_kind: ManaSpendKind,
}

impl LandAbility {
    fn can_fund(
        &self,
        cost: &[ManaRequirement],
        kind: &ManaSpendKind,
        permissions: &ManaSpendPermissions,
    ) -> bool {
        self.resources.as_ref().map_or_else(
            || {
                cost.iter().any(|cost| {
                    crate::game::payment_requirement::requirement_amount(*cost).get() > 0
                })
            },
            |units| can_contribute(units, cost, kind, permissions),
        )
    }
}

pub(in crate::game) fn retain(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    selected: &[ManaAbilityActivation],
    payable: &mut Vec<ManaAbilityActivation>,
) {
    let Some(cursor) = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == subject && cursor.decision_player == player)
    else {
        return;
    };
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return;
    };
    if payable.is_empty() || !super::is_instructed_cast(engine, subject) {
        return;
    }
    let Some(life) = engine.life_after_mana_sources(player, selected) else {
        return;
    };
    let Some(costs) = engine.spell_payment_options_with_static_modifiers(subject, choices) else {
        return;
    };
    let spell_costs = costs
        .into_iter()
        .filter_map(|(cost, _, paid_life)| {
            (crate::game::life_paid_mana::life_covers_cost(life, u64::from(paid_life))
                && crate::game::life_paid_mana::can_pay_life(
                    engine.rules_query(),
                    player,
                    u64::from(paid_life),
                ))
            .then_some(cost)
        })
        .collect::<Vec<_>>();
    let spell_kind = engine.mana_spend_kind_for_subject(subject);
    let spell_permissions = engine.mana_spend_permissions_for_subject(player, subject);
    let activation_permissions = engine.mana_spend_permissions(player);
    let lands = engine
        .structurally_available_mana_abilities(player)
        .into_iter()
        .filter(|offer| {
            super::mana_source_allowed(engine, subject, offer.source)
                && !selected.iter().any(|used| used.source == offer.source)
                && engine.mana_source_compatible_with_additional_cost(*offer)
                && i64::from(engine.mana_source_life_cost(*offer)) <= life
                && crate::game::life_paid_mana::can_pay_life(
                    engine.rules_query(),
                    player,
                    u64::from(engine.mana_source_life_cost(*offer)),
                )
        })
        .filter_map(|activation| {
            let activation_cost = engine.mana_activation_requirements(activation)?;
            let counted = engine
                .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
                .is_some_and(|ability| ability.activation_time_source_counter_payment().is_some());
            // An amount-bearing activation has not announced its value yet.
            // An unknown production query must also remain available for the
            // checked payment boundary to report.
            let resources = (!counted).then(|| engine.mana_units(activation)).flatten();
            Some(LandAbility {
                activation,
                resources,
                activation_cost,
                activation_spend_kind: engine
                    .mana_spend_kind_for_activation_source(activation.source),
            })
        })
        .collect::<Vec<_>>();
    let useful = contributing_abilities(
        &lands,
        &spell_costs,
        &spell_kind,
        &spell_permissions,
        &activation_permissions,
    );
    payable.retain(|offer| {
        // Convoke, delve, improvise, and other payment actions are not
        // activations of a mana ability.
        engine
            .effective_mana_ability_definition(offer.source, offer.ability_ordinal)
            .is_none()
            || useful.contains(&offer.offer())
    });
}

fn contributing_abilities(
    lands: &[LandAbility],
    spell_costs: &[Vec<ManaRequirement>],
    spell_kind: &ManaSpendKind,
    spell_permissions: &ManaSpendPermissions,
    activation_permissions: &ManaSpendPermissions,
) -> BTreeSet<ManaAbilityActivation> {
    let mut frontier = VecDeque::new();
    let mut useful = BTreeSet::new();
    for (index, land) in lands.iter().enumerate() {
        if spell_costs
            .iter()
            .any(|cost| land.can_fund(cost, spell_kind, spell_permissions))
        {
            useful.insert(land.activation);
            frontier.push_back(index);
        }
    }
    // Work backwards from the spell. Merely paying another land's cost
    // cannot make a cycle of unrelated abilities useful to the cast.
    while let Some(index) = frontier.pop_front() {
        let consumer = &lands[index];
        if consumer.activation_cost.is_empty() {
            continue;
        }
        for (index, land) in lands.iter().enumerate() {
            if land.activation.source != consumer.activation.source
                && !useful.contains(&land.activation)
                && land.can_fund(
                    &consumer.activation_cost,
                    &consumer.activation_spend_kind,
                    activation_permissions,
                )
            {
                useful.insert(land.activation);
                frontier.push_back(index);
            }
        }
    }
    useful
}
