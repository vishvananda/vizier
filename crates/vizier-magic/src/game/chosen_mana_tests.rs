//! Productions have a single source and can contain more than one kind.
use super::{additional_mana_units_for, credit_land_controller, resolution_rewards};
use crate::game::test_support::object_in;
use crate::state::{
    CHOSEN_COLOR_DESIGNATION, Color, DesignationOccurrenceId, DesignationState, Duration,
    ManaExpiry, ManaKind, ManaUnit, ObjectReference, RuleTag, RulesSource, Timestamp, TypedValue,
    ZoneKind,
};
use crate::{CardPack, MagicEngine, ManaAbilityActivation, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, ObjectId, PlayerId};

const SUN: &str = "09b895ff-e729-48d1-bfc1-ea5fd7adda6a";
const GAUNTLET: &str = "1182591d-8660-4a2e-8d77-2fc544b02b66";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const DOUBLE: &str = "00000000-0000-4000-8000-000000007731";
const ROCK: &str = "00000000-0000-4000-8000-000000007732";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn board() -> MagicEngine {
    let first = include_str!("../../tests/printed_recipient_roots/caged-sun.jsonl");
    let second = include_str!("../../tests/printed_recipient_roots/gauntlet-of-power.jsonl");
    let land = r#"{"oracle_id":"00000000-0000-4000-8000-000000007731","name":"Test Spring","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {U}{G}."}"#;
    let rock = r#"{"oracle_id":"00000000-0000-4000-8000-000000007732","name":"Test Stone","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {G}."}"#;
    let source = [first, second.lines().next().unwrap(), land, rock].join("\n");
    let pack = CardPack::from_json_lines(&source).unwrap();
    let cards = [SUN, GAUNTLET, FOREST, DOUBLE, ROCK]
        .into_iter()
        .map(|card| (card, A, ZoneKind::Battlefield))
        .chain(
            [A, B]
                .into_iter()
                .flat_map(|owner| std::iter::repeat_n((FOREST, owner, ZoneKind::Library), 5)),
        )
        .map(|(card, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(card).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([94; 16]),
        [94; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    for (index, card) in [(1, SUN), (2, GAUNTLET)] {
        let object = permanent(&game, card);
        game.state
            .objects_mut()
            .get_mut(object)
            .unwrap()
            .designations
            .push(DesignationState {
                id: DesignationOccurrenceId(index),
                kind: CHOSEN_COLOR_DESIGNATION,
                slot: 0,
                value: TypedValue::Color(Color::Green),
                source: RulesSource::Rule(RuleTag(48)),
                created_at: Timestamp(0),
                duration: Duration::Permanent,
            });
    }
    game
}

fn permanent(game: &MagicEngine, card: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, card)
}

fn activation(game: &MagicEngine, card: &str) -> ManaAbilityActivation {
    ManaAbilityActivation {
        source: permanent(game, card),
        ability_ordinal: 0,
        mana_kind: None,
        counters_removed: None,
        sacrifice: None,
    }
}

fn unit(game: &MagicEngine, card: &str, kind: ManaKind, amount: i64) -> ManaUnit {
    ManaUnit {
        kind,
        amount: amount.into(),
        source: ObjectReference::Live(permanent(game, card)),
        produced_by: game.state.next_event,
        restrictions: Vec::new(),
        cast_only: None,
        riders: Vec::new(),
        snow: false,
        expires: ManaExpiry::Step,
    }
}

#[test]
fn multiple_green_units_pay_each_observer_once() {
    let game = board();
    let rewards = |produced: &[ManaUnit]| {
        additional_mana_units_for(
            game.rules_query(),
            A,
            activation(&game, FOREST),
            produced,
            game.state.next_event,
            None,
        )
        .unwrap()
    };
    let produced = [
        unit(&game, FOREST, ManaKind::Blue, 1),
        unit(&game, ROCK, ManaKind::Green, 2),
        unit(&game, FOREST, ManaKind::Green, 3),
        unit(&game, FOREST, ManaKind::Green, 1),
    ];
    assert!(rewards(&produced[..2]).is_empty());
    let added = rewards(&produced);
    assert_eq!(added.len(), 2);
    for source in [SUN, GAUNTLET] {
        assert!(added.contains(&unit(&game, source, ManaKind::Green, 1)));
    }
}

#[test]
fn only_the_addition_observer_sees_a_resolution_or_a_nonbasic_land() {
    let game = board();
    let query = game.rules_query();
    let green = unit(&game, FOREST, ManaKind::Green, 2);
    let bonus = unit(&game, SUN, ManaKind::Green, 1);
    let resolved = resolution_rewards(query, A, &green).unwrap();
    assert_eq!(resolved.as_slice(), std::slice::from_ref(&bonus));
    assert!(resolution_rewards(query, B, &green).unwrap().is_empty());
    let produced = game.checked_mana_units(activation(&game, DOUBLE)).unwrap();
    assert_eq!(produced.len(), 3);
    assert_eq!(produced[2], bonus);
    let stone = game.checked_mana_units(activation(&game, ROCK)).unwrap();
    assert_eq!(stone, [unit(&game, ROCK, ManaKind::Green, 1)]);
}

#[test]
fn borrowed_basic_land_pays_its_controller_and_accepts_no_forged_election() {
    let game = board();
    let query = game.rules_query();
    let tap = activation(&game, FOREST);
    let produced = [unit(&game, FOREST, ManaKind::Green, 1)];
    let gains =
        additional_mana_units_for(query, B, tap, &produced, game.state.next_event, None).unwrap();
    assert!(gains.is_empty());
    let mut mutations = Vec::new();
    credit_land_controller(query, tap, B, A, &produced, &mut mutations).unwrap();
    let [crate::state::MagicEventKind::ManaChanged { player, after, .. }] = mutations.as_slice()
    else {
        panic!("one mandatory reward");
    };
    assert_eq!(*player, A);
    assert_eq!(
        after.as_slice(),
        [unit(&game, GAUNTLET, ManaKind::Green, 1)]
    );
    let artifact = game.pack.id_for_oracle(GAUNTLET).unwrap();
    let reward = game
        .pack
        .abilities(artifact)
        .into_iter()
        .find(|ability| ability.trigger.is_some())
        .unwrap();
    let forged = super::TriggeredManaSelection {
        source: permanent(&game, GAUNTLET),
        ability: reward.id,
        amount: std::num::NonZeroU32::new(1).unwrap(),
        produced_kind: Some(ManaKind::Red),
    };
    assert!(
        !game
            .mana_trigger_elections_valid(A, tap, &[forged])
            .unwrap()
    );
}
