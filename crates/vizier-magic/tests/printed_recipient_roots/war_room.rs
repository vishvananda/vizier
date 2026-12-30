//! War Room's commander color-identity payment in recipient roots.
use crate::common::{issued, issued_payment, region, view_roundtrip_and_root, wire_pack};
use crate::created_tokens::tap_exact;
use crate::knight::{object_in, resolve, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{
    DesignationOccurrenceId, MagicState, ManaKind, Timestamp, ZoneKind, commander,
};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard,
    PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const WAR: &str = "71c52bf5-2a5d-488e-8b15-7ef290e4b77d";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const AKIRI: &str = "3e0a0276-b640-41c7-95bd-ba3067f5c911";
const TYMNA: &str = "d15642e4-e61c-4d29-af48-de837991245e";
const SOURCE: &str = r#"{"id":"0775b4be-881c-4832-8954-d961064315b6","oracle_id":"71c52bf5-2a5d-488e-8b15-7ef290e4b77d","name":"War Room","original_set_codes":[],"layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}.\n{3}, {T}, Pay life equal to the number of colors in your commanders' color identity: Draw a card.","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":["C"],"colors":[],"color_identity":[],"color_indicator":null,"games":["paper","mtgo"],"set":"soc","collector_number":"422","scryfall_uri":"https://scryfall.com/card/soc/422/war-room?utm_source=api","all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","original_set_codes":["LEA"],"layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":["G"],"colors":[],"color_identity":["G"],"color_indicator":null,"games":["paper"],"set":"TSP","collector_number":"298","scryfall_uri":null,"all_parts":[{"id":"2e781bfd-f8cb-4d20-b977-4359f3a21311","component":"combo_piece","name":"Forest","type_line":"Basic Land — Forest","uri":"https://api.scryfall.com/cards/2e781bfd-f8cb-4d20-b977-4359f3a21311"},{"id":"aed8ae06-ae54-4a16-8830-6547164ce6ae","component":"combo_piece","name":"Gilt-Leaf Alchemist","type_line":"Creature — Elf Druid","uri":"https://api.scryfall.com/cards/aed8ae06-ae54-4a16-8830-6547164ce6ae"}],"card_faces":[]}
{"id":null,"oracle_id":"3e0a0276-b640-41c7-95bd-ba3067f5c911","name":"Akiri, Line-Slinger","original_set_codes":["C16"],"layout":"normal","mana_cost":"{R}{W}","type_line":"Legendary Creature — Kor Soldier Ally","oracle_text":"First strike, vigilance\nAkiri gets +1/+0 for each artifact you control.\nPartner (You can have two commanders if both have partner.)","power":"0","toughness":"3","loyalty":null,"defense":null,"keywords":["Vigilance","First strike","Partner"],"produced_mana":null,"colors":["R","W"],"color_identity":["R","W"],"color_indicator":null,"games":["paper"],"set":"C16","collector_number":"26","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"d15642e4-e61c-4d29-af48-de837991245e","name":"Tymna the Weaver","original_set_codes":["C16"],"layout":"normal","mana_cost":"{1}{W}{B}","type_line":"Legendary Creature — Human Cleric","oracle_text":"Lifelink\nAt the beginning of each of your postcombat main phases, you may pay X life, where X is the number of opponents that were dealt combat damage this turn. If you do, draw X cards.\nPartner (You can have two commanders if both have partner.)","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":["Lifelink","Partner"],"produced_mana":null,"colors":["B","W"],"color_identity":["B","W"],"color_indicator":null,"games":["paper"],"set":"C16","collector_number":"48","scryfall_uri":null,"all_parts":[],"card_faces":[]}
"#;

fn fixture(commanders: &[&str]) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![(WAR, A, ZoneKind::Battlefield)];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 3));
    for oracle in commanders {
        rows.push((*oracle, A, ZoneKind::Battlefield));
    }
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
    let game = MagicEngine::new_puzzle(
        MatchId([229; 16]),
        [229; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    // Establish printed physical commanders in the authored scenario using
    // the same designation planner as the compliance fixture constructor.
    let mut engine_record = game.serialization_record();
    let mut state_record = engine_record.state.serialization_record();
    for oracle in commanders {
        let object = object_in(&game, None, ZoneKind::Battlefield, oracle);
        let component = state_record
            .objects()
            .get(object)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .components()[0];
        let card = state_record.components.get(component).unwrap();
        let designations = commander::plan_designation(
            card,
            A,
            DesignationOccurrenceId(u64::from(component.index()) + 1),
            Timestamp(0),
        )
        .unwrap();
        state_record
            .components
            .get_mut(component)
            .unwrap()
            .designations = designations;
    }
    let state = MagicState::from_serialization_record(state_record);
    engine_record.state = state.clone();
    engine_record.initial_state = state;
    MagicEngine::from_serialization_record(game.card_pack().clone(), engine_record).unwrap()
}

fn paired(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "War Room", stage);
    }
}

#[test]
fn printed_war_room_mana_and_life_cost_from_independent_roots() {
    for (commanders, life_cost) in [(&[][..], 0), (&[AKIRI][..], 2), (&[AKIRI, TYMNA][..], 3)] {
        let original = fixture(commanders);
        paired(&original, "before activation");
        for viewer in [A, B] {
            let mut mana = root(&original, viewer).expect("independent mana root");
            let mut mana_id = 1000 + u64::from(viewer.0) * 100;
            let source = object_in(&mana, None, ZoneKind::Battlefield, WAR);
            let command = MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    counters_removed: None,
                    sacrifice: None,
                },
            };
            assert!(matches!(
                issued(&mut mana, &mut mana_id, A, &command),
                MagicOutcome::Committed(_)
            ));
            assert_eq!(
                mana.state().root_instance().players[&A]
                    .mana
                    .iter()
                    .filter(|unit| unit.kind == ManaKind::Colorless)
                    .map(|unit| unit.amount.get())
                    .sum::<i64>(),
                1
            );
            paired(&mana, "mana produced");
            let mut draw = root(&original, viewer).expect("independent draw root");
            let mut id = 3000 + u64::from(viewer.0) * 100;
            let hand_before = region(&draw, A, ZoneKind::Hand).len();
            tap_exact(&mut draw, &mut id, A, FOREST, 3);
            let source = object_in(&draw, None, ZoneKind::Battlefield, WAR);
            let command = MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 1,
                },
            };
            let out = issued(&mut draw, &mut id, A, &command);
            if let MagicOutcome::SuspendedPayment(payment) = out {
                view_roundtrip_and_root(&draw, A, "War Room", "payment");
                id = draw.pending_command_id().unwrap().0;
                assert!(matches!(
                    issued_payment(&mut draw, &payment, ClientCommandId(id)),
                    MagicOutcome::Committed(_)
                ));
                id += 1;
            } else {
                assert!(
                    matches!(out, MagicOutcome::Committed(_)),
                    "activation: {out:?}"
                );
            }
            assert_eq!(
                draw.state().root_instance().players[&A].life.get(),
                20 - life_cost
            );
            assert_eq!(draw.state().root_instance().players[&B].life.get(), 20);
            paired(&draw, "paid before resolution");
            resolve(&mut draw, &mut id);
            assert_eq!(region(&draw, A, ZoneKind::Hand).len(), hand_before + 1);
            paired(&draw, "draw resolved");
        }
    }
}
