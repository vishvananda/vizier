//! Oracle syntax for goad's captured creature requirement.

#[cfg(test)]
use crate::{PermanentType, TargetSpecPredicate};

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::ObjectPredicate;

    pub(crate) fn goad_oracle_compiles_and_renders_from_typed_rule() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let sources = [
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009701","name":"Generic Goad","layout":"normal","mana_cost":"{R}","type_line":"Sorcery","oracle_text":"Goad target creature."}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009702","name":"Generic Kobold","layout":"normal","mana_cost":"{R}","type_line":"Creature — Kobold","oracle_text":"Whenever this creature attacks, goad target creature an opponent controls.","power":"1","toughness":"1"}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009703","name":"Generic Mass Goad","layout":"normal","mana_cost":"{3}{R}","type_line":"Sorcery","oracle_text":"Goad all creatures you don't control."}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009704","name":"Generic Optional Goad","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Homunculus","oracle_text":"When this creature enters, you may goad target creature.","power":"1","toughness":"1"}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009705","name":"Generic Goad Group","layout":"normal","mana_cost":"{2}{R}","type_line":"Sorcery","oracle_text":"Up to three target creatures can't block this turn. Goad them."}"#,
            r#"{"oracle_id":"9b084cd4-cc21-4f3a-9ac5-1e1160a31aa6","name":"Disrupt Decorum","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Sorcery","oracle_text":"Goad all creatures you don't control. (Until your next turn, those creatures attack each combat if able and attack a player other than you if able.)","keywords":["Goad"]}"#,
            r#"{"oracle_id":"146de263-fece-4a00-ab67-35dc934165d8","name":"Jeering Homunculus","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Homunculus","oracle_text":"When this creature enters, you may goad target creature. (Until your next turn, that creature attacks each combat if able and attacks a player other than you if able.)","power":"0","toughness":"4","keywords":["Goad"]}"#,
            r#"{"oracle_id":"46f1618d-9c95-4a4b-9a20-7c378b811849","name":"Coronation of Chaos","layout":"normal","mana_cost":"{2}{R}","type_line":"Sorcery","oracle_text":"Up to three target creatures can't block this turn. Goad them. (Until your next turn, those creatures attack each combat if able and attack a player other than you if able.)","keywords":["Goad"]}"#,
            r#"{"oracle_id":"604c581e-c1ba-417c-b9de-182192cc85cb","name":"Taunting Kobold","layout":"normal","mana_cost":"{R}","type_line":"Creature — Kobold","oracle_text":"Haste\nWhenever this creature attacks, goad target creature an opponent controls. (Until your next turn, that creature attacks each combat if able and attacks a player other than you if able.)","power":"0","toughness":"1","keywords":["Goad","Haste"]}"#,
        ];
        let cards: Vec<_> = sources
            .into_iter()
            .map(|source| crate::compile_json_line(source, &ruleset).expect("goad compiles"))
            .collect();
        assert_eq!(
            cards[0].abilities[0].spec.targets[0].predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        );
        // The target predicate reads the goading ability's controller.
        assert_eq!(
            cards[1].abilities[0].spec.targets[0].predicate,
            TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: ObjectPredicate::All(vec![
                    ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                    ObjectPredicate::ControlledByOpponentOf(0),
                ]),
                inputs: vec![crate::TargetSpecPredicateInput::Controller],
            }
        );
        let catalog = crate::compile_catalog(
            &ruleset,
            cards,
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .expect("goad renders")
        .catalog;
        for card in &catalog.cards {
            let rendered = vizier_content_magic::RulesTextRenderer::new(
                &catalog,
                vizier_content_magic::ReminderPolicy::None,
            )
            .render_card(card.id);
            assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
        }
    }
}
