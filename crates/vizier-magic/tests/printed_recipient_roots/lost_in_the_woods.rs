//! Printed attack trigger across decoded views and independent recipient roots.
use crate::common::{issued, pass, region, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticLocation,
    SemanticRegionHandle, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const WOODS: &str = "a354b7f3-bfd0-47c6-bb16-1a5f8e26467d";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

const SOURCES: &str = r#"{"id":null,"oracle_id":"a354b7f3-bfd0-47c6-bb16-1a5f8e26467d","name":"Lost in the Woods","original_set_codes":[],"layout":"normal","mana_cost":"{3}{G}{G}","type_line":"Enchantment","oracle_text":"Whenever a creature attacks you or a planeswalker you control, reveal the top card of your library. If it's a Forest card, remove that creature from combat. Then put the revealed card on the bottom of your library.","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["G"],"color_identity":["G"],"color_indicator":null,"games":["paper"],"set":"DKA","collector_number":"123","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","original_set_codes":["LEA"],"layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["G"],"color_identity":["G"],"color_indicator":null,"games":["paper"],"set":"2ED","collector_number":"200","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","original_set_codes":["LEA"],"layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":["G"],"colors":[],"color_identity":["G"],"color_indicator":null,"games":["paper"],"set":"2ED","collector_number":"300","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"56719f6a-1a6c-4c0a-8d21-18f7d7350b68","name":"Swamp","original_set_codes":["LEA"],"layout":"normal","mana_cost":"","type_line":"Basic Land — Swamp","oracle_text":"({T}: Add {B}.)","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":["B"],"colors":[],"color_identity":["B"],"color_indicator":null,"games":["paper"],"set":"AKH","collector_number":"252","scryfall_uri":null,"all_parts":[],"card_faces":[]}"#;

fn fixture(top: &str, bottom: &str) -> MagicEngine {
    let pack = wire_pack(SOURCES);
    // Puzzle deck vectors are bottom-to-top; the battlefield cards are moved out.
    let rows = [
        (BEAR, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Library),
        (SWAMP, A, ZoneKind::Library),
        (WOODS, B, ZoneKind::Battlefield),
        (bottom, B, ZoneKind::Library),
        (top, B, ZoneKind::Library),
    ];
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
        MatchId([196; 16]),
        [196; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn library(game: &MagicEngine) -> Vec<vizier_core::CardDefId> {
    let context = game.state().active_flow_context().unwrap();
    region(game, B, ZoneKind::Library)
        .into_iter()
        .map(|object| {
            context
                .objects()
                .find(|(id, _)| *id == object)
                .unwrap()
                .1
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                .unwrap()
        })
        .collect()
}

// Compare the decoded public view to a separately reconstructed recipient root.
// Hidden library definitions enter the root only as audit hypotheses in `root`.
fn public_facts(
    game: &MagicEngine,
    viewer: PlayerId,
    revealed: Option<&str>,
) -> (usize, usize, u32, bool) {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: viewer,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let decoded = vizier_magic_wire::decode_player_view(
        &vizier_magic_wire::encode_player_view(&view).unwrap(),
        game.card_pack(),
    )
    .unwrap();
    assert_eq!(decoded, view);
    let graph = decoded.recipient().graph();
    let allowed = revealed.map(|oracle| game.card_pack().id_for_oracle(oracle).unwrap());
    for card in graph.visible_library.iter().filter(|card| card.owner == B) {
        assert_eq!(
            Some(card.definition),
            allowed,
            "unrevealed library card leaked"
        );
    }
    let visible = decoded.view();
    let zone = visible
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(B))
        .unwrap();
    assert_eq!(zone.count, 2);
    for card in &zone.cards {
        assert_eq!(
            Some(card.definition),
            allowed,
            "unrevealed library card leaked"
        );
    }
    let bear = visible
        .battlefield
        .iter()
        .find(|card| {
            card.definition
                == vizier_magic_wire::VisiblePermanentDefinition::Card(
                    game.card_pack().id_for_oracle(BEAR).unwrap(),
                )
        })
        .unwrap();
    let attackers = visible
        .combat
        .as_ref()
        .map_or(&[][..], |combat| combat.attackers.as_slice());
    assert!(
        attackers
            .iter()
            .all(|attacker| attacker.attacker == bear.handle && attacker.defender == B)
    );
    assert_eq!(
        graph
            .combat
            .as_ref()
            .map_or(0, |combat| combat.attackers.len()),
        attackers.len()
    );
    (
        attackers.len(),
        visible.stack.len(),
        zone.count,
        bear.tapped,
    )
}

fn check_roots(game: &MagicEngine, expected: (usize, usize, u32, bool), revealed: Option<&str>) {
    for viewer in [A, B] {
        assert_eq!(
            public_facts(game, viewer, revealed),
            expected,
            "live view for {viewer:?}"
        );
        let independent = root(game, viewer).expect("independent root from decoded recipient view");
        assert_eq!(
            public_facts(&independent, viewer, revealed),
            expected,
            "root view for {viewer:?}"
        );
    }
}

fn advance_to_attacks(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..40 {
        if game.state().active_flow_context().unwrap().flow().turn.step
            == Some(StepKind::DeclareAttackers)
        {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("attack declaration step not reached");
}

fn resolve_trigger(game: &mut MagicEngine, id: &mut u64, top: &str, bottom: &str, removed: bool) {
    let top_def = game.card_pack().id_for_oracle(top).unwrap();
    let bottom_def = game.card_pack().id_for_oracle(bottom).unwrap();
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    check_roots(game, (1, 1, 2, true), None);
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    assert_eq!(library(game), vec![top_def, bottom_def]);
    check_roots(game, (usize::from(!removed), 0, 2, true), Some(top));
    for viewer in [A, B] {
        let independent = root(game, viewer).expect("resolved recipient root");
        assert_eq!(library(&independent), vec![top_def, bottom_def]);
    }
}

#[test]
fn printed_lost_in_the_woods_attack_reveal_and_bottom_through_recipient_roots() {
    for (top, bottom, removed) in [(FOREST, SWAMP, true), (SWAMP, FOREST, false)] {
        let mut game = fixture(top, bottom);
        let mut id = 1;
        advance_to_attacks(&mut game, &mut id);
        let top_def = game.card_pack().id_for_oracle(top).unwrap();
        let bottom_def = game.card_pack().id_for_oracle(bottom).unwrap();
        assert_eq!(library(&game), vec![bottom_def, top_def]);
        check_roots(&game, (0, 0, 2, false), None);
        for viewer in [A, B] {
            let mut branch = root(&game, viewer).expect("pre-declaration recipient root");
            let mut branch_id = 1000 + u64::from(viewer.0) * 100;
            let command = MagicCommand::DeclareAttackers {
                attackers: vec![object_in(&branch, None, ZoneKind::Battlefield, BEAR)],
                defender: B,
                bands: Vec::new(),
                attacker_defenders: Vec::new(),
            };
            assert!(matches!(
                issued(&mut branch, &mut branch_id, A, &command),
                MagicOutcome::Committed(_)
            ));
            check_roots(&branch, (1, 1, 2, true), None);
            for pending_viewer in [A, B] {
                let mut pending =
                    root(&branch, pending_viewer).expect("pending trigger recipient root");
                let mut pending_id =
                    2000 + u64::from(viewer.0) * 100 + u64::from(pending_viewer.0) * 10;
                resolve_trigger(&mut pending, &mut pending_id, top, bottom, removed);
            }
            resolve_trigger(&mut branch, &mut branch_id, top, bottom, removed);
        }
    }
}
