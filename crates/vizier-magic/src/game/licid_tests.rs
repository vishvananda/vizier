use super::*;
use crate::game::test_support::{BEARS, CARDS, Driver, recipient_truth, setup_battlefield};
use crate::{AbilityActivation, MagicCommand, MagicOutcome, ManaAbilityActivation, Target};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000ac11";
const BATTERY: &str = "00000000-0000-4000-8000-00000000ac12";
const CARDS_EXTRA: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000ac11","name":"Generic Reversible Aura","layout":"normal","mana_cost":"{0}","type_line":"Creature — Licid","oracle_text":"{0}: This creature loses this ability and becomes an Aura enchantment with enchant creature. Attach it to target creature. You may pay {U} to end this effect.\nEnchanted creature has flying.","power":"1","toughness":"3"}
{"oracle_id":"00000000-0000-4000-8000-00000000ac12","name":"Generic Ending Mana","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {U}."}"#;

fn assert_roots(engine: &MagicEngine, stage: &str) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("recipient graph");
        let root = MagicEngine::from_semantic_graph(
            MatchId([171; 16]),
            [171; 32],
            engine.pack.clone(),
            &graph,
            &recipient_truth(engine, &graph),
        );
        // The opponent cannot reconstruct a chooser's private, unissued target
        // answer. Assert the exact privacy refusal, then prove both roots again
        // after the choice is committed and after each form change.
        if stage == "target decision" && viewer == PlayerId(2) {
            assert!(graph.pending && graph.pending_targets.is_none());
            assert_eq!(
                root.err(),
                Some(crate::SimulationError::IncompleteKnowledge)
            );
            continue;
        }
        let root = root.unwrap_or_else(|error| {
            panic!("independent recipient root at {stage} for {viewer:?}: {error:?}")
        });
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
}

fn activate(engine: &mut MagicEngine, driver: &mut Driver, source: ObjectId, host: ObjectId) {
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target decision: {outcome:?}")
    };
    driver.checkpoint(engine);
    assert_roots(engine, "target decision");
    driver.commit(
        engine,
        PlayerId(1),
        decision.choose_single(Target::Object(host)).unwrap(),
    );
    driver.resolve(engine);
}

pub(crate) fn independent_forms_restore_only_the_paid_source_and_replay() {
    let (mut engine, initial, mut driver, objects, _) = setup_battlefield(
        MatchId(*b"licid-forms-0001"),
        &format!("{CARDS}\n{CARDS_EXTRA}"),
        &[SUBJECT, SUBJECT, BEARS, BEARS, BATTERY],
        &[],
    );
    driver.enter_main(&mut engine);
    let [first, second, host, other, battery] = objects.as_slice() else {
        panic!("setup")
    };
    assert_roots(&engine, "initial");
    activate(&mut engine, &mut driver, *first, *host);
    activate(&mut engine, &mut driver, *second, *other);
    assert!(!engine.is_current_creature(*first));
    assert!(!engine.is_current_creature(*second));
    let current = engine.current_characteristics(*first).unwrap();
    assert_eq!(
        current.abilities.len(),
        2,
        "the attached grant remains and enchant creature is gained"
    );
    assert!(current.abilities.iter().any(|id| {
        engine
            .pack
            .catalog()
            .ability(*id)
            .unwrap()
            .traits
            .contains(&vizier_content_magic::AbilityTrait::AuraSpell)
    }));
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    assert!(
        engine
            .current_characteristics(*host)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    driver.checkpoint(&engine);
    assert_roots(&engine, "active forms");
    let effect = engine
        .rules_query()
        .effects()
        .find_map(|(id, value)| {
            (value.source == RulesSource::Object(ObjectReference::Live(*first))).then_some(id)
        })
        .unwrap();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: *battery,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::TakeSpecialAction { effect },
    );
    assert!(engine.is_current_creature(*first));
    assert!(!engine.is_current_creature(*second));
    assert!(
        !engine
            .current_characteristics(*host)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    assert!(
        engine
            .current_characteristics(*other)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    assert!(
        super::payment(engine.rules_query(), effect).is_none(),
        "stale ending cannot be paid twice"
    );
    activate(&mut engine, &mut driver, *first, *host);
    assert!(
        !engine.is_current_creature(*first),
        "ending restores the original activation"
    );
    driver.checkpoint(&engine);
    assert_roots(&engine, "reactivated form");
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        *engine.state()
    );
}
