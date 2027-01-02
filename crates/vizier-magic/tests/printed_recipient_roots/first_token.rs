//! Shared actions on printed token-creation and attachment cards.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    ReplacementChoiceKind, SimulationError, Target, ViewerProjection,
};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(crate) const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
pub(crate) const AXE: &str = "452e3f5f-ce17-4682-966b-5cc100210aee";
pub(crate) const CROWN: &str = "353db389-b829-4e66-85d5-6018bc87c3e0";
pub(crate) const AURA: &str = "df702b0c-e011-497f-ae29-9876efac4a4c";
pub(crate) const PROCESSION: &str = "7246d45b-2185-4cdd-981b-5419b7d52bce";
const ALARM: &str = "5b2364d7-a811-4595-a1b4-224c70555ffa";
pub(crate) const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

pub(crate) fn game(source: &str, rule: &str, doubled: bool) -> MagicEngine {
    with_change(source, rule, doubled.then_some(PROCESSION))
}

pub(crate) fn with_change(source: &str, rule: &str, change: Option<&str>) -> MagicEngine {
    with_spell(source, rule, change, None)
}

pub(crate) fn with_spell(
    source: &str,
    rule: &str,
    change: Option<&str>,
    spell: Option<&str>,
) -> MagicEngine {
    let pack = wire_pack(source);
    let mut cards = Vec::new();
    let mut add = |oracle: &str, owner, zone| {
        cards.push(PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: oracle == BEAR && zone == ZoneKind::Battlefield,
            plus_one_counters: u32::from(oracle == BEAR && zone == ZoneKind::Battlefield),
            attached_to: None,
        });
    };
    add(
        rule,
        A,
        if rule == CROWN {
            ZoneKind::Battlefield
        } else {
            ZoneKind::Hand
        },
    );
    add(BEAR, A, ZoneKind::Battlefield);
    add(CRAB, A, ZoneKind::Battlefield);
    add(AXE, A, ZoneKind::Battlefield);
    add(ISLAND, A, ZoneKind::Battlefield);
    if let Some(spell) = spell {
        add(spell, A, ZoneKind::Hand);
    }
    if let Some(change) = change {
        add(change, A, ZoneKind::Battlefield);
    }
    for player in [A, B] {
        for _ in 0..3 {
            add(ALARM, player, ZoneKind::Hand);
            add(BEAR, player, ZoneKind::Library);
        }
        for _ in 0..9 {
            add(PLAINS, player, ZoneKind::Battlefield);
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn paid(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let command = game.pending_command_id().unwrap();
        let result = issued_payment(game, &payment, ClientCommandId(command.0));
        assert!(matches!(result, MagicOutcome::Committed(_)));
        *id = command.0 + 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

pub(crate) fn attach(game: &mut MagicEngine, id: &mut u64, rule: &str, host: &str) {
    let command = if rule == CROWN {
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object_in(game, None, ZoneKind::Battlefield, rule),
                ability_ordinal: 1,
            },
        }
    } else {
        MagicCommand::CastSpell {
            object: object_in(game, Some(A), ZoneKind::Hand, rule),
        }
    };
    let MagicOutcome::Suspended(targets) = issued(game, id, A, &command) else {
        panic!("expected a host decision");
    };
    let illegal = object_in(game, None, ZoneKind::Battlefield, PLAINS);
    assert!(targets.choose_single(Target::Object(illegal)).is_none());
    let target = object_in(game, None, ZoneKind::Battlefield, host);
    let choose = targets.choose_single(Target::Object(target)).unwrap();
    let outcome = issued(game, id, A, &choose);
    paid(game, id, outcome);
    crate::knight::resolve(game, id);
}

/// Cast the printed two-token instant, stopping at a replacement or commit.
pub(crate) fn create(game: &mut MagicEngine, id: &mut u64, player: PlayerId) -> MagicOutcome {
    cast_and_pass(game, id, player, ALARM)
}

pub(crate) fn cast_and_pass(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    spell: &str,
) -> MagicOutcome {
    let object = object_in(game, Some(player), ZoneKind::Hand, spell);
    let outcome = issued(game, id, player, &MagicCommand::CastSpell { object });
    paid(game, id, outcome);
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    pass(game, id)
}

/// Names and unmodified power of the resulting tokens. The host starts
/// tapped with a counter. Neither is part of the copied characteristics.
pub(crate) fn tokens(game: &MagicEngine, controller: PlayerId, host: Option<&str>, count: usize) {
    let expected = host.map(|card| {
        let object = object_in(game, None, ZoneKind::Battlefield, card);
        game.current_characteristics(object).unwrap().name
    });
    let mut found = 0;
    for (id, object) in game.state().active_flow_context().unwrap().objects() {
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if !object.is_token() || permanent.base_controller != controller {
            continue;
        }
        let values = game.current_characteristics(id).unwrap();
        assert!(!permanent.tapped);
        assert!(object.counters.is_empty());
        let copy = object.representation.card_like().unwrap().copy.as_deref();
        if let Some(name) = expected {
            assert_eq!(values.name, name);
            assert!(copy.is_some());
            if host == Some(BEAR) {
                assert_eq!(values.power.unwrap().get(), 2);
                assert_eq!(values.toughness.unwrap().get(), 2);
            }
        } else {
            assert!(copy.is_none());
            assert_eq!(values.power.unwrap().get(), 1);
            assert_eq!(values.toughness.unwrap().get(), 1);
        }
        found += 1;
    }
    assert_eq!(found, count);
}

pub(crate) fn answer(game: &mut MagicEngine, selected: Option<&str>) -> MagicOutcome {
    let decision = game.pending_replacement_decision().unwrap();
    assert_eq!((decision.authority, decision.player), (A, A));
    let option = selected.map_or(0, |card| {
        let source = object_in(game, None, ZoneKind::Battlefield, card);
        decision
            .options
            .iter()
            .find(|option| option.source == Some(source))
            .unwrap()
            .id
    });
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, A, &decision.choose(option).unwrap())
}

pub(crate) fn branches(source: &str, rule: &str, host: &str) {
    let mut game = game(source, rule, false);
    let mut id = 100;
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    attach(&mut game, &mut id, rule, host);
    for viewer in [A, B] {
        let mut before = root(&game, viewer).unwrap();
        assert!(matches!(
            create(&mut before, &mut 200, A),
            MagicOutcome::SuspendedReplacement(_)
        ));
    }
    let MagicOutcome::SuspendedReplacement(choice) = create(&mut game, &mut id, A) else {
        panic!("first creation must wait");
    };
    assert_eq!(choice.options.len(), 1);
    assert_eq!(
        choice.options[0].kind,
        ReplacementChoiceKind::CopyAttachedTokens
    );
    assert!(choice.choose(2).is_none());
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &choice.choose(1).unwrap()
        )
        .is_err()
    );
    match root_with_graph(&game, B, |graph| {
        assert!(graph.pending_life_gain_replacement.is_none());
    }) {
        Err(SimulationError::IncompleteKnowledge) => {}
        Ok(observer) => assert!(observer.pending_replacement_decision().is_none()),
        Err(error) => panic!("observer: {error:?}"),
    }
    for corrupt in 0..5 {
        let result = root_with_graph(&game, A, |graph| {
            let pending = graph.pending_life_gain_replacement.as_mut().unwrap();
            match corrupt {
                0 => pending.token_copies.clear(),
                1 => pending.decision_player = B,
                2 => pending.occurrence += 1,
                3 => pending.command_player = A,
                _ => pending.declines.push(0),
            }
        });
        assert!(result.is_err());
    }
    for selected in [Some(rule), None] {
        let mut rebuilt = root(&game, A).unwrap();
        let mut native = game.clone();
        for engine in [&mut rebuilt, &mut native] {
            assert!(matches!(
                answer(engine, selected),
                MagicOutcome::Committed(_)
            ));
            let copied = selected.map(|_| host);
            tokens(engine, A, copied, 2);
            for viewer in [A, B] {
                let mut after = root(engine, viewer).unwrap();
                tokens(&after, A, copied, 2);
                assert!(matches!(
                    create(&mut after, &mut 300, A),
                    MagicOutcome::Committed(_)
                ));
                assert!(after.pending_replacement_decision().is_none());
            }
        }
    }
}
