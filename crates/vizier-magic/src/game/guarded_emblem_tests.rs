//! Player rules supplied by conditional command-zone abilities.

use super::test_support::{Driver, move_to_zone, object_in, settled_permanent};
use super::{
    MagicEngine, MagicOutcome, damage_life_loss, legend_rule, loss, state_based, trigger_life,
    zone_move,
};
use crate::CardPack;
use crate::state::{
    DamageEvent, DamageExceptions, DamageRecipient, DamageSourceAssignment, EndReason,
    LOYALTY_COUNTER, MagicEventKind, ObjectReference, ObjectRole, RuleTag, RulesSource, TargetRef,
    ZoneChangeContext, ZoneKind, propose_zone_changes,
};
use vizier_core::{MatchId, PlayerId};

const CARDS: &str = include_str!("../../tests/printed_recipient_roots/guarded_emblems.jsonl");
const SERRA: &str = "8b0e2382-dd91-42e6-aba3-5e8a15418a49";
const GIDEON: &str = "a9bbaad7-c016-4908-a6a7-2c26112a6bf6";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn two_emblems(creator: &str, permanent: &str) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let template = pack
        .abilities(pack.id_for_oracle(creator).unwrap())
        .into_iter()
        .find_map(|ability| ability.emblem_definition)
        .unwrap();
    let card = pack.id_for_oracle(permanent).unwrap();
    let decks = [(A, vec![card; 3]), (B, vec![card; 3])];
    MagicEngine::new_with_opening_hands(MatchId([86; 16]), [86; 32], pack, decks, 2)
        .unwrap()
        .with_initial_emblems(&[(A, template), (A, template)])
        .unwrap()
}

#[test]
fn guarded_emblem_rules_require_a_controller_only_program() {
    use vizier_rules::{Operation, Register, ValueType};
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let catalog = pack.catalog();
    for (creator, count) in [(SERRA, 1), (GIDEON, 2)] {
        let template = pack
            .abilities(pack.id_for_oracle(creator).unwrap())
            .into_iter()
            .find_map(|ability| ability.emblem_definition)
            .unwrap();
        let face = vizier_content_magic::emblem_ability_face(catalog, template).unwrap();
        assert_eq!(face.abilities.len(), count);
        for id in &face.abilities {
            let ability = catalog.ability(*id).unwrap();
            let guard = catalog
                .program(ability.programs.condition.unwrap())
                .unwrap();
            let rule = catalog.program(ability.programs.continuous[0]).unwrap();
            assert!(vizier_content_magic::guarded_emblem_rule_supported(
                guard, rule
            ));

            // An otherwise valid static guard requiring a source object
            // cannot be installed on the command-zone marker.
            let mut source_guard = guard.clone();
            source_guard.parameters = vec![
                Register::new(0, ValueType::Object),
                Register::new(1, ValueType::Player),
            ];
            source_guard.operations = vec![Operation::Return];
            assert!(vizier_content_magic::guards_static_ability(&source_guard));
            assert!(!vizier_content_magic::guarded_emblem_rule_supported(
                &source_guard,
                rule
            ));
        }
    }
}

#[test]
fn life_floor_changes_the_damage_result_but_never_direct_loss() {
    let mut game = two_emblems(SERRA, BEAR);
    let enemy = object_in(&game, Some(B), ZoneKind::Hand, BEAR);
    let role = settled_permanent(&game, B);
    move_to_zone(&mut game, enemy, ZoneKind::Battlefield, None, role, 1);
    let source = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    let recipient = DamageRecipient::Player {
        game: game.state.active_game_id(),
        player: A,
        amount: 25_i64.into(),
    };
    let mut damage = DamageEvent {
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![recipient],
            exceptions: DamageExceptions::default(),
        }],
        results: Vec::new(),
        prevention: Vec::new(),
    };
    damage_life_loss::record(game.rules_query(), &mut damage, &[]).unwrap();
    assert!(
        damage.results.is_empty(),
        "only an opponent controls a creature"
    );

    let ours = object_in(&game, Some(A), ZoneKind::Hand, BEAR);
    let role = settled_permanent(&game, A);
    move_to_zone(&mut game, ours, ZoneKind::Battlefield, None, role, 2);
    damage_life_loss::record(game.rules_query(), &mut damage, &[]).unwrap();
    assert!(damage.prevention.is_empty());
    assert_eq!(damage.assignments[0].recipients, [recipient]);
    assert_eq!(damage.results.len(), 1);
    assert_eq!(damage.results[0].amount.get(), 19);
    assert!(matches!(
        trigger_life::change(game.rules_query(), A, -25).unwrap(),
        Some(MagicEventKind::LifeChanged { after, .. }) if after.get() == -5
    ));
    assert!(loss::allowed(game.rules_query(), A, EndReason::LifeTotal).unwrap());
}

// Raw fixture moves omit starting loyalty. Plan the whole arrival together
// so the legend choice sees both permanents with their entry counters.
fn enter_walkers(game: &mut MagicEngine, player: PlayerId, count: usize, command: u64) {
    let battlefield = game.location(ZoneKind::Battlefield, None);
    let hand = game.objects_in(game.location(ZoneKind::Hand, Some(player)));
    let requests = hand[..count]
        .iter()
        .map(|&card| {
            zone_move::plan(
                game.rules_query(),
                &TargetRef::Object(card),
                battlefield,
                player,
            )
            .unwrap()
            .expect("legal battlefield entry")
        })
        .collect::<Vec<_>>();
    let batch = propose_zone_changes(
        &game.state,
        &ZoneChangeContext {
            catalog: game.pack.catalog(),
            characteristic_rules: &game.characteristic_rules,
        },
        &requests,
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.next_command = command;
    let outcome = game.commit(
        driver.meta(game, player),
        RulesSource::Rule(RuleTag(999)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

#[test]
fn multiple_emblems_follow_the_last_matching_planeswalker() {
    let mut game = two_emblems(GIDEON, GIDEON);
    let win = EndReason::Rule(RuleTag(104_002));
    let check = |game: &MagicEngine, controllers: &[PlayerId]| {
        let emblems = game.objects_in(game.location(ZoneKind::Command, None));
        assert_eq!(emblems.len(), 2);
        assert!(emblems.iter().all(|&id| game.controller(id) == Some(A)));
        let battlefield = game.objects_in(game.location(ZoneKind::Battlefield, None));
        assert_eq!(battlefield.len(), controllers.len());
        for (&walker, &controller) in battlefield.iter().zip(controllers) {
            assert_eq!(
                game.card_definition(walker),
                game.pack.id_for_oracle(GIDEON)
            );
            assert_eq!(game.controller(walker), Some(controller));
            let object = game.rules_query().object(walker).unwrap();
            assert!(object.counters[&LOYALTY_COUNTER].get() > 0);
        }
        let protected = controllers.contains(&A);
        for reason in [EndReason::LifeTotal, EndReason::EmptyLibrary, win] {
            assert_eq!(
                loss::allowed(game.rules_query(), A, reason).unwrap(),
                !protected
            );
            assert!(loss::allowed(game.rules_query(), B, reason).unwrap());
        }
        assert!(loss::allowed(game.rules_query(), A, EndReason::Concession).unwrap());
        assert_eq!(
            state_based::directed_win(game, B, win).unwrap().is_empty(),
            protected
        );
        assert!(!state_based::directed_win(game, A, win).unwrap().is_empty());
    };
    check(&game, &[]);
    enter_walkers(&mut game, A, 2, 1);
    check(&game, &[A, A]);

    // A fixture commit has no submitted command to resume. Finish the pending
    // legend choice through the same owner that handles an object answer.
    let choice = game
        .pending_object_choice_decision()
        .expect("legend choice");
    assert_eq!(choice.player, A);
    assert_eq!(choice.candidates.len(), 2);
    let survivor = choice.candidates[0];
    let mut continued = game.in_flight.take().unwrap();
    let meta = Driver::new().meta(&game, A);
    let outcome = legend_rule::finish(&mut game, meta, survivor, &[], &mut continued);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    check(&game, &[A]);
    assert_eq!(
        object_in(&game, None, ZoneKind::Battlefield, GIDEON),
        survivor
    );

    move_to_zone(
        &mut game,
        survivor,
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        3,
    );
    check(&game, &[]);
    enter_walkers(&mut game, B, 1, 4);
    check(&game, &[B]);
}
