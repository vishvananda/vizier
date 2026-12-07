//! What an evaluator sees of a creature is what it keeps past this turn.
use super::*;

const GROWTH: &str = "5748ebf1-24e3-499d-ab7c-c2cebd462a24";

/// Player one at priority with a Forest and Grizzly Bears on the
/// battlefield and Giant Growth in hand.
fn growth_engine() -> MagicEngine {
    let pack = crate::game::test_support::supported_playtest_pack();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let growth = pack.id_for_oracle(GROWTH).unwrap();
    let deck = vec![
        growth, forest, forest, bears, forest, bears, forest, forest, bears,
    ];
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([21; 16]),
        [6; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        3,
    )
    .unwrap();
    // Wherever the deal put them: one Forest and the Bears onto the
    // battlefield, Giant Growth into hand.
    let find = |live: &MagicEngine, definition| {
        [ZoneKind::Hand, ZoneKind::Library]
            .into_iter()
            .flat_map(|zone| {
                live.objects_in(live.location(zone, Some(PlayerId(1))))
                    .iter()
                    .copied()
            })
            .find(|object| live.card_definition(*object) == Some(definition))
            .unwrap_or_else(|| panic!("{definition:?} in hand or library"))
    };
    let forest = find(&live, forest);
    move_card(&mut live, forest, ZoneKind::Battlefield);
    let bears = find(&live, bears);
    move_card(&mut live, bears, ZoneKind::Battlefield);
    let growth = find(&live, growth);
    move_card(&mut live, growth, ZoneKind::Hand);
    live
}

/// The current power of every creature on the battlefield.
fn powers(world: &HypotheticalPosition) -> Vec<i64> {
    let query = world.engine.rules_query();
    query
        .objects_in(query.location(ZoneKind::Battlefield, None))
        .iter()
        .filter_map(|object| world.engine.current_characteristics(*object).ok())
        .filter_map(|current| current.power.map(vizier_core::CheckedI64::get))
        .collect()
}

/// The world after the first legal action `pick` accepts, with that action.
fn take(
    world: &HypotheticalPosition,
    pick: impl Fn(&SimulationActionKind) -> bool,
) -> Option<(HypotheticalPosition, SimulationAction)> {
    let action = world
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| pick(&action.kind))?;
    Some((apply(world, &action), action))
}

#[test]
fn a_pump_that_ends_with_the_turn_is_not_a_bigger_creature() {
    use crate::bot_search::SearchPosition;
    let mut world = HypotheticalPosition::new(growth_engine(), 0, BTreeMap::new());
    assert_eq!(powers(&world), vec![2]);
    let (cast, action) = take(&world, |kind| matches!(kind, SimulationActionKind::Cast(_)))
        .expect("Giant Growth is castable");
    world = cast;
    let mut taken = vec![action];
    for _ in 0..12 {
        if world.engine.in_flight.is_none() && world.stack_size() == 0 {
            break;
        }
        // Targets and payment first, then priority until the spell resolves.
        let (next, action) = take(&world, |kind| {
            matches!(
                kind,
                SimulationActionKind::ChooseTarget(_)
                    | SimulationActionKind::PaySource { .. }
                    | SimulationActionKind::CommitPayment
            )
        })
        .or_else(|| take(&world, |kind| *kind == SimulationActionKind::Pass))
        .unwrap_or_else(|| panic!("no continuation from {:?}", world.observe(world.actor())));
        world = next;
        taken.push(action);
    }
    assert_eq!(world.stack_size(), 0);
    assert_eq!(
        powers(&world),
        vec![5],
        "Giant Growth resolved on the Bears after {taken:?}"
    );
    // The rules see a 5/5 until the turn ends; the evaluator sees what the
    // Bears keep, since a pump has done all it will by a quiet horizon.
    let observation = SearchPosition::observe(&world, PlayerId(1));
    let creatures = observation
        .permanents
        .iter()
        .filter_map(|permanent| match &permanent.kind {
            EvaluationPermanentKind::Creature(creature) => {
                Some((creature.power, creature.toughness))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(creatures, vec![(2, 2)]);
}
