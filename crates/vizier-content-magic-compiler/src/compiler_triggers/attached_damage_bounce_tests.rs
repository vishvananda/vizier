use crate::oracle_node::CompilePath;
use crate::{ReminderPolicy, RulesTextRenderer};
use vizier_rules::{ActionKind, Operation, QueryKind, RegionKind};

const CLAUSE: &str = "Whenever enchanted creature deals damage to a player, return target creature that player controls to its owner's hand.";

fn source(clause: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cd04",
        "name": "Generic Damaged Player Return",
        "layout": "normal",
        "mana_cost": "{U}",
        "type_line": "Enchantment — Aura",
        "oracle_text": format!("Enchant creature\n{clause}"),
        "keywords": ["Enchant"],
    })
    .to_string()
}

pub(crate) fn attached_damage_returns_creature_of_damaged_player_and_renders() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card: crate::CardSource = serde_json::from_str(&source(CLAUSE)).unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&card, &ruleset);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.expect("aura trigger");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .expect("triggered ability");
    assert!(matches!(
        ability.spec.trigger.as_ref(),
        Some(trigger) if trigger.subject == crate::TriggerSubject::AttachedCreatureDamage
                && trigger.event == crate::TriggerEventKind::Damage
                && trigger.object_filter == Some(crate::TargetSpecPredicate::Player)
                && trigger.controller_scope == crate::TriggerControllerScope::SourceController
    ));
    assert_eq!(
        ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::CapturedDamageRecipientCreature
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::Owner,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ResolveRegion {
            kind: RegionKind::Hand,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::RelocateObject,
            ..
        }
    )));
    let [target, controller, resolving_ability] = ability.program.parameters.as_slice() else {
        panic!("unexpected parameters: {:?}", ability.program.parameters);
    };
    let owner = ability
        .program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::Query {
                out,
                kind: QueryKind::Owner,
                inputs,
            } = op
                && inputs == &[*target]
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap();
    let hand = ability
        .program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ResolveRegion {
                out,
                kind: RegionKind::Hand,
                owner: Some(player),
            } = op
                && *player == owner
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap();
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::RelocateObject, inputs, .. }
            if inputs.len() == 7 && inputs[..4] == [*target, hand, *controller, *resolving_ability])));
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    crate::catalog_ability_shapes(&catalog).expect("typed decoding");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("text"),
        format!("Enchant creature\n{CLAUSE}")
    );
}
