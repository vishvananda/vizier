//! Fighting Chance's two called coins and recipient continuations.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::created_tokens::tap_exact;
use crate::knight::{object_in, root};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    CREATED_DAMAGE_EFFECT_PREDICATE, DecisionValue, EffectKind, MagicEventKind, ObjectReference,
    ObjectRole, PhaseKind, StepKind, TypedValue, ZoneKind,
};
use vizier_magic_wire::{
    BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CHANCE: &str = "fece632b-d8d5-4d3d-a4a7-643293b67538";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const RUNE: &str = "ec49dfcf-d16d-4621-af4b-4a6f09043221";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SOURCE: &str = r#"{"id":"ca75f6e9-5eee-4904-88c0-71ec730a0f23","oracle_id":"fece632b-d8d5-4d3d-a4a7-643293b67538","name":"Fighting Chance","original_set_codes":[],"layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"For each blocking creature, flip a coin. If you win the flip, prevent all combat damage that would be dealt by that creature this turn.","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["R"],"color_identity":["R"],"color_indicator":null,"games":["paper","mtgo"],"set":"exo","collector_number":"82","scryfall_uri":"https://scryfall.com/card/exo/82/fighting-chance?utm_source=api","all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"342199e0-15b6-4824-83da-25caef2592b3","name":"Hill Giant","original_set_codes":["LEA"],"layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Giant","oracle_text":"","power":"3","toughness":"3","loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["R"],"color_identity":["R"],"color_indicator":null,"games":["paper"],"set":"10E","collector_number":"212","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","original_set_codes":["LEA"],"layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["G"],"color_identity":["G"],"color_indicator":null,"games":["paper"],"set":"10E","collector_number":"268","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"ec49dfcf-d16d-4621-af4b-4a6f09043221","name":"Runeclaw Bear","original_set_codes":["M10"],"layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["G"],"color_identity":["G"],"color_indicator":null,"games":["paper"],"set":"M10","collector_number":"203","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"7663ac7c-1de3-4250-b96a-fae9dbd66a27","name":"Memnite","original_set_codes":["SOM"],"layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1","loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":[],"color_identity":[],"color_indicator":null,"games":["paper"],"set":"SOM","collector_number":"174","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","original_set_codes":["LEA"],"layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":["R"],"colors":[],"color_identity":["R"],"color_indicator":null,"games":["paper"],"set":"TSP","collector_number":"294","scryfall_uri":null,"all_parts":[],"card_faces":[]}
"#;

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (CHANCE, A, ZoneKind::Hand),
        (GIANT, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (RUNE, B, ZoneKind::Battlefield),
        (MEMNITE, B, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            5,
        ));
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
    MagicEngine::new_puzzle(
        MatchId([231; 16]),
        [231; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn advance(game: &mut MagicEngine, id: &mut u64, phase: PhaseKind, step: Option<StepKind>) {
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == phase && flow.flow().turn.step == step {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("requested combat step");
}

fn setup() -> MagicEngine {
    let mut game = fixture();
    let mut id = 1;
    advance(
        &mut game,
        &mut id,
        PhaseKind::Combat,
        Some(StepKind::DeclareAttackers),
    );
    let giant = object_in(&game, None, ZoneKind::Battlefield, GIANT);
    let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    assert!(matches!(
        issued(
            &mut game,
            &mut id,
            A,
            &MagicCommand::DeclareAttackers {
                attackers: vec![giant, bear],
                defender: B,
                bands: vec![],
                attacker_defenders: vec![]
            }
        ),
        MagicOutcome::Committed(_)
    ));
    advance(
        &mut game,
        &mut id,
        PhaseKind::Combat,
        Some(StepKind::DeclareBlockers),
    );
    let rune = object_in(&game, None, ZoneKind::Battlefield, RUNE);
    let memnite = object_in(&game, None, ZoneKind::Battlefield, MEMNITE);
    assert!(matches!(
        issued(
            &mut game,
            &mut id,
            B,
            &MagicCommand::DeclareBlockers {
                blocks: vec![
                    BlockAssignment {
                        blocker: rune,
                        attacker: giant
                    },
                    BlockAssignment {
                        blocker: memnite,
                        attacker: bear
                    }
                ]
            }
        ),
        MagicOutcome::Committed(_)
    ));
    game
}

fn marked(game: &MagicEngine, object: ObjectId) -> i64 {
    let flow = game.state().active_flow_context().unwrap();
    let role = &flow.objects().find(|(id, _)| *id == object).unwrap().1.role;
    let ObjectRole::Permanent(permanent) = role else {
        panic!("permanent");
    };
    permanent.damage.marked.get()
}

#[test]
fn printed_fighting_chance_two_called_coins_continue_from_recipient_roots() {
    let blocked = setup();
    for viewer in [A, B] {
        view_roundtrip_and_root(&blocked, viewer, "Fighting Chance", "declared blockers");
    }
    let mut game = root(&blocked, A).expect("caster's independent root");
    let mut id = 3000;
    tap_exact(&mut game, &mut id, A, MOUNTAIN, 1);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, CHANCE);
    let out = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: spell },
    );
    if let MagicOutcome::SuspendedPayment(payment) = out {
        id = game.pending_command_id().unwrap().0;
        assert!(matches!(
            issued_payment(&mut game, &payment, ClientCommandId(id)),
            MagicOutcome::Committed(_)
        ));
        id += 1;
    } else {
        assert!(matches!(out, MagicOutcome::Committed(_)));
    }
    for _ in 0..10 {
        if game.pending_value_decision().is_some() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ));
    }
    let mut protected_rune = false;
    let mut protected_memnite = false;
    for call in [true, false] {
        view_roundtrip_and_root(&game, A, "Fighting Chance", "called coin");
        game = root(&game, A).expect("independent chooser root");
        let choice = game
            .pending_value_decision()
            .expect("one call for each blocker");
        assert_eq!(choice.authority, A);
        assert_eq!(choice.player, A);
        assert!(choice.candidates.contains(&DecisionValue::Bool(call)));
        let command = MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Bool(call),
        };
        id = game.pending_command_id().unwrap().0;
        let rune = object_in(&game, None, ZoneKind::Battlefield, RUNE);
        let memnite = object_in(&game, None, ZoneKind::Battlefield, MEMNITE);
        let before = game.batches().len();
        // issued serializes the action, rejects B's dispatch and tests replay.
        let out = issued(&mut game, &mut id, A, &command);
        assert!(
            matches!(
                out,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "coin continuation: {out:?}"
        );
        let mut outcome = None;
        let mut shield = None;
        for event in game.batches()[before..]
            .iter()
            .flat_map(|batch| &batch.events)
        {
            match &event.kind {
                MagicEventKind::CalledCoinFlip(flip) => {
                    assert!(outcome.replace(flip.won()).is_none(), "one flip per call");
                    assert_eq!(flip.player, A);
                    assert_eq!(flip.call_heads, call);
                }
                MagicEventKind::EffectCreated(effect)
                    if matches!(&effect.kind,EffectKind::Prevention(prevention)
                        if prevention.predicate==Some(CREATED_DAMAGE_EFFECT_PREDICATE)) =>
                {
                    assert_eq!(
                        outcome,
                        Some(true),
                        "only a winning flip creates its shield"
                    );
                    // A described damage effect binds its source after four tags.
                    assert_eq!(effect.captured.len(), 10);
                    let TypedValue::Object(ObjectReference::Live(source)) = &effect.captured[4]
                    else {
                        panic!("shield captures one exact blocking creature")
                    };
                    assert!(shield.replace(*source).is_none());
                }
                _ => {}
            }
        }
        let won = outcome.expect("called coin committed");
        assert_eq!(shield.is_some(), won, "one blocker shield exactly on a win");
        if let Some(source) = shield {
            if source == rune {
                assert!(!protected_rune);
                protected_rune = true;
            } else if source == memnite {
                assert!(!protected_memnite);
                protected_memnite = true;
            } else {
                panic!("shield source is not an actual declared blocker");
            }
        }
    }
    assert!(game.pending_value_decision().is_none());
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "Fighting Chance", "both coins resolved");
    }
    advance(&mut game, &mut id, PhaseKind::PostcombatMain, None);
    let giant = object_in(&game, None, ZoneKind::Battlefield, GIANT);
    let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    assert_eq!(
        marked(&game, giant),
        if protected_rune { 0 } else { 2 },
        "Runeclaw Bear damage only"
    );
    assert_eq!(
        marked(&game, bear),
        i64::from(!protected_memnite),
        "Memnite damage only"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "Fighting Chance", "combat result");
    }
}
