//! Magic eligibility and mutation hooks for the shared exact counter-cost planner.
use super::super::source_counter;
use super::{
    AdditionalCostDefinition, MagicEngine, MagicEventKind, ObjectReference, PlayerId, StackChoices,
    ZoneKind,
};
use crate::state::TargetRef;
use vizier_content_magic::{CounterKind, TargetPredicate};
use vizier_core::ObjectId;
use vizier_engine::counter_cost::{CounterCostRules, plan};

struct Rules<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    cost: &'a AdditionalCostDefinition,
    prior: &'a [MagicEventKind],
}

impl CounterCostRules for Rules<'_> {
    type Choice = ObjectReference;
    type Object = ObjectId;

    fn available(&self, choice: &ObjectReference) -> Option<(ObjectId, u64)> {
        let ObjectReference::Live(object) = choice else {
            return None;
        };
        let (predicate, counter) = removal(self.cost)?;
        let target = TargetRef::Object(*object);
        let state = self.engine.state.objects().get(*object)?;
        // A predicate of several kinds states the zone and the player of
        // each kind. The others take permanents that the payer controls.
        let permanent = !matches!(predicate, TargetPredicate::KindsMatching { .. });
        if permanent
            && (state.location != self.engine.location(ZoneKind::Battlefield, None)
                || self.engine.controller(*object) != Some(self.player))
            || !super::super::query::predicate_matches(
                self.engine,
                predicate,
                self.player,
                None,
                &target,
            )
            || self.engine.selected_mana_activation_disposes(*object)
        {
            return None;
        }
        let current = source_counter::target_count(
            self.engine.rules_query(),
            &target,
            counter.runtime_tag(),
        )?;
        let kind = source_counter::kind_id(counter);
        if !super::super::forbidden_change::can_remove(self.engine.rules_query(), *object, kind) {
            return None;
        }
        let current = self
            .prior
            .iter()
            .rev()
            .find_map(|event| match event {
                MagicEventKind::ObjectCounterChanged {
                    object: changed,
                    kind: changed_kind,
                    after,
                    ..
                } if changed == object && *changed_kind == kind => Some(after.get()),
                _ => None,
            })
            .unwrap_or(current);
        Some((*object, u64::try_from(current).ok()?))
    }
}

/// The permanents and the counter kind of a chosen-permanent removal.
fn removal(cost: &AdditionalCostDefinition) -> Option<(&TargetPredicate, CounterKind)> {
    match cost {
        AdditionalCostDefinition::RemoveCounters {
            predicate, counter, ..
        }
        | AdditionalCostDefinition::RemoveCountersExact {
            predicate, counter, ..
        } => Some((predicate, *counter)),
        AdditionalCostDefinition::Flash(_)
        | AdditionalCostDefinition::Waterbend(_)
        | AdditionalCostDefinition::Behold { .. }
        | AdditionalCostDefinition::CraftMaterials(_)
        | AdditionalCostDefinition::ReturnUnblockedAttacker
        | AdditionalCostDefinition::ForecastReveal { .. }
        | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker
        | AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
        | AdditionalCostDefinition::SacrificeAttachedCreature
        | AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken
        | AdditionalCostDefinition::SacrificePermanent(_)
        | AdditionalCostDefinition::SacrificePermanentOrPay { .. }
        | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
        | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
        | AdditionalCostDefinition::ExilePermanent(_)
        | AdditionalCostDefinition::ExileCardFromHand { .. }
        | AdditionalCostDefinition::RevealCardsFromHand { .. }
        | AdditionalCostDefinition::SacrificeGrantingObject
        | AdditionalCostDefinition::UnattachGrantingObject
        | AdditionalCostDefinition::TapGrantingObject
        | AdditionalCostDefinition::ExileGrantingObject
        | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
        | AdditionalCostDefinition::SacrificePermanents { .. }
        | AdditionalCostDefinition::SacrificeAnyNumber(_)
        | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
        | AdditionalCostDefinition::SacrificeTokenSubtype(_)
        | AdditionalCostDefinition::TapAttachedPermanent
        | AdditionalCostDefinition::PutSourceCounters { .. }
        // The payment names these counters and their kinds (`any_counters`).
        | AdditionalCostDefinition::RemoveAnyCounters { .. }
        | AdditionalCostDefinition::RemoveSourceCounters { .. }
        | AdditionalCostDefinition::Blight(_)
        | AdditionalCostDefinition::ExertSource
        | AdditionalCostDefinition::CollectEvidence(_)
        | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
        | AdditionalCostDefinition::BlightX
        | AdditionalCostDefinition::DiscardXCards(_)
        | AdditionalCostDefinition::Counted { .. }
        | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
        | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
        | AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard
        | AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. }
        | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
        | AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(_)
        | AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. }
        | AdditionalCostDefinition::GraveyardCardsToLibraryBottom { .. }
        | AdditionalCostDefinition::TapPermanent(_)
        | AdditionalCostDefinition::TapPermanentCount { .. }
        | AdditionalCostDefinition::UntapPermanentCount { .. }
        | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
        | AdditionalCostDefinition::DiscardChosenCard
        | AdditionalCostDefinition::PutHandCardOnLibraryTop
        | AdditionalCostDefinition::DiscardPermanentsOfType { .. }
        | AdditionalCostDefinition::DiscardMatching { .. }
        | AdditionalCostDefinition::Alternatives { .. }
        | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
        | AdditionalCostDefinition::DiscardRandomCards(_)
        | AdditionalCostDefinition::DiscardCard { .. }
        | AdditionalCostDefinition::GainLife { .. }
        | AdditionalCostDefinition::EachOtherPlayerGainsLife(_)
        | AdditionalCostDefinition::DiscardHand
        | AdditionalCostDefinition::MoveLibraryTop { .. }
        | AdditionalCostDefinition::PayPlayerCounters { .. }
        | AdditionalCostDefinition::PayLife(_) => None,
    }
}

pub(super) fn objects(
    engine: &MagicEngine,
    player: PlayerId,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
) -> Vec<ObjectId> {
    let rules = Rules {
        engine,
        player,
        cost,
        prior: &[],
    };
    vizier_engine::counter_cost::candidates(
        &rules,
        &choices_of(engine, cost),
        &choices.ordered_objects,
    )
}

pub(super) fn maximum(
    engine: &MagicEngine,
    player: PlayerId,
    cost: &AdditionalCostDefinition,
) -> Option<i64> {
    let rules = Rules {
        engine,
        player,
        cost,
        prior: &[],
    };
    vizier_engine::counter_cost::capacity(&rules, &choices_of(engine, cost), i64::MAX)
}

pub(super) fn has_capacity(
    engine: &MagicEngine,
    player: PlayerId,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
) -> bool {
    let AdditionalCostDefinition::RemoveCounters { minimum, .. } = cost else {
        return false;
    };
    let Some(count) = choices
        .variables
        .get(&crate::state::VariableId(0))
        .map(|count| count.get())
    else {
        return false;
    };
    if count < i64::from(*minimum)
        || maximum(engine, player, cost).is_none_or(|maximum| count > maximum)
    {
        return false;
    }
    let Ok(count) = usize::try_from(count) else {
        return false;
    };
    let selected = &choices.ordered_objects[..choices.ordered_objects.len().min(count)];
    plan(
        &Rules {
            engine,
            player,
            cost,
            prior: &[],
        },
        selected,
        0,
        count,
    )
    .is_some()
}

pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
) -> bool {
    // An exact removal takes its printed number. A variable one takes at
    // least its minimum, and the announced number bounded its choices.
    let (minimum, maximum) = match cost {
        AdditionalCostDefinition::RemoveCounters { minimum, .. } => (*minimum, usize::MAX),
        AdditionalCostDefinition::RemoveCountersExact { count, .. } => {
            (*count, usize::from(*count))
        }
        _ => return false,
    };
    plan(
        &Rules {
            engine,
            player,
            cost,
            prior: &[],
        },
        &choices.ordered_objects,
        minimum,
        maximum,
    )
    .is_some()
}

pub(super) fn append(
    engine: &MagicEngine,
    player: PlayerId,
    cost: &AdditionalCostDefinition,
    objects: &[ObjectReference],
    prior: &[MagicEventKind],
    mutations: &mut Vec<MagicEventKind>,
) -> Option<()> {
    let (_, counter) = removal(cost)?;
    let grouped = plan(
        &Rules {
            engine,
            player,
            cost,
            prior,
        },
        objects,
        0,
        usize::MAX,
    )?;
    let mut pending = prior.to_vec();
    let start = pending.len();
    for (object, amount) in grouped {
        source_counter::change(
            engine,
            &ObjectReference::Live(object),
            counter.runtime_tag(),
            -i64::try_from(amount).ok()?,
            &mut pending,
        )
        .ok()?;
    }
    mutations.extend(pending.into_iter().skip(start));
    Some(())
}

/// The permanents, and for a predicate of several kinds the exiled cards.
fn choices_of(engine: &MagicEngine, cost: &AdditionalCostDefinition) -> Vec<ObjectReference> {
    let mut zones = vec![engine.location(ZoneKind::Battlefield, None)];
    if matches!(
        removal(cost),
        Some((TargetPredicate::KindsMatching { .. }, _))
    ) {
        let query = engine.rules_query();
        match query.optional_location(ZoneKind::Exile, None) {
            Some(shared) => zones.push(shared),
            None => zones.extend(
                engine
                    .players()
                    .into_iter()
                    .filter_map(|player| query.optional_location(ZoneKind::Exile, Some(player))),
            ),
        }
    }
    zones
        .into_iter()
        .flat_map(|zone| engine.objects_in(zone).iter().copied())
        .map(ObjectReference::Live)
        .collect()
}
