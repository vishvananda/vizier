//! Cherished Hatchling's death permission and cast-granted fight in recipient roots.
use crate::common::{
    issued, issued_payment, pass, region, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    DecisionValue, ObjectReference, ObjectRole, PhaseKind, PriorityState, Representation,
    StackAbilityKind, StepKind, ZoneKind,
};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const HATCHLING: &str = "bd7111bc-9b8f-4c4b-b61c-7841a857ce6b";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MURDER: &str = "938b4e2c-88d9-4637-bc00-e228920c9a78";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FLICKER: &str = "d5b9d250-92f5-40d8-b962-4ae4adb466c8";

#[path = "hatchling/controls.rs"]
mod controls;

const PRINTED: &str = r#"{"id":null,"oracle_id":"bd7111bc-9b8f-4c4b-b61c-7841a857ce6b","name":"Cherished Hatchling","original_set_codes":["RIX"],"layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Dinosaur","oracle_text":"When this creature dies, you may cast Dinosaur spells this turn as though they had flash, and whenever you cast a Dinosaur spell this turn, it gains \"When this creature enters, you may have it fight another target creature.\"","power":"2","toughness":"1","loyalty":null,"defense":null,"keywords":["Fight"],"produced_mana":null,"colors":["G"],"color_identity":["G"],"color_indicator":null,"games":["paper"],"set":"RIX","collector_number":"124","scryfall_uri":null,"all_parts":[],"card_faces":[]}"#;

fn initial() -> MagicEngine {
    // Reuse printed fixture rows, selecting each definition only once.
    let mut sources = vec![PRINTED.to_owned()];
    for (source, names) in [
        (
            include_str!("cry-sources.jsonl"),
            &["Grizzly Bears", "Murder", "Swamp", "Plains"][..],
        ),
        (include_str!("rhythm-sources.jsonl"), &["Forest"][..]),
        (include_str!("debt-sources.jsonl"), &["Flicker of Fate"][..]),
    ] {
        sources.extend(
            source
                .lines()
                .filter(|line| {
                    names.iter().any(|name| {
                        line.contains(&format!("\"name\":\"{name}\""))
                            || line.contains(&format!("\"name\": \"{name}\""))
                    })
                })
                .map(str::to_owned),
        );
    }
    let pack = wire_pack(&sources.join("\n"));
    let mut rows = vec![
        (HATCHLING, A, ZoneKind::Battlefield),
        (HATCHLING, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (MURDER, A, ZoneKind::Hand),
        (MURDER, B, ZoneKind::Hand),
        (HATCHLING, B, ZoneKind::Hand),
        (FLICKER, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 2));
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Battlefield), 2));
    rows.extend(std::iter::repeat_n((SWAMP, B, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 2));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 5));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([225; 16]),
        [225; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..30 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::Combat {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("combat priority")
}

fn rejected_cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let card = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let before = game.state().clone();
    let outcome = submit(game, id, A, MagicCommand::CastSpell { object: card });
    assert!(
        matches!(outcome, MagicOutcome::Rejected(_)),
        "outside sorcery timing: {outcome:?}"
    );
    assert!(
        !matches!(
            outcome,
            MagicOutcome::Rejected(CommandRejection::CommandIdPayloadMismatch)
        ),
        "timing rejection must not be an ID collision"
    );
    assert_eq!(game.state(), &before);
    // Rejections are recorded too, although the shared helper advances only on commit.
    *id += 1;
}

fn after_death(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, SWAMP, 3);
    let hatchling = object_in(game, None, ZoneKind::Battlefield, HATCHLING);
    cast_target(game, id, A, MURDER, hatchling);
    resolve(game, id); // Murder puts Hatchling into its owner's graveyard.
    object_in(game, Some(A), ZoneKind::Graveyard, HATCHLING);
    resolve(game, id); // The one death trigger resolves.
}

fn cast_dinosaur(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, FOREST, 2);
    let object = object_in(game, Some(A), ZoneKind::Hand, HATCHLING);
    let result = issued(game, id, A, &MagicCommand::CastSpell { object });
    match result {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            for viewer in [A, B] {
                view_roundtrip_and_root(game, viewer, "hatchling", "cast payment");
            }
            let pending = game.pending_command_id().unwrap();
            issued_payment(game, &payment, pending);
            *id = pending.0 + 1;
        }
        other => panic!("Dinosaur cast: {other:?}"),
    }
}

// A resolution may expose its optional effect as a boolean or as an
// optional choice of the resolving ability object. Both must refer to this fight.
fn choose_optional_fight(game: &mut MagicEngine, id: &mut u64, fight: bool) {
    for _ in 0..8 {
        if game.pending_value_decision().is_some()
            || game.pending_object_choice_decision().is_some()
        {
            break;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedValueChoice(_)
                    | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "fight resolution: {outcome:?}"
        );
    }
    // The marker is the stack ability, whose origin is the entered Dinosaur.
    let creature = object_in(game, None, ZoneKind::Battlefield, HATCHLING);
    let flow = game.state().active_flow_context().unwrap();
    let stack = flow
        .objects_in(
            flow.location(ZoneKind::Stack, None)
                .expect("stack location"),
        )
        .expect("stack objects");
    assert_eq!(
        stack.len(),
        1,
        "only the granted entry ability is resolving"
    );
    let ability_object = stack[0];
    assert_ne!(ability_object, creature);
    let ability = flow.object(ability_object).expect("stack ability object");
    let ObjectRole::StackAbility(payload) = &ability.role else {
        panic!("fight decision must resolve a stack ability");
    };
    assert!(matches!(payload.kind, StackAbilityKind::Triggered { .. }));
    assert_eq!(payload.controller, A);
    assert_eq!(payload.source, ObjectReference::Live(creature));
    let Representation::Ability { source, .. } = &ability.representation else {
        panic!("fight decision must name an ability representation");
    };
    assert_eq!(*source, ObjectReference::Live(creature));

    let command = if let Some(choice) = game.pending_value_decision() {
        assert_eq!(choice.authority, A);
        assert!(choice.candidates.contains(&DecisionValue::Bool(false)));
        assert!(choice.candidates.contains(&DecisionValue::Bool(true)));
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Bool(fight),
        }
    } else {
        let choice = game
            .pending_object_choice_decision()
            .expect("optional fight decision");
        assert_eq!(choice.authority, A);
        assert_eq!(choice.player, A);
        assert_eq!(choice.source, ability_object);
        assert!(game.offers_optional_resolution(ability_object));
        assert_eq!(choice.candidates, vec![ability_object]);
        if fight {
            choice.choose(ability_object).expect("accept offered fight")
        } else {
            choice.cancel()
        }
    };
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "hatchling", "optional fight");
    }
    let mut wrong = game.clone();
    let before = wrong.state().clone();
    let mut wrong_id = wrong.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut wrong, &mut wrong_id, B, command.clone()),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(wrong.state(), &before);
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::Committed(_)
    ));
}

fn fight_choice(game: &mut MagicEngine, id: &mut u64, fight: bool) {
    for _ in 0..8 {
        if game.pending_target_decision().is_some() {
            break;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "entry: {outcome:?}"
        );
    }
    let target = game
        .pending_target_decision()
        .expect("granted entry target");
    assert_eq!(target.authority, A);
    let source = object_in(game, None, ZoneKind::Battlefield, HATCHLING);
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    assert!(target.choose_single(Target::Object(source)).is_none());
    assert!(target.choose_single(Target::Object(bear)).is_some());
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "hatchling", "entry target");
    }
    for recipient in [false, true] {
        let mut chooser = if recipient {
            root(game, A).expect("target authority root")
        } else {
            game.clone()
        };
        let choice = chooser.pending_target_decision().unwrap();
        let source = object_in(&chooser, None, ZoneKind::Battlefield, HATCHLING);
        let forged = MagicCommand::ChooseTargets {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            groups: vec![TargetSelection {
                group_id: choice.groups[0].id,
                targets: vec![Target::Object(source)],
                divisions: vec![],
            }],
        };
        let mut rejected = chooser.clone();
        let before = rejected.state().clone();
        let mut pending_id = rejected.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut rejected, &mut pending_id, A, forged),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(rejected.state(), &before);
        let bear = object_in(&chooser, None, ZoneKind::Battlefield, BEAR);
        let command = choice.choose_single(Target::Object(bear)).unwrap();
        pending_id = chooser.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut chooser, &mut pending_id, A, &command),
            MagicOutcome::Committed(_)
        ));
        choose_optional_fight(&mut chooser, &mut pending_id, fight);
        if fight {
            object_in(&chooser, Some(A), ZoneKind::Graveyard, HATCHLING);
            object_in(&chooser, Some(B), ZoneKind::Graveyard, BEAR);
            assert_eq!(region(&chooser, A, ZoneKind::Graveyard).len(), 3); // Murder and both Hatchlings.
        } else {
            object_in(&chooser, None, ZoneKind::Battlefield, HATCHLING);
            object_in(&chooser, None, ZoneKind::Battlefield, BEAR);
            assert!(region(&chooser, B, ZoneKind::Graveyard).is_empty());
        }
        for viewer in [A, B] {
            view_roundtrip_and_root(&chooser, viewer, "hatchling", "fight outcome");
        }
    }
}

#[test]
fn printed_hatchling_death_permission_and_optional_fight_from_recipient_roots() {
    let native = initial();
    for viewer in [A, B] {
        view_roundtrip_and_root(&native, viewer, "hatchling", "before death");
    }
    for origin in [None, Some(A), Some(B)] {
        for fight in [false, true] {
            let mut game = match origin {
                None => native.clone(),
                Some(viewer) => root(&native, viewer).expect("initial root"),
            };
            let mut id = 1000;
            rejected_cast(&mut game, &mut id, HATCHLING);
            after_death(&mut game, &mut id);
            for viewer in [A, B] {
                view_roundtrip_and_root(&game, viewer, "hatchling", "permission active");
            }
            rejected_cast(&mut game, &mut id, BEAR);
            cast_dinosaur(&mut game, &mut id);
            for viewer in [A, B] {
                view_roundtrip_and_root(&game, viewer, "hatchling", "Dinosaur spell");
            }
            fight_choice(&mut game, &mut id, fight);
        }
    }
}

#[test]
fn printed_hatchling_permission_expires_at_end_of_turn() {
    let mut native = initial();
    let mut id = 1000;
    after_death(&mut native, &mut id);
    for origin in [None, Some(A), Some(B)] {
        let mut game = match origin {
            None => native.clone(),
            Some(viewer) => root(&native, viewer).expect("active permission root"),
        };
        let mut id = 2000;
        let mut checked = false;
        for _ in 0..100 {
            let flow = game.state().active_flow_context().unwrap();
            let active = flow.flow().turn.player.active().unwrap();
            if active == B
                && matches!(flow.flow().priority, PriorityState::Window { holder, .. } if holder == A)
            {
                for viewer in [A, B] {
                    view_roundtrip_and_root(&game, viewer, "hatchling", "expired permission");
                }
                rejected_cast(&mut game, &mut id, HATCHLING);
                checked = true;
                break;
            }
            let outcome = match flow.flow().priority {
                PriorityState::Window { .. } => pass(&mut game, &mut id),
                PriorityState::Unavailable => match flow.flow().turn.step {
                    Some(StepKind::DeclareAttackers) => submit(
                        &mut game,
                        &mut id,
                        active,
                        MagicCommand::DeclareAttackers {
                            attacker_defenders: Vec::new(),
                            attackers: Vec::new(),
                            defender: if active == A { B } else { A },
                            bands: Vec::new(),
                        },
                    ),
                    Some(StepKind::DeclareBlockers) => submit(
                        &mut game,
                        &mut id,
                        if active == A { B } else { A },
                        MagicCommand::DeclareBlockers { blocks: Vec::new() },
                    ),
                    step => panic!("unexpected unavailable priority: {step:?}"),
                },
                PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger placement"),
            };
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "turn progression: {outcome:?}"
            );
        }
        assert!(checked, "opponent turn with A priority reached");
    }
}
