//! A stated face-down profile is public, the underlying card is private.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::common::{issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{CardSubstrate, PhaseKind, RuleTag, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SemanticRowRepresentation, SimulationError, Target, TargetSelection,
};

const SOURCE: &str = include_str!("face_down_creature.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CONVERSION: &str = "33761c1a-9848-45bf-b934-123cebab566b";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const JUMP: &str = "f7518456-45ed-41d4-bd3c-5aacea28eb35";
const COUNTERPART: &str = "9e2adca5-f39c-4a09-bcce-8238ebac2c4a";
const SHIFT: &str = "70dc830e-d05b-4fc7-88dd-879e140b3fbf";

fn fixture(owner: PlayerId, counters: u32) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (THOPTER, owner, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (CONVERSION, A, ZoneKind::Hand),
        (SHOCK, A, ZoneKind::Hand),
        (JUMP, A, ZoneKind::Hand),
        (COUNTERPART, A, ZoneKind::Hand),
        (SHIFT, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 5));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((THOPTER, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: if oracle == THOPTER && zone == ZoneKind::Battlefield {
                counters
            } else {
                0
            },
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([76; 16]),
        [76; 32],
        pack,
        &PuzzleSetup {
            cards,
            life: [20, 20],
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn thopter(game: &MagicEngine) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, THOPTER)
}

fn flying(game: &MagicEngine, object: ObjectId) -> bool {
    let keywords = &game.card_pack().catalog().registries.keywords;
    game.current_characteristics(object)
        .unwrap()
        .keywords
        .contains(&keywords.id_for("Flying").unwrap())
}

fn check_profile(game: &MagicEngine, object: ObjectId, power: i64) {
    let current = game.current_characteristics(object).unwrap();
    let registries = &game.card_pack().catalog().registries;
    assert_eq!(current.colors.bits(), 0);
    assert!(current.type_line.supertypes.is_empty());
    assert_eq!(current.type_line.card_types.len(), 2);
    for name in ["Artifact", "Creature"] {
        let id = registries.card_types.id_for(name).unwrap();
        assert!(current.type_line.card_types.contains(&id));
    }
    assert_eq!(current.type_line.subtypes.len(), 1);
    let cyberman = registries.subtypes.id_for("Cyberman").unwrap();
    assert!(current.type_line.subtypes.contains(&cyberman));
    assert_eq!(current.power.unwrap().get(), power);
    assert_eq!(current.toughness.unwrap().get(), power);
    assert_eq!(current.base_power_toughness(), (2, 2));
    assert!(current.abilities.is_empty());
    assert!(current.keywords.is_empty());
}

fn announce(game: &mut MagicEngine, id: &mut u64, spell: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, spell);
    assert!(matches!(
        issued(game, id, A, &MagicCommand::CastSpell { object }),
        MagicOutcome::Suspended(_)
    ));
}

fn target(game: &mut MagicEngine, id: &mut u64) {
    let decision = game.pending_target_decision().unwrap();
    let command = decision
        .choose_single(Target::Object(thopter(game)))
        .unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &command);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
}

fn pay(game: &mut MagicEngine, id: &mut u64) {
    let pending = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    assert_eq!(pending.player, A);
    assert!(matches!(
        issued_payment(game, &pending, command),
        MagicOutcome::Committed(_)
    ));
    *id = command.0 + 1;
}

fn cast(game: &mut MagicEngine, id: &mut u64, spell: &str) {
    announce(game, id, spell);
    target(game, id);
    pay(game, id);
    resolve(game, id);
}

fn observer_has_no_authority(game: &MagicEngine) {
    match root(game, B) {
        Ok(observer) => {
            if let Some(choice) = observer.pending_target_decision() {
                assert_ne!(choice.authority, B);
            }
            if let Some(payment) = observer.pending_payment() {
                assert_ne!(payment.player, B);
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer wait: {error:?}"),
    }
}

#[test]
fn profile_survives_issued_choices_payments_and_resolving_roots() {
    let (mut game, mut id) = fixture(B, 0);
    for viewer in [A, B] {
        let mut initial = root(&game, viewer).unwrap();
        let mut next = 1;
        assert!(flying(&initial, thopter(&initial)));
        announce(&mut initial, &mut next, CONVERSION);
    }

    let original = thopter(&game);
    announce(&mut game, &mut id, CONVERSION);
    observer_has_no_authority(&game);
    let mut choosing = root(&game, A).unwrap();
    let mut next = choosing.pending_command_id().unwrap().0;
    let pending = choosing.pending_target_decision().unwrap();
    let island = object_in(&choosing, None, ZoneKind::Battlefield, ISLAND);
    assert!(pending.choose_single(Target::Object(island)).is_none());
    let forged = MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups: vec![TargetSelection {
            group_id: pending.groups[0].id,
            targets: vec![Target::Object(island)],
            divisions: Vec::new(),
        }],
    };
    let mut rejected = choosing.clone();
    let before = rejected.state().clone();
    assert!(matches!(
        submit(&mut rejected, &mut next, A, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    assert_eq!(rejected.state(), &before);
    target(&mut choosing, &mut next);
    pay(&mut choosing, &mut next);
    resolve(&mut choosing, &mut next);
    check_profile(&choosing, thopter(&choosing), 2);

    target(&mut game, &mut id);
    observer_has_no_authority(&game);
    let mut paying = root(&game, A).unwrap();
    let mut next = paying.pending_command_id().unwrap().0;
    pay(&mut paying, &mut next);
    resolve(&mut paying, &mut next);
    check_profile(&paying, thopter(&paying), 2);
    pay(&mut game, &mut id);
    for viewer in [A, B] {
        let mut stack = root(&game, viewer).unwrap();
        let target = thopter(&stack);
        let mut next = 1;
        resolve(&mut stack, &mut next);
        check_profile(&stack, target, 2);
    }
    resolve(&mut game, &mut id);
    assert_eq!(original, thopter(&game));
    check_profile(&game, original, 2);
    check_after_turn(&game);
}

fn check_after_turn(game: &MagicEngine) {
    let definition = game.card_pack().id_for_oracle(THOPTER).unwrap();
    let invalid = root_with_graph(game, A, |graph| {
        for row in &mut graph.battlefield {
            match &mut row.representation {
                SemanticRowRepresentation::Known(_) => {}
                SemanticRowRepresentation::OpaqueFaceDown(profile) => profile.rule = RuleTag(9999),
            }
        }
    });
    assert!(matches!(invalid, Err(SimulationError::InvalidObservation)));
    for viewer in [A, B] {
        let mut restored = root_with_graph(game, viewer, |graph| {
            let mut rows = graph
                .battlefield
                .iter()
                .filter(|row| row.representation.is_face_down());
            let row = rows.next().unwrap();
            assert!(rows.next().is_none());
            assert_eq!(row.characteristics.controller, Some(B));
            match &row.representation {
                SemanticRowRepresentation::Known(card) => {
                    assert_eq!(viewer, B);
                    assert_eq!(card.card_definition(), Some(definition));
                }
                SemanticRowRepresentation::OpaqueFaceDown(profile) => {
                    assert_eq!(viewer, A);
                    assert_eq!(profile.rule, RuleTag(64));
                    assert_eq!(profile.cast_method, None);
                    assert_eq!(profile.mask_payment, None);
                    let mut unknown = profile.clone();
                    unknown.cast_method = Some(RuleTag(9999));
                    assert!(!unknown.supported_public_profile());
                    unknown.cast_method = Some(RuleTag(59));
                    assert!(!unknown.permits_card(game.card_pack(), definition));
                    unknown.cast_method = None;
                    unknown.rule = RuleTag(9999);
                    assert!(!unknown.supported_public_profile());
                }
            }
        })
        .unwrap();
        let object = thopter(&restored);
        check_profile(&restored, object, 2);

        // A free creature would be able to turn up if manifested. The
        // stated profile does not grant that special action.
        let mut control = restored.clone();
        let mut next = 1;
        assert!(matches!(
            pass(&mut control, &mut next),
            MagicOutcome::Committed(_)
        ));
        let activation = AbilityActivation {
            source: object,
            ability_ordinal: 0,
        };
        assert!(matches!(
            submit(
                &mut control,
                &mut next,
                B,
                MagicCommand::ActivateAbility { activation }
            ),
            MagicOutcome::Rejected(_)
        ));
        check_profile(&control, object, 2);

        let mut next = 1;
        cast(&mut restored, &mut next, JUMP);
        assert!(flying(&restored, object));
        cast(&mut restored, &mut next, SHOCK);
        let dead = object_in(&restored, Some(B), ZoneKind::Graveyard, THOPTER);
        assert_ne!(dead, object);
        assert!(flying(&restored, dead));
        let current = restored.current_characteristics(dead).unwrap();
        assert_eq!(current.power.unwrap().get(), 0);
        let public = root(&restored, viewer).unwrap();
        let dead = object_in(&public, Some(B), ZoneKind::Graveyard, THOPTER);
        assert!(flying(&public, dead));
    }
}

#[test]
fn a_copy_gets_the_stated_values_without_status_or_counters() {
    let (mut game, mut id) = fixture(A, 1);
    cast(&mut game, &mut id, CONVERSION);
    check_profile(&game, thopter(&game), 3);
    cast(&mut game, &mut id, COUNTERPART);
    for viewer in [A, B] {
        let restored = root(&game, viewer).unwrap();
        check_profile(&restored, thopter(&restored), 3);
        let context = restored.state().active_flow_context().unwrap();
        let token = context.objects().find_map(|(id, state)| {
            let card = state.representation.card_like()?;
            match &card.substrate {
                CardSubstrate::Token { .. } => {
                    assert_eq!(card.face.face_down, None);
                    let copied = &card.copy.as_ref().unwrap().copiable;
                    assert!(copied.mana_cost.is_none());
                    assert!(copied.keywords.is_empty());
                    assert!(copied.abilities.is_empty());
                    Some(id)
                }
                CardSubstrate::Components { .. }
                | CardSubstrate::Virtual { .. }
                | CardSubstrate::Opaque { .. } => None,
            }
        });
        check_profile(&restored, token.unwrap(), 2);
    }
}

#[test]
fn an_already_manifested_creature_keeps_its_own_profile_and_turn_up_action() {
    let (mut game, mut id) = fixture(A, 0);
    let original = thopter(&game);
    cast(&mut game, &mut id, SHIFT);
    let manifested = thopter(&game);
    assert_ne!(manifested, original);
    cast(&mut game, &mut id, CONVERSION);
    assert_eq!(manifested, thopter(&game));
    for viewer in [A, B] {
        let mut restored = root_with_graph(&game, viewer, |graph| {
            assert!(
                graph
                    .battlefield
                    .iter()
                    .any(|row| { row.representation.face_down_rule() == Some(RuleTag(60)) })
            );
        })
        .unwrap();
        let object = thopter(&restored);
        let before = restored.current_characteristics(object).unwrap();
        assert_eq!(before.base_power_toughness(), (2, 2));
        assert_eq!(before.type_line.card_types.len(), 1);
        assert!(before.type_line.subtypes.is_empty());
        assert!(!flying(&restored, object));
        let command = MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: 0,
            },
        };
        let mut next = 1;
        assert!(matches!(
            issued(&mut restored, &mut next, A, &command),
            MagicOutcome::Committed(_)
        ));
        assert!(flying(&restored, object));
    }
}
