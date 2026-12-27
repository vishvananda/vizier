//! A single chosen permanent as the cost of a mana source in another payment.

use vizier_content_magic::{AbilityDefinition, ActivationTracking, AdditionalCostDefinition};
use vizier_core::{ObjectId, PlayerId};

use super::super::in_flight::InFlightSubject;
use super::super::{AbilityActivation, MagicEngine, ManaAbilityActivation};
use super::{PlanGoal, PlanSources};
use crate::state::{
    LastKnownId, ManaRequirement, ObjectReference, StackChoices, ZoneChangeRequest, ZoneKind,
};

pub(in crate::game) fn supported(ability: &AbilityDefinition) -> bool {
    matches!(
        ability.additional_costs.as_slice(),
        [AdditionalCostDefinition::SacrificePermanent(_)
            | AdditionalCostDefinition::SacrificeAnotherPermanent(_)]
    ) && ability.mode_choice.is_none()
        && ability.activation.as_ref().is_some_and(|cost| {
            cost.is_mana_ability
                && !cost.source_disposition.leaves_battlefield()
                && cost.source_counter_cost.is_none()
        })
        && ability.activation_time_source_counter_payment().is_none()
}

pub(super) fn supports_parent(subject: InFlightSubject) -> bool {
    matches!(
        subject,
        InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::CombatDeclaration
    )
}

pub(in crate::game) fn offers(
    engine: &MagicEngine,
    player: PlayerId,
    activation: ManaAbilityActivation,
) -> Vec<ManaAbilityActivation> {
    let Some(cost) = cost(engine, activation) else {
        return Vec::new();
    };
    let choices = StackChoices::default();
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.additional_cost_object_matches(
                player,
                subject(activation),
                cost,
                *object,
                &choices,
            )
        })
        .map(|object| ManaAbilityActivation {
            sacrifice: Some(object),
            ..activation
        })
        .collect()
}

/// Whether two activations of one source can stand in one payment: each
/// pays with a permanent of its own, and nothing else limits the ability.
pub(super) fn may_share_source(
    engine: &MagicEngine,
    prior: ManaAbilityActivation,
    next: ManaAbilityActivation,
) -> bool {
    prior.source != next.source
        || prior.sacrifice.is_none() && next.sacrifice.is_none()
        || repeatable(engine, prior) && repeatable(engine, next)
}

fn repeatable(engine: &MagicEngine, activation: ManaAbilityActivation) -> bool {
    activation.sacrifice.is_some()
        && engine
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .filter(|ability| supported(ability))
            .and_then(|ability| ability.activation.as_ref())
            .is_some_and(|cost| {
                cost.source_symbol_tap_state().is_none()
                    && cost.tracking == ActivationTracking::None
            })
}

/// The most sacrifices that the test of a payment tries together.
const MAXIMUM_SACRIFICES: usize = 8;

/// Whether the player can pay with mana abilities that sacrifice a permanent
/// (rules 601.2g and 605.3a). The plan of a payment never chooses a
/// permanent to sacrifice, so this test names the choices for it.
///
/// Work: nothing without such a source. Else one plan for each multiset of at
/// most `MAXIMUM_SACRIFICES` abilities and kinds of mana.
pub(super) fn can_pay(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    requirements: &[ManaRequirement],
    reserved_tap: Option<ObjectId>,
) -> bool {
    if !supports_parent(subject) {
        return false;
    }
    let offers = engine
        .payable_mana_abilities_for_subject(player, subject, &[])
        .into_iter()
        .filter(|offer| offer.sacrifice.is_some())
        .collect::<Vec<_>>();
    if offers.is_empty() {
        return false;
    }
    let mut shapes = Vec::<ManaAbilityActivation>::new();
    for offer in &offers {
        let shape = ManaAbilityActivation {
            sacrifice: None,
            ..*offer
        };
        if !shapes.contains(&shape) {
            shapes.push(shape);
        }
    }
    let test = Test {
        engine,
        player,
        subject,
        requirements,
        reserved_tap,
        offers,
        shapes,
    };
    test.extend(&mut Vec::new(), 0)
}

struct Test<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    requirements: &'a [ManaRequirement],
    reserved_tap: Option<ObjectId>,
    offers: Vec<ManaAbilityActivation>,
    shapes: Vec<ManaAbilityActivation>,
}

impl Test<'_> {
    fn extend(&self, selected: &mut Vec<ManaAbilityActivation>, first: usize) -> bool {
        if selected.len() == MAXIMUM_SACRIFICES {
            return false;
        }
        (first..self.shapes.len()).any(|index| {
            let next = self.offers.iter().copied().find(|offer| {
                ManaAbilityActivation {
                    sacrifice: None,
                    ..*offer
                } == self.shapes[index]
                    && self
                        .engine
                        .mana_source_compatible_with_sequence(*offer, selected)
            });
            let Some(next) = next else {
                return false;
            };
            selected.push(next);
            let plan = PlanSources {
                selected: selected.as_slice(),
                reserved_tap: self.reserved_tap,
                ..PlanSources::default()
            };
            let paid = self
                .engine
                .payment_plan(
                    self.player,
                    self.subject,
                    self.requirements,
                    plan,
                    PlanGoal::Check,
                )
                .is_some()
                || self.extend(selected, index);
            selected.pop();
            paid
        })
    }
}

fn cost(
    engine: &MagicEngine,
    activation: ManaAbilityActivation,
) -> Option<&AdditionalCostDefinition> {
    let ability =
        engine.effective_mana_ability_definition(activation.source, activation.ability_ordinal)?;
    supported(ability).then(|| &ability.additional_costs[0])
}

fn subject(activation: ManaAbilityActivation) -> InFlightSubject {
    InFlightSubject::ActivatedAbility(AbilityActivation {
        source: activation.source,
        ability_ordinal: activation.ability_ordinal,
    })
}

pub(super) fn plan(
    engine: &MagicEngine,
    payer: PlayerId,
    activation: ManaAbilityActivation,
    preceding_zone_changes: usize,
) -> Option<(ZoneChangeRequest, LastKnownId)> {
    let choices = StackChoices {
        ordered_objects: vec![ObjectReference::Live(activation.sacrifice?)],
        ..StackChoices::default()
    };
    engine.plan_single_sacrifice_cost(
        payer,
        subject(activation),
        &choices,
        &choices.ordered_objects,
        cost(engine, activation)?,
        preceding_zone_changes,
    )
}
