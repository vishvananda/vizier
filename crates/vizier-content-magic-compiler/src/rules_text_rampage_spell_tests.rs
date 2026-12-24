use vizier_rules::{DurationKind, Operation};

use crate::{AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, TargetPredicate};

fn catalog() -> DefinitionCatalog {
    let source = include_str!("../../../fixtures/cards/sets/LEG/candidates.jsonl")
        .lines()
        .find(|line| {
            serde_json::from_str::<serde_json::Value>(line).unwrap()["name"] == "Rapid Fire"
        })
        .unwrap();
    super::catalog(source)
}

fn text(catalog: &DefinitionCatalog) -> Option<String> {
    let report = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    report
        .is_complete()
        .then(|| report.plain_text(catalog).unwrap())
}

fn spell(catalog: &mut DefinitionCatalog) -> &mut AbilityDefinition {
    catalog
        .abilities
        .iter_mut()
        .find(|ability| ability.kind == AbilityKind::Spell)
        .unwrap()
}

#[test]
fn rampage_spell_node_preserves_grants_and_target() {
    let mut catalog = catalog();
    let ability = spell(&mut catalog).clone();
    assert_eq!(ability.targets.len(), 1);
    let target = &ability.targets[0];
    assert_eq!(
        (target.minimum, target.maximum, target.distinct),
        (1, 1, true)
    );
    assert_eq!(
        target.chooser,
        vizier_content_magic::TargetChooser::AbilityController
    );
    assert_eq!(
        target.predicate,
        TargetPredicate::PermanentTypes(vec![
            catalog.registries.card_types.id_for("Creature").unwrap(),
        ])
    );
    assert_eq!(ability.active_zones.zones, vec![AbilityZone::Stack]);
    assert_eq!(ability.programs.continuous.len(), 2);
    let ruleset = crate::default_ruleset().unwrap();
    let program = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    ruleset.verify(program).unwrap();
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    let grants: Vec<_> = ability
        .programs
        .continuous
        .iter()
        .map(|id| {
            let program = catalog.program(*id).unwrap();
            ruleset.verify(program).unwrap();
            crate::decode_static_operation(program).unwrap()
        })
        .collect();
    assert!(grants.iter().any(|grant| matches!(
        grant,
        crate::StaticOperation::GrantKeyword {
            target_capture: 0,
            keyword: crate::GrantedKeyword::FirstStrike
        }
    )));
    assert!(grants.iter().any(|grant| matches!(
        grant,
        crate::StaticOperation::GrantAbility {
            independent: false,
            only_if_no_rampage: true,
            ..
        }
    )));
    assert!(text(&catalog).unwrap().contains("rampage 2"));
}
