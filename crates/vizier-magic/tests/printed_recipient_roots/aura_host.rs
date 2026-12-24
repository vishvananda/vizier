//! The host question of an Aura that enters without being cast, rebuilt by an
//! independent root for every player while it waits.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BEAR: &str = "00000000-0000-4000-8000-000000009301";
const STRENGTH: &str = "00000000-0000-4000-8000-000000009302";
const RETURN: &str = "00000000-0000-4000-8000-000000009303";
const VAULTS: &str = "00000000-0000-4000-8000-000000009304";
const COPY: &str = "00000000-0000-4000-8000-000000009305";

/// One creature for each player, and the named cards, in the first main phase.
fn fixture(extra: &[(&str, PlayerId, ZoneKind)]) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("aura-host-sources.jsonl"));
    let mut rows = vec![
        (BEAR, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
    ];
    rows.extend_from_slice(extra);
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
    let mut engine = MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (engine, id)
}

fn objects(engine: &MagicEngine, zone: ZoneKind, player: Option<PlayerId>) -> Vec<ObjectId> {
    let flow = engine.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(zone, player).unwrap())
        .unwrap()
        .to_vec()
}

/// The first object of a region that has this definition.
fn card_in(
    engine: &MagicEngine,
    zone: ZoneKind,
    player: Option<PlayerId>,
    oracle: &str,
) -> ObjectId {
    let definition = engine.card_pack().id_for_oracle(oracle).unwrap();
    let flow = engine.state().active_flow_context().unwrap();
    objects(engine, zone, player)
        .into_iter()
        .find(|object| {
            flow.objects()
                .find(|(id, _)| id == object)
                .and_then(|(_, state)| state.representation.card_like())
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(definition)
        })
        .expect("card")
}

fn answer(engine: &mut MagicEngine, id: &mut u64, target: ObjectId) -> MagicOutcome {
    let decision = engine.pending_target_decision().expect("target choice");
    *id = engine.pending_command_id().unwrap().0;
    let command = decision
        .choose_single(Target::Object(target))
        .expect("legal choice");
    submit(engine, id, decision.player, command)
}

/// Cast a free spell of A, with its target if it has one, and pass it to its
/// resolution.
fn cast(engine: &mut MagicEngine, id: &mut u64, oracle: &str, target: Option<ObjectId>) {
    let object = card_in(engine, ZoneKind::Hand, Some(A), oracle);
    let outcome = submit(engine, id, A, MagicCommand::CastSpell { object });
    let outcome = match target {
        Some(target) => answer(engine, id, target),
        None => outcome,
    };
    finish_payment(engine, id, outcome);
    assert!(matches!(pass(engine, id), MagicOutcome::Committed(_)));
    // The second pass resolves the spell, which may stop at a question.
    pass(engine, id);
}

/// Rebuild at each waiting host question for both players, then answer it.
/// Returns the players who were asked.
fn answer_hosts(engine: &mut MagicEngine, id: &mut u64, host: ObjectId) -> Vec<PlayerId> {
    let mut asked = Vec::new();
    while let Some(decision) = engine.pending_target_decision() {
        assert!(asked.len() < 2, "more host questions than Auras");
        assert_eq!(decision.groups[0].legal_targets.len(), 2);
        for viewer in [A, B] {
            view_roundtrip_and_root(engine, viewer, "aura host", "host question");
        }
        asked.push(decision.player);
        answer(engine, id, host);
    }
    asked
}

#[test]
fn returned_aura_card_host_question_rebuilds_for_every_player() {
    let (mut engine, mut id) = fixture(&[
        (STRENGTH, A, ZoneKind::Graveyard),
        (RETURN, A, ZoneKind::Hand),
    ]);
    let host = objects(&engine, ZoneKind::Battlefield, None)[0];
    let strength = objects(&engine, ZoneKind::Graveyard, Some(A))[0];
    cast(&mut engine, &mut id, RETURN, Some(strength));
    assert_eq!(answer_hosts(&mut engine, &mut id, host), [A]);
    assert_eq!(objects(&engine, ZoneKind::Battlefield, None).len(), 3);
}

#[test]
fn host_questions_of_two_owners_rebuild_for_every_player() {
    let (mut engine, mut id) = fixture(&[
        (STRENGTH, A, ZoneKind::Graveyard),
        (STRENGTH, B, ZoneKind::Graveyard),
        (VAULTS, A, ZoneKind::Hand),
    ]);
    let host = objects(&engine, ZoneKind::Battlefield, None)[0];
    cast(&mut engine, &mut id, VAULTS, None);
    let mut asked = answer_hosts(&mut engine, &mut id, host);
    asked.sort_by_key(|player| player.0);
    assert_eq!(asked, [A, B]);
    assert_eq!(objects(&engine, ZoneKind::Battlefield, None).len(), 4);
}

#[test]
fn token_copy_host_question_rebuilds_for_every_player() {
    let (mut engine, mut id) = fixture(&[(STRENGTH, A, ZoneKind::Hand), (COPY, A, ZoneKind::Hand)]);
    let host = objects(&engine, ZoneKind::Battlefield, None)[0];
    cast(&mut engine, &mut id, STRENGTH, Some(host));
    assert!(engine.pending_target_decision().is_none());
    let strength = card_in(&engine, ZoneKind::Battlefield, None, STRENGTH);
    cast(&mut engine, &mut id, COPY, Some(strength));
    assert_eq!(answer_hosts(&mut engine, &mut id, host), [A]);
    assert_eq!(objects(&engine, ZoneKind::Battlefield, None).len(), 4);
}
