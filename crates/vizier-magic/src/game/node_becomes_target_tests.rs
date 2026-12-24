//! Source-targeting triggers observe both spells and activated abilities.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{ObjectRole, ZoneKind};
use crate::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = "00000000-0000-4000-8000-00000000c321";
const OTHER: &str = "00000000-0000-4000-8000-00000000c322";
const SPELL: &str = "00000000-0000-4000-8000-00000000c323";
const ACTIVATOR: &str = "00000000-0000-4000-8000-00000000c324";

#[test]
fn source_becomes_target_observes_spells_abilities_and_departure() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Target Witness","layout":"normal","type_line":"Creature","mana_cost":"{{0}}","power":"2","toughness":"2","oracle_text":"Whenever this creature becomes the target of a spell or ability, you gain 1 life."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Other Witness","layout":"normal","type_line":"Creature","mana_cost":"{{0}}","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Target Spell","layout":"normal","type_line":"Instant","mana_cost":"{{0}}","oracle_text":"Target creature gets +1/+1 until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Target Activator","layout":"normal","type_line":"Artifact","mana_cost":"{{0}}","oracle_text":"{{0}}: Target creature gets +1/+1 until end of turn."}}"#
        ),
        SOURCE, OTHER, SPELL, ACTIVATOR
    );
    let pack = node_fixture_pack(&source);
    for (actor, activated, target_source, departure, owner) in [
        (A, false, true, false, A),
        (B, false, true, false, A),
        (B, true, true, false, A),
        (A, false, false, false, A),
        (A, false, true, true, A),
        (A, false, true, false, B),
    ] {
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut cards = vec![
            place(
                SOURCE,
                owner,
                if owner == A {
                    ZoneKind::Battlefield
                } else {
                    ZoneKind::Hand
                },
            ),
            place(OTHER, A, ZoneKind::Battlefield),
            place(ACTIVATOR, B, ZoneKind::Battlefield),
            place(SPELL, actor, ZoneKind::Hand),
        ];
        for player in [A, B] {
            cards.extend((0..3).map(|_| place(OTHER, player, ZoneKind::Library)));
        }
        let mut engine = MagicEngine::new_puzzle(
            MatchId([133; 16]),
            [133; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        if owner == B {
            let source = object_in(&engine, Some(B), ZoneKind::Hand, SOURCE);
            let permanent = super::actions::permanent(A, engine.state.next_timestamp, false);
            super::test_support::move_to_zone(
                &mut engine,
                source,
                ZoneKind::Battlefield,
                None,
                permanent,
                899,
            );
        }
        let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
        let target = if target_source {
            source
        } else {
            object_in(&engine, None, ZoneKind::Battlefield, OTHER)
        };
        if actor == B {
            driver.commit(&mut engine, A, MagicCommand::PassPriority);
        }
        if activated {
            let activator = object_in(&engine, None, ZoneKind::Battlefield, ACTIVATOR);
            let outcome = driver.submit(
                &mut engine,
                actor,
                MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source: activator,
                        ability_ordinal: 0,
                    },
                },
                String::new(),
            );
            let MagicOutcome::Suspended(decision) = outcome else {
                panic!("target choice: {outcome:?}")
            };
            driver.commit(
                &mut engine,
                actor,
                decision.choose_single(Target::Object(target)).unwrap(),
            );
        } else {
            let spell = object_in(&engine, Some(actor), ZoneKind::Hand, SPELL);
            driver.cast_target(&mut engine, actor, spell, Target::Object(target));
        }
        assert_eq!(
            engine.stack_objects().len(),
            if target_source { 2 } else { 1 }
        );
        if departure {
            super::test_support::move_to_zone(
                &mut engine,
                source,
                ZoneKind::Graveyard,
                Some(A),
                ObjectRole::ZoneCard,
                900,
            );
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        if target_source {
            driver.resolve(&mut engine);
            assert_eq!(engine.player(A).unwrap().life.get(), 21);
        } else {
            assert_eq!(engine.player(A).unwrap().life.get(), 20);
        }
        assert_recipient_roots(&engine);
    }
}
