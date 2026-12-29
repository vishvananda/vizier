//! CR 701.68 cost selection and counter placement share the ordinary payment plan.
use super::MagicEngine;
use super::evaluator::RuntimeQueries;
use crate::state::{MagicEventKind, ObjectReference, TargetRef, ZoneKind};
use vizier_content_magic::TargetPredicate;
use vizier_core::{ObjectId, PlayerId};

fn controlled_creature(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    let Some(creature) = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
    else {
        return false;
    };
    engine
        .state
        .objects()
        .get(object)
        .is_some_and(|state| state.location == engine.location(ZoneKind::Battlefield, None))
        && super::query::predicate_matches(
            engine,
            &TargetPredicate::SourceControllerPermanentTypes(vec![creature]),
            player,
            None,
            &TargetRef::Object(object),
        )
}

pub(super) fn matches(
    engine: &MagicEngine,
    player: PlayerId,
    amount: u16,
    object: ObjectId,
) -> bool {
    amount > 0
        && controlled_creature(engine, player, object)
        && super::forbidden_change::can_receive(
            engine.rules_query(),
            object,
            super::source_counter::kind_id(vizier_content_magic::CounterKind::MinusOneMinusOne),
        )
}

pub(super) fn objects(engine: &MagicEngine, player: PlayerId, amount: u16) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| matches(engine, player, amount, *object))
        .collect()
}

/// The greatest toughness among creatures that the player controls, or zero
/// if there are none. Counter placement eligibility does not affect this query.
/// One pass over the battlefield.
pub(super) fn greatest_toughness(engine: &MagicEngine, player: PlayerId) -> i64 {
    let query = engine.rules_query();
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| controlled_creature(engine, player, *object))
        .filter_map(|object| {
            RuntimeQueries::object_toughness(&query, &ObjectReference::Live(object))
        })
        .max()
        .unwrap_or(0)
}

pub(super) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    amount: u16,
    objects: &[ObjectReference],
    mutations: &mut Vec<MagicEventKind>,
) -> Option<()> {
    let [ObjectReference::Live(object)] = objects else {
        return None;
    };
    matches(engine, player, amount, *object).then_some(())?;
    super::source_counter::change(
        engine,
        &objects[0],
        vizier_content_magic::CounterKind::MinusOneMinusOne.runtime_tag(),
        i64::from(amount),
        mutations,
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::test_support::{BEARS, CARDS, MOUNTAIN, object_in};
    use crate::{CardPack, PuzzleCard, PuzzleSetup};
    use vizier_core::MatchId;

    const A: PlayerId = PlayerId(1);
    const B: PlayerId = PlayerId(2);

    fn board(with_own_creature: bool) -> MagicEngine {
        let pack = CardPack::from_json_lines(CARDS).expect("fixture pack");
        let mut cards = vec![
            (BEARS, B, ZoneKind::Battlefield),
            (BEARS, A, ZoneKind::Hand),
            (MOUNTAIN, A, ZoneKind::Battlefield),
        ];
        if with_own_creature {
            cards.push((BEARS, A, ZoneKind::Battlefield));
        }
        let cards = cards
            .into_iter()
            .map(|(oracle, owner, zone)| PuzzleCard {
                definition: pack.id_for_oracle(oracle).expect("fixture card"),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        MagicEngine::new_puzzle(
            MatchId([0xb1; 16]),
            [0xb1; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .expect("fixture game")
    }

    #[test]
    fn greatest_toughness_uses_controlled_battlefield_creatures() {
        let engine = board(false);
        assert_eq!(greatest_toughness(&engine, A), 0);
        assert_eq!(greatest_toughness(&engine, B), 2);
        assert!(objects(&engine, A, 1).is_empty());
        let engine = board(true);
        assert_eq!(greatest_toughness(&engine, A), 2);
        assert_eq!(objects(&engine, A, 1).len(), 1);
    }

    #[test]
    fn payment_plan_accepts_only_one_controlled_creature_and_places_exact_amount() {
        let engine = board(true);
        let payer = objects(&engine, A, 1)[0];
        let foreign = objects(&engine, B, 1)[0];
        let hand = object_in(&engine, Some(A), ZoneKind::Hand, BEARS);
        let land = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
        for invalid in [foreign, hand, land] {
            let mut events = Vec::new();
            assert!(
                plan(
                    &engine,
                    A,
                    3,
                    &[ObjectReference::Live(invalid)],
                    &mut events
                )
                .is_none()
            );
            assert!(events.is_empty());
        }
        for selected in [
            vec![],
            vec![ObjectReference::Live(payer), ObjectReference::Live(payer)],
        ] {
            let mut events = Vec::new();
            assert!(plan(&engine, A, 3, &selected, &mut events).is_none());
            assert!(events.is_empty());
        }
        let mut events = Vec::new();
        assert_eq!(
            plan(&engine, A, 3, &[ObjectReference::Live(payer)], &mut events),
            Some(())
        );
        assert!(
            matches!(events.as_slice(), [MagicEventKind::ObjectCounterChanged {
            object, kind, before, after, ..
        }] if *object == payer
            && *kind == super::super::source_counter::kind_id(vizier_content_magic::CounterKind::MinusOneMinusOne)
            && before.get() == 0 && after.get() == 3)
        );
    }
}
