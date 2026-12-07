//! Assert replacement receipts and private resume fences for the printed Helm.

use std::fmt::Write;
use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::state::{CardLikeRepresentation, EvaluationRequest, ObjectRole, ZoneKind};
use vizier_magic::{
    CommandOrigin, HypotheticalPosition, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ViewerProjection,
};

use crate::{CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input};

const PREFIX: &str = r#"
compliance = 3;
id = "foundation.library_mill_walk.work_fence";
case = "Helm walks through redirected arrivals across checkpoint slices";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @redirect { name = "Boundary Redirect"; types = [creature]; power = 1; toughness = 1;
    oracle_text = "If this permanent would be put into a graveyard from anywhere, exile it instead.";
  }
}
state {
  mana A = { colorless: 1 };
  card "Helm of Obedience" as $helm { owner = A; zone = battlefield; }
  zone B.library bottom_to_top {
    card "Forest" as $untouched;
    card "Grizzly Bears" as $creature;
"#;

const SUFFIX: &str = r"
  }
}
actions {
  A activate $helm ability printed 1 hold choosing { variable x = 1; target_group 1 = [B]; };
}
";

#[test]
fn redirected_mill_visits_restore_without_crediting_exile_arrivals() {
    const REDIRECTS: usize = 18;
    let mut source = PREFIX.to_owned();
    for index in 0..REDIRECTS {
        writeln!(source, "    card @redirect as $redirect{index};").unwrap();
    }
    source.push_str(SUFFIX);
    let compiler =
        CasePackCompiler::for_named_cards(&["Helm of Obedience", "Forest", "Grizzly Bears"])
            .unwrap();
    let input = parse_input(&source, "library-mill-work").unwrap();
    let pack = compiler.compile_fixture(&input).unwrap();
    let input = elaborate_input(input, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let mut engine = execute_fixture(fixture, &input).unwrap().fixture.engine;
    engine.set_work_budget(4).unwrap();
    let mut restored = false;
    for command_id in 101..=102 {
        let mut outcome = pass(&mut engine, command_id);
        while matches!(outcome, MagicOutcome::WorkYield(_)) {
            if !restored && let Some(recovered) = checkpoint_after_redirects(&engine) {
                engine = recovered;
                restored = true;
            }
            outcome = engine.resume_work_tracked().unwrap().outcome;
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert!(restored);
    let player = PlayerId(1);
    let view = engine.project(player);
    let exile = view
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Exile)
        .unwrap();
    assert_eq!(exile.cards.len(), REDIRECTS);
    let creature = engine.card_pack().id_for_name("Grizzly Bears").unwrap();
    assert!(engine.state().active_objects().any(|(_, object)| {
        object.representation.card_like().and_then(CardLikeRepresentation::card_definition) == Some(creature)
            && matches!(object.role, ObjectRole::Permanent(ref permanent) if permanent.base_controller == player)
    }));
}

fn checkpoint_after_redirects(engine: &MagicEngine) -> Option<MagicEngine> {
    let mut record = engine.serialization_record();
    let retained = record.boundary_work.as_mut()?.evaluation.as_mut()?;
    let EvaluationRequest::LibraryMillWalk(walk) = retained.evaluation.requests.front_mut()? else {
        return None;
    };
    if walk.visits < 4 {
        return None;
    }
    assert_eq!(walk.arrivals, 0);
    assert_eq!(walk.creature, None);
    walk.arrivals = 1;
    retained.resume_hash = retained.calculate_hash();
    assert!(MagicEngine::from_serialization_record(engine.card_pack().clone(), record).is_err());
    let wire = vizier_magic_wire::encode_checkpoint_bytes(engine);
    let recovered =
        vizier_magic_wire::decode_checkpoint_bytes(&wire, engine.card_pack().clone()).unwrap();
    assert_eq!(vizier_magic_wire::encode_checkpoint_bytes(&recovered), wire);
    Some(recovered)
}

fn pass(engine: &mut MagicEngine, command_id: u64) -> MagicOutcome {
    let player = engine.project(PlayerId(1)).priority.holder.unwrap();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command_id),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    engine
        .submit_tracked(meta, MagicCommand::PassPriority)
        .outcome
}

#[test]
fn issued_library_arrival_is_required_for_the_suspended_entry_root() {
    let printed =
        include_str!("../../../compliance/cases/foundation/library-mill-walk/devour-entry.mtg");
    let source = format!("{}}}\n", printed.split_once("  checkpoint;").unwrap().0).replace(
        "ability printed 1 choosing",
        "ability printed 1 hold choosing",
    );
    let compiler = CasePackCompiler::for_named_cards(&[
        "Helm of Obedience",
        "Grizzly Bears",
        "Island",
        "Forest",
        "Thunder-Thrash Elder",
    ])
    .unwrap();
    let parsed = parse_input(&source, "helm-receipt").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let mut engine = execute_fixture(fixture, &input).unwrap().fixture.engine;
    let first = pass(&mut engine, 201);
    assert!(matches!(first, MagicOutcome::Committed(_)), "{first:?}");
    let entry = pass(&mut engine, 202);
    assert!(
        matches!(entry, MagicOutcome::SuspendedObjectGroup(_)),
        "{entry:?}"
    );
    let engine = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .expect("retained native entry request");
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let decoded = crate::called_coin_receipt_tests::issued_view(&engine, &mut projection);
    let admission = decoded.history_admission().unwrap();
    let receipt = admission.evidence().library_mill_receipt.unwrap();
    assert_eq!(receipt.arrivals, 2);
    assert_eq!(receipt.visits, 2);
    let graph = decoded.recipient().graph();
    let mut hypothesis =
        crate::recipient_root_case_audit::known_hypothesis(&engine, &decoded, &projection).unwrap();
    hypothesis.library_mill_receipt = None;
    assert!(
        HypotheticalPosition::from_recipient_graph(
            engine.card_pack().clone(),
            graph,
            &hypothesis,
            [1; 32]
        )
        .is_err()
    );
    hypothesis.library_mill_receipt = admission.library_mill_receipt();
    let root = HypotheticalPosition::from_recipient_graph(
        engine.card_pack().clone(),
        graph,
        &hypothesis,
        [1; 32],
    )
    .unwrap();
    assert_eq!(root.recipient_graph(graph.viewer).unwrap(), *graph);
    let older = graph
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .find(|row| {
            row.handle != receipt.creature
                && row.owner == receipt.player
                && row.representation.card_definition()
                    == Some(
                        engine
                            .card_pack()
                            .id_for_name("Thunder-Thrash Elder")
                            .unwrap(),
                    )
        })
        .unwrap()
        .handle;
    let mut wrong_source = graph.clone();
    wrong_source.pending_object_group.as_mut().unwrap().source = Some(older);
    assert!(
        HypotheticalPosition::from_recipient_graph(
            engine.card_pack().clone(),
            &wrong_source,
            &hypothesis,
            [1; 32]
        )
        .is_err()
    );
}
