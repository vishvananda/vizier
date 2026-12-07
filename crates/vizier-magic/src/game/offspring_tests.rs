//! Announcement, entry, and copy characteristics are checked across checkpoints.
use super::{
    MagicCommand, MagicEngine, MagicOutcome,
    test_support::{Driver, object_in},
};
use crate::{
    CardPack,
    state::{ModeId, ObjectRole, OffspringCost, ZoneKind},
};
use vizier_core::{MatchId, PlayerId};

pub(super) fn paid_and_unpaid_entry_copy_preserves_abilities_and_base_stats() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007175","name":"Generic Offspring Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Robot","oracle_text":"Offspring {0}\nVigilance","power":"4","toughness":"3","keywords":["Offspring","Vigilance"]}"#;
    for offspring in [OffspringCost::Paid, OffspringCost::Unpaid] {
        let pack = CardPack::from_json_lines(source).unwrap();
        let card = pack
            .id_for_oracle("00000000-0000-4000-8000-000000007175")
            .unwrap();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"offspring-test01"),
            [41; 32],
            pack,
            [(PlayerId(1), vec![card; 20]), (PlayerId(2), vec![card; 20])],
            2,
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let object = object_in(
            &engine,
            Some(PlayerId(1)),
            ZoneKind::Hand,
            "00000000-0000-4000-8000-000000007175",
        );
        let meta = driver.meta(&engine, PlayerId(1));
        let MagicOutcome::SuspendedModes(decision) =
            engine.submit(meta, MagicCommand::CastSpell { object })
        else {
            panic!("offspring choice");
        };
        driver.checkpoint(&engine);
        recipient_roots(&engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            decision
                .choose_modes(vec![ModeId(if offspring == OffspringCost::Paid {
                    2
                } else {
                    1
                })])
                .unwrap(),
        );
        let ObjectRole::Spell(spell) = &engine
            .state
            .active_object(engine.stack_objects()[0])
            .unwrap()
            .role
        else {
            panic!("spell");
        };
        assert_eq!(spell.choices.offspring, offspring);
        driver.checkpoint(&engine);
        recipient_roots(&engine);
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        if offspring == OffspringCost::Paid {
            assert_eq!(engine.stack_objects().len(), 1);
            driver.checkpoint(&engine);
            recipient_roots(&engine);
            driver.resolve(&mut engine);
        }
        let objects = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        assert_eq!(
            objects.len(),
            if offspring == OffspringCost::Paid {
                2
            } else {
                1
            }
        );
        let mut stats = objects
            .iter()
            .map(|id| {
                let values = engine.rules_query().current_characteristics(*id).unwrap();
                assert_eq!(values.abilities.len(), 1);
                assert_eq!(values.keywords.len(), 1);
                (values.power.unwrap().get(), values.toughness.unwrap().get())
            })
            .collect::<Vec<_>>();
        stats.sort_unstable();
        assert_eq!(
            stats,
            if offspring == OffspringCost::Paid {
                vec![(1, 1), (4, 3)]
            } else {
                vec![(4, 3)]
            }
        );
        driver.checkpoint(&engine);
        recipient_roots(&engine);
    }
}

fn recipient_roots(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("offspring recipient graph");
        let hypothesis = super::test_support::recipient_truth(engine, &graph);
        let result = MagicEngine::from_semantic_graph(
            MatchId([91; 16]),
            [91; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis,
        );
        if graph.pending && graph.pending_modes.is_none() {
            assert_eq!(
                result.err(),
                Some(crate::SimulationError::IncompleteKnowledge)
            );
            continue;
        }
        let root = result.unwrap_or_else(|error| {
            panic!(
                "offspring independent root for {viewer:?}, pending {}: {error:?}",
                graph.pending
            )
        });
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
}
