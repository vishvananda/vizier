use crate::{PermanentType, TargetSpecPredicate};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ae02",
        "name": "Generic Vehicle Aura", "layout": "normal",
        "type_line": "Enchantment — Aura", "oracle_text": text,
        "keywords": ["Enchant"]
    })
    .to_string()
}

#[test]
fn creature_or_vehicle_lowers_to_type_or_subtype_union() {
    let rules = crate::default_ruleset().unwrap();
    for text in ["Enchant creature or Vehicle", "Enchant Vehicle or creature"] {
        let compiled = crate::compile_json_line(&source(text), &rules).unwrap();
        let node = &compiled.abilities[0];
        assert!(node.display.is_some());
        let expected = vec![
            vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
            vizier_rules::ObjectPredicate::Subtype(0),
        ];
        assert_eq!(
            node.spec.targets[0].predicate,
            TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::Any(expected),
                inputs: vec![crate::TargetSpecPredicateInput::Subtype(
                    "Vehicle".to_owned()
                )],
            }
        );
    }
}

#[test]
fn creature_or_vehicle_applies_controller_filters_to_both_alternatives() {
    use crate::TargetSpecPredicateInput as Input;
    use vizier_rules::ObjectPredicate as P;
    let rules = crate::default_ruleset().unwrap();
    assert!(crate::compile_json_line(&source("Enchant creature or Vehicle card"), &rules).is_err());
    // In the node predicate the controller restriction applies to both
    // alternatives, even when only the second names a subtype.
    for (relation, opponent) in [("you control", false), ("an opponent controls", true)] {
        let text = format!("Enchant creature or Vehicle {relation}");
        let compiled = crate::compile_json_line(&source(&text), &rules).expect(&text);
        let target = &compiled.abilities[0].spec.targets[0].predicate;
        let TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: P::All(parts),
            inputs,
        } = target
        else {
            panic!("{target:?}")
        };
        let index =
            |value| u16::try_from(inputs.iter().position(|i| *i == value).unwrap()).unwrap();
        let controller = index(Input::Controller);
        assert_eq!((inputs.len(), parts.len()), (2, 2));
        assert!(parts.contains(&P::Any(vec![
            P::CardTypes(PermanentType::Creature.runtime_bit()),
            P::Subtype(index(Input::Subtype("Vehicle".to_owned())))
        ])));
        let required = if opponent {
            P::ControlledByOpponentOf(controller)
        } else {
            P::ControlledBy(controller)
        };
        assert!(parts.contains(&required));
    }
}

#[test]
fn creature_or_vehicle_roundtrips_and_renders_with_attached_modifier() {
    let text = "Flash\nEnchant creature or Vehicle\nEnchanted creature gets -3/-0.";
    let source = source(text);
    let rules = crate::default_ruleset().unwrap();
    let compiled = crate::compile_json_line(&source, &rules).unwrap();
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&loaded.catalog).unwrap(), text);
}
