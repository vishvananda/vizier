//! A single chosen permanent as the cost of a mana source in another payment.

use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::{AbilityDefinition, ActivationTracking, AdditionalCostDefinition};
use vizier_core::{ObjectId, PlayerId};

use super::super::in_flight::InFlightSubject;
use super::super::mana::{ManaSpendPermissions, color_kind};
use super::super::payment_requirement::requirement_amount;
use super::super::{AbilityActivation, MagicEngine, ManaAbilityActivation};
use super::{PlanGoal, PlanSources};
use crate::state::{
    LastKnownId, ManaKind, ManaRequirement, ManaUnit, ObjectReference, StackChoices,
    ZoneChangeRequest, ZoneKind,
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
const MAXIMUM_SACRIFICES: usize = 16;

/// Whether the player can pay with mana abilities that sacrifice a permanent
/// (rules 601.2g and 605.3a). The plan of a payment never chooses a
/// permanent to sacrifice, so this test names the choices for it.
///
/// Work: nothing without such a source, and nothing more when the sacrifices
/// cannot give enough mana. Else one plan for each multiset of shapes. The
/// abilities that give the same mana the cost can use are one shape, and a
/// multiset is no larger than the mana that the cost asks, the permanents to
/// sacrifice, or `MAXIMUM_SACRIFICES`.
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
    let asked = Asked::of(engine, player, subject, requirements);
    let victims = offers
        .iter()
        .filter_map(|offer| offer.sacrifice)
        .collect::<BTreeSet<_>>();
    let limit = asked.total.min(victims.len()).min(MAXIMUM_SACRIFICES);
    let shapes = shapes(engine, player, &offers, &asked);
    if !asked.within_reach(engine, player, subject, &shapes, limit) {
        return false;
    }
    let test = Test {
        engine,
        player,
        subject,
        requirements,
        reserved_tap,
        offers,
        shapes,
        limit,
    };
    test.extend(&mut Vec::new(), 0)
}

/// What one activation gives, as far as the cost can tell kinds apart. `None`
/// stands for each kind that only a generic part of the cost takes.
type Yield = Vec<(Option<ManaKind>, i64, bool)>;

/// The abilities that give the same mana to this cost.
struct Shape {
    gives: Yield,
    abilities: Vec<ManaAbilityActivation>,
}

/// What the cost asks of the mana.
struct Asked {
    total: usize,
    /// The mana of the parts that name a color.
    colored: i64,
    kinds: BTreeSet<ManaKind>,
    generic: bool,
    /// Whether each kind of mana pays only for its own kind.
    strict: bool,
}

impl Asked {
    fn of(
        engine: &MagicEngine,
        player: PlayerId,
        subject: InFlightSubject,
        requirements: &[ManaRequirement],
    ) -> Self {
        let mut asked = Self {
            total: 0,
            colored: 0,
            kinds: BTreeSet::new(),
            generic: false,
            strict: engine.mana_spend_permissions_for_subject(player, subject)
                == ManaSpendPermissions::default(),
        };
        for requirement in requirements {
            let amount = requirement_amount(*requirement).get();
            asked.total = asked
                .total
                .saturating_add(usize::try_from(amount).unwrap_or(0));
            match *requirement {
                ManaRequirement::Generic(_) | ManaRequirement::Snow(_) => asked.generic = true,
                ManaRequirement::Colored(color, _) => {
                    asked.colored = asked.colored.saturating_add(amount);
                    asked.kinds.insert(color_kind(color));
                }
                ManaRequirement::Hybrid(first, second, _) => {
                    asked.colored = asked.colored.saturating_add(amount);
                    asked.kinds.extend([color_kind(first), color_kind(second)]);
                }
                ManaRequirement::Colorless(_) => {
                    asked.kinds.insert(ManaKind::Colorless);
                }
            }
        }
        asked
    }

    /// Whether `limit` sacrifices beside the other sources could give enough
    /// mana, and enough colored mana. An upper bound: it counts each other
    /// source as giving its most to any part.
    fn within_reach(
        &self,
        engine: &MagicEngine,
        player: PlayerId,
        subject: InFlightSubject,
        shapes: &[Shape],
        limit: usize,
    ) -> bool {
        let amount = |units: &[ManaUnit]| -> i64 { units.iter().map(|u| u.amount.get()).sum() };
        let mut others = BTreeMap::<ObjectId, i64>::new();
        for offer in engine.payment_mana_candidates(player, subject, false) {
            let given = engine
                .mana_units_for(player, offer)
                .map_or(0, |units| amount(&units));
            let most = others.entry(offer.source).or_default();
            *most = given.max(*most);
        }
        let pool = engine.player(player).map_or(0, |state| amount(&state.mana));
        let others = others.values().sum::<i64>().saturating_add(pool);
        let most = |colored: bool| {
            let one = shapes
                .iter()
                .map(|shape| {
                    shape
                        .gives
                        .iter()
                        .filter(|(kind, ..)| {
                            !colored || kind.is_some_and(|kind| kind != ManaKind::Colorless)
                        })
                        .map(|(_, given, _)| *given)
                        .sum::<i64>()
                })
                .max()
                .unwrap_or(0);
            one.saturating_mul(i64::try_from(limit).unwrap_or(i64::MAX))
                .saturating_add(others)
        };
        i64::try_from(self.total).is_ok_and(|total| total <= most(false))
            && (!self.strict || self.colored <= most(true))
    }
}

/// The shapes of the offered abilities. An ability that the cost cannot use
/// has none.
fn shapes(
    engine: &MagicEngine,
    player: PlayerId,
    offers: &[ManaAbilityActivation],
    asked: &Asked,
) -> Vec<Shape> {
    let mut shapes = Vec::<Shape>::new();
    let mut seen = Vec::<ManaAbilityActivation>::new();
    for offer in offers {
        let ability = ManaAbilityActivation {
            sacrifice: None,
            ..*offer
        };
        if seen.contains(&ability) {
            continue;
        }
        seen.push(ability);
        let Some(units) = engine.mana_units_for(player, *offer) else {
            continue;
        };
        let mut gives = units
            .iter()
            .map(|unit| {
                let told = !asked.strict || asked.kinds.contains(&unit.kind);
                (told.then_some(unit.kind), unit.amount.get(), unit.snow)
            })
            .collect::<Yield>();
        gives.sort_unstable();
        if !asked.generic && gives.iter().all(|(kind, ..)| kind.is_none()) {
            continue;
        }
        let same = shapes.iter_mut().find(|shape| {
            shape.gives == gives
                && repeatable(engine, *offer)
                && shape.abilities.iter().all(|other| {
                    offers
                        .iter()
                        .find(|named| named.source == other.source)
                        .is_some_and(|named| repeatable(engine, *named))
                })
        });
        match same {
            Some(shape) => shape.abilities.push(ability),
            None => shapes.push(Shape {
                gives,
                abilities: vec![ability],
            }),
        }
    }
    shapes
}

struct Test<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    requirements: &'a [ManaRequirement],
    reserved_tap: Option<ObjectId>,
    offers: Vec<ManaAbilityActivation>,
    shapes: Vec<Shape>,
    limit: usize,
}

impl Test<'_> {
    fn extend(&self, selected: &mut Vec<ManaAbilityActivation>, first: usize) -> bool {
        if selected.len() >= self.limit {
            return false;
        }
        (first..self.shapes.len()).any(|index| {
            let abilities = &self.shapes[index].abilities;
            let next = self.offers.iter().copied().find(|offer| {
                abilities.contains(&ManaAbilityActivation {
                    sacrifice: None,
                    ..*offer
                }) && self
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
