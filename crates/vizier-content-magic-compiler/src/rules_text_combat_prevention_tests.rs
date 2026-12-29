//! Source-blind rendering controls for optional combat damage.
use super::*;
use crate::compile_oracle_fixture;
use vizier_content_magic::attached_combat_power_damage_program::{
    self as combat_program, CombatDamageAmount,
};
use vizier_rules::Operation;

// The exact source supplied for the printed card, including its actual identity.
const ZEALOT: &str = r#"{"id":"3a2a2740-68cb-48c9-9716-081d369075e0","oracle_id":"4107d0e3-608b-4024-b433-40c5d8b63549","name":"Zealot il-Vec","original_set_codes":[],"layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Human Rebel","oracle_text":"Shadow (This creature can block or be blocked by only creatures with shadow.)\nWhenever this creature attacks and isn't blocked, you may have it deal 1 damage to target creature. If you do, prevent all combat damage this creature would deal this turn.","power":"1","toughness":"1","loyalty":null,"defense":null,"keywords":["Shadow"],"produced_mana":null,"colors":["W"],"color_identity":["W"],"color_indicator":null,"games":["paper","mtgo"],"set":"tsp","collector_number":"47","scryfall_uri":"https://scryfall.com/card/tsp/47/zealot-il-vec?utm_source=api","all_parts":[],"card_faces":[]}"#;
const CLAUSE: &str = "Whenever this creature attacks and isn't blocked, you may have it deal 1 damage to target creature. If you do, prevent all combat damage this creature would deal this turn.";

fn text(catalog: &crate::DefinitionCatalog) -> Option<String> {
    let report =
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    report
        .is_complete()
        .then(|| report.plain_text(catalog).unwrap())
}

fn source_blind_catalog() -> crate::DefinitionCatalog {
    let rules = default_ruleset().unwrap();
    let mut card = compile_oracle_fixture(ZEALOT, &rules).unwrap();
    let ability = card
        .abilities
        .iter_mut()
        .find(|a| combat_program::decode_source_combat_prevention(&a.program).is_some())
        .expect("source-prevention ability");
    ability.display = None;
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap()
}

fn ability(catalog: &mut crate::DefinitionCatalog) -> &mut crate::AbilityDefinition {
    catalog
        .abilities
        .iter_mut()
        .find(|a| {
            a.trigger
                .as_ref()
                .is_some_and(|t| t.event == crate::TriggerEventKind::AttackerUnblocked)
        })
        .unwrap()
}

fn resolution(catalog: &mut crate::DefinitionCatalog) -> &mut vizier_rules::Program {
    let id = ability(catalog).programs.resolution.unwrap();
    &mut catalog.programs[usize::try_from(id.index()).unwrap()]
}

#[test]
fn printed_zealot_and_source_blind_render_survive_codec() {
    let rules = default_ruleset().unwrap();
    let card = compile_oracle_fixture(ZEALOT, &rules).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(ZEALOT, &evidence).unwrap();
    let pack = load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
    let printed = text(&pack.catalog).unwrap();
    assert!(printed.contains(CLAUSE), "{printed}");
    let catalog = source_blind_catalog();
    let rendered = text(&catalog).unwrap();
    assert!(rendered.contains(CLAUSE), "{rendered}");
    assert!(!rendered.contains("assigns no combat damage"));
}

#[test]
fn prevention_decoder_distinguishes_amount_assignment_and_tampering() {
    for amount in [1, 7] {
        let program = combat_program::prevent_source_combat_damage_after(amount);
        assert_eq!(
            combat_program::decode_source_combat_prevention(&program),
            Some(amount)
        );
        assert_eq!(combat_program::decode(&program), None);
        let mut catalog = source_blind_catalog();
        *resolution(&mut catalog) = program;
        let rendered = text(&catalog).unwrap();
        assert!(
            rendered.contains(&format!("deal {amount} damage")),
            "{rendered}"
        );
        assert!(rendered.contains("prevent all combat damage this creature would deal this turn"));
    }
    for amount in [0, -1] {
        assert_eq!(
            combat_program::decode_source_combat_prevention(
                &combat_program::prevent_source_combat_damage_after(amount)
            ),
            None
        );
    }
    let assignment = combat_program::for_amount(CombatDamageAmount::Fixed(1));
    assert_eq!(
        combat_program::decode(&assignment),
        Some(CombatDamageAmount::Fixed(1))
    );
    assert_eq!(
        combat_program::decode_source_combat_prevention(&assignment),
        None
    );
    let mut wrong = combat_program::prevent_source_combat_damage_after(1);
    let Operation::ConstBool { value, .. } = &mut wrong.operations[3] else {
        panic!("marker")
    };
    *value = false;
    assert_eq!(
        combat_program::decode_source_combat_prevention(&wrong),
        None
    );
    let mut wrong = combat_program::prevent_source_combat_damage_after(1);
    let Operation::ForEach { operations, .. } = &mut wrong.operations[5] else {
        panic!("loop")
    };
    operations.swap(0, 2);
    assert_eq!(
        combat_program::decode_source_combat_prevention(&wrong),
        None
    );
}

#[test]
fn existing_assignment_renderer_remains_distinct_from_prevention() {
    let rules = default_ruleset().unwrap();
    let mut card = compile_oracle_fixture(ZEALOT, &rules).unwrap();
    let a = card
        .abilities
        .iter_mut()
        .find(|a| combat_program::decode_source_combat_prevention(&a.program).is_some())
        .unwrap();
    // Exercise the already-registered generic assignment renderer with the
    // prior typed program; no new mechanic or card adapter is introduced.
    a.display = None;
    a.program = combat_program::for_amount(CombatDamageAmount::Fixed(1));
    "combat.unblocked_optional_damage_prevention".clone_into(&mut a.mechanic_id);
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let mut catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered = text(&catalog).unwrap();
    assert!(rendered.contains("If you do, this creature assigns no combat damage this turn."));
    assert!(!rendered.contains("prevent all combat damage"));
    resolution(&mut catalog).operations.pop();
    assert!(text(&catalog).is_none());
}

#[test]
fn source_prevention_refuses_wrong_trigger_target_and_optional_metadata() {
    let original = source_blind_catalog();
    for change in 0..8 {
        let mut catalog = original.clone();
        let a = ability(&mut catalog);
        match change {
            0 => {
                a.traits.remove(&crate::AbilityTrait::OptionalResolution);
            }
            1 => a.trigger.as_mut().unwrap().event = crate::TriggerEventKind::BecomesBlocked,
            2 => a.trigger.as_mut().unwrap().subject = crate::TriggerSubject::AttachedObject,
            3 => a.targets[0].minimum = 0,
            4 => {
                a.targets[0].chooser =
                    vizier_content_magic::TargetChooser::OpponentChosenByAbilityController;
            }
            5 => a.targets[0].predicate = crate::TargetPredicate::Any,
            6 => a.active_zones.zones.push(crate::AbilityZone::Graveyard),
            7 => a.programs.condition = a.programs.resolution,
            _ => unreachable!(),
        }
        assert!(text(&catalog).is_none(), "mutation {change}");
    }
    let mut catalog = original;
    let Operation::ConstBool { value, .. } = &mut resolution(&mut catalog).operations[3] else {
        panic!("marker");
    };
    *value = false;
    assert!(text(&catalog).is_none(), "altered prevention program");
}

#[test]
fn unrelated_printed_render_and_bad_program_remain_distinct() {
    let source = r#"{"oracle_id":"f973daa7-241e-4eb7-9d98-9ea7557caa3a","name":"Laccolith Grunt","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Beast","oracle_text":"Whenever this creature becomes blocked, you may have it deal damage equal to its power to target creature. If you do, this creature assigns no combat damage this turn.","power":"2","toughness":"2"}"#;
    let rules = default_ruleset().unwrap();
    let card = compile_oracle_fixture(source, &rules).unwrap();
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered = text(&catalog).unwrap();
    assert!(rendered.contains("assigns no combat damage this turn"));
    assert!(!rendered.contains("prevent all combat damage"));
    let mut wrong = combat_program::for_amount(CombatDamageAmount::Fixed(1));
    wrong.operations.pop();
    assert_eq!(combat_program::decode(&wrong), None);
    assert_eq!(
        combat_program::decode_source_combat_prevention(&wrong),
        None
    );
}
