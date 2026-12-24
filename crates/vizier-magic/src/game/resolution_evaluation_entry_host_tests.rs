//! A host question where no continuation waits, and the identity of an
//! attachment that a plan states beside a hosted move.
use super::*;
use crate::state::{CauseRef, RuleTag, RulesSource};
use crate::{CardPack, PuzzleCard, PuzzleSetup};

const BEAR: &str = "00000000-0000-4000-8000-000000009311";
const AURA: &str = "00000000-0000-4000-8000-000000009312";
const GEAR: &str = "00000000-0000-4000-8000-000000009313";

/// Two creatures, an unattached Equipment and an Aura card in a graveyard. An
/// unattached Aura could not stay on the battlefield (rule 704.5m).
fn fixture() -> (MagicEngine, ObjectId, ObjectId, ObjectId) {
    let bear = serde_json::json!({"oracle_id": BEAR, "name": "Host Bear", "layout": "normal",
        "type_line": "Creature — Bear", "mana_cost": "{0}", "power": "2", "toughness": "2",
        "oracle_text": ""});
    let aura = serde_json::json!({"oracle_id": AURA, "name": "Host Strength",
        "layout": "normal", "type_line": "Enchantment — Aura", "mana_cost": "{0}",
        "oracle_text": "Enchant creature\nEnchanted creature gets +1/+2."});
    let gear = serde_json::json!({"oracle_id": GEAR, "name": "Host Gear", "layout": "normal",
        "type_line": "Artifact — Equipment", "mana_cost": "{0}",
        "oracle_text": "Equipped creature gets +1/+1.\nEquip {0}", "keywords": ["Equip"]});
    let pack = CardPack::from_json_lines(&format!("{bear}\n{aura}\n{gear}")).unwrap();
    let cards = [
        (BEAR, ZoneKind::Battlefield),
        (BEAR, ZoneKind::Battlefield),
        (GEAR, ZoneKind::Battlefield),
        (AURA, ZoneKind::Graveyard),
    ]
    .into_iter()
    .map(|(id, zone)| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let engine = MagicEngine::new_puzzle(
        vizier_core::MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let battlefield = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let definition = engine.card_pack().id_for_oracle(GEAR).unwrap();
    let standing = battlefield
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .unwrap();
    let bear = battlefield
        .iter()
        .copied()
        .find(|object| *object != standing)
        .unwrap();
    let returned = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
    (engine, bear, standing, returned)
}

fn arrival(engine: &MagicEngine, object: ObjectId) -> ResolutionMutation {
    let request = crate::game::zone_move::plan(
        engine.rules_query(),
        &TargetRef::Object(object),
        engine.location(ZoneKind::Battlefield, None),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    ResolutionMutation::ZoneChanges(vec![request])
}

fn applies(engine: &MagicEngine, mutations: &[ResolutionMutation]) -> bool {
    engine
        .preview_initial_mutations(
            &engine.state,
            RulesSource::Rule(RuleTag(303_406)),
            CauseRef::Rule(RuleTag(303_406)),
            mutations.to_vec(),
        )
        .is_ok()
}

#[test]
fn a_host_question_without_a_continuation_is_refused_before_it_commits() {
    let (engine, _, _, returned) = fixture();
    let mut mutations = vec![arrival(&engine, returned)];
    let planned = mutations.clone();
    assert_eq!(
        crate::game::resolution_evaluation::admit_unasked_entries(&engine, &mut mutations),
        Err(EngineFault::UnsupportedSpellProgram)
    );
    assert_eq!(mutations, planned);
}

#[test]
fn a_hosted_move_and_a_planned_attachment_take_different_identities() {
    let (engine, bear, standing, returned) = fixture();
    let attachment =
        crate::game::aura_resolution::attachment_event(&engine, standing, bear).unwrap();
    let mut mutations = vec![
        arrival(&engine, returned),
        ResolutionMutation::Events(vec![attachment]),
    ];
    let mut unnumbered = mutations.clone();
    let ResolutionMutation::ZoneChanges(requests) = &mut unnumbered[0] else {
        panic!("a move");
    };
    requests[0].entry_host = Some(TargetRef::Object(bear));
    assert!(!applies(&engine, &unnumbered));

    assign(&engine, &mut mutations, returned, Target::Object(bear)).unwrap();
    assert!(applies(&engine, &mutations));
}
