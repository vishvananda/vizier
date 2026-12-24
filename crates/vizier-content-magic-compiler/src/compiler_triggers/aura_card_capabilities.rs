//! Typed trigger forms shared by counter-bearing and combat Auras.

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        CounterKind, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerStep,
        TriggerSubject,
    };

    fn assert_attached_counter_upkeep_damage(ability: &crate::CompiledAbility) {
        use vizier_rules::{Operation, ProposalKind, QueryKind};
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, TriggerEventKind::StepOrPhase);
        assert_eq!(trigger.step, Some(TriggerStep::Upkeep));
        assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
        assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
        let [player] = ability.program.parameters.as_slice() else {
            panic!("upkeep player")
        };
        assert!(matches!(ability.program.operations.as_slice(), [
            Operation::ConstInt { value, out: kind },
            Operation::Query { kind: QueryKind::ResolvingSourceCounterCount, inputs, out: count },
            Operation::ProposeEvent { kind: ProposalKind::Damage, inputs: damage },
            Operation::Return,
        ] if *value == CounterKind::Infection.runtime_tag()
            && inputs == &[*kind] && damage == &[*player, *count]));
    }

    fn assert_attached_death_damage_from_source_counter_count(ability: &crate::CompiledAbility) {
        use vizier_rules::{Operation, ProposalKind, QueryKind, ValueType};
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, TriggerEventKind::ZoneChange);
        assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
        assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(ability.spec.targets[0].predicate, TargetSpecPredicate::Any);
        let target = *ability
            .program
            .parameters
            .iter()
            .find(|parameter| parameter.value_type == ValueType::Target)
            .expect("damage target");
        let operations = &ability.program.operations;
        let kind = operations
            .iter()
            .find_map(|op| match op {
                Operation::ConstInt { value, out } if *value == CounterKind::Fuse.runtime_tag() => {
                    Some(*out)
                }
                _ => None,
            })
            .expect("fuse counter kind");
        let count = operations
            .iter()
            .find_map(|op| match op {
                Operation::Query {
                    kind: QueryKind::ObjectReferenceCounterCount,
                    inputs,
                    out,
                } if matches!(inputs.as_slice(), [object, counter]
                    if object.value_type == ValueType::Object
                        && ability.program.parameters.contains(object) && *counter == kind) =>
                {
                    Some(*out)
                }
                _ => None,
            })
            .expect("source fuse counter count");
        assert!(operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { kind: ProposalKind::Damage, inputs }
                if inputs == &[target, count])));
    }

    fn assert_attached_combat_damage_optional_tapped_land_search(ability: &crate::CompiledAbility) {
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, TriggerEventKind::Damage);
        assert_eq!(
            trigger.subject,
            TriggerSubject::AttachedCombatDamageRecipient
        );
        assert_eq!(trigger.object_filter, Some(TargetSpecPredicate::Player));
        assert_eq!(
            vizier_content_magic::optional_basic_land_search::tapped(&ability.program),
            Some(true)
        );
    }

    fn assert_attached_death_fixed_damage_to_creature_controller(ability: &crate::CompiledAbility) {
        use vizier_rules::{Operation, ProposalKind, QueryKind};
        assert!(crate::catalog_builder::display::is_node_lowered(ability));
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
        assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
        assert_eq!(
            ability.trigger_captures.as_deref(),
            Some([crate::TriggerCapture::ZoneChangePredecessor].as_slice())
        );
        assert!(
            matches!(ability.program.operations.as_slice(), [
            Operation::Query { kind: QueryKind::Controller, inputs: objects, out: player },
            Operation::AsTarget { input, out: target },
            Operation::ConstInt { value: 3, out: amount },
            Operation::ProposeEvent { kind: ProposalKind::Damage, inputs },
            Operation::Return,
        ] if objects == &[ability.program.parameters[0]] && player == input && inputs == &[*target, *amount]),
            "{:?}",
            ability.program
        );
    }

    pub(crate) fn assigned_aura_trigger_cards_compile_from_oracle_text() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let cases: [(_, _, _, _, _, _, fn(&crate::CompiledAbility)); 4] = [
            (
                "00000000-0000-4000-8000-000000000186",
                "Incendiary",
                "{R}",
                vec!["R"],
                "Enchant creature\nAt the beginning of your upkeep, you may put a fuse counter on this Aura.\nWhen enchanted creature dies, this Aura deals X damage to any target, where X is the number of fuse counters on this Aura.",
                (TriggerEventKind::ZoneChange, TriggerSubject::AttachedObject),
                assert_attached_death_damage_from_source_counter_count,
            ),
            (
                "00000000-0000-4000-8000-000000000187",
                "Festering Wound",
                "{1}{B}",
                vec!["B"],
                "Enchant creature\nAt the beginning of your upkeep, you may put an infection counter on this Aura.\nAt the beginning of the upkeep of enchanted creature's controller, this Aura deals X damage to that player, where X is the number of infection counters on this Aura.",
                (
                    TriggerEventKind::StepOrPhase,
                    TriggerSubject::AttachedObject,
                ),
                assert_attached_counter_upkeep_damage,
            ),
            (
                "00000000-0000-4000-8000-000000000188",
                "Impending Doom",
                "{2}{R}",
                vec!["R"],
                "Enchant creature\nEnchanted creature gets +3/+3 and attacks each combat if able.\nWhen enchanted creature dies, this Aura deals 3 damage to that creature's controller.",
                (TriggerEventKind::ZoneChange, TriggerSubject::AttachedObject),
                assert_attached_death_fixed_damage_to_creature_controller,
            ),
            (
                "e48d3de9-a5e0-4a69-8377-9e3ad5fc5b77",
                "One with Nature",
                "{G}",
                vec!["G"],
                "Enchant creature\nWhenever enchanted creature deals combat damage to a player, you may search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.",
                (
                    TriggerEventKind::Damage,
                    TriggerSubject::AttachedCombatDamageRecipient,
                ),
                assert_attached_combat_damage_optional_tapped_land_search,
            ),
        ];
        for (oracle_id, name, mana_cost, colors, oracle_text, (event, subject), check) in cases {
            let source = serde_json::json!({
                "oracle_id": oracle_id,
                "name": name,
                "layout": "normal",
                "mana_cost": mana_cost,
                "type_line": "Enchantment — Aura",
                "oracle_text": oracle_text,
                "colors": colors,
                "keywords": ["Enchant"]
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &ruleset)
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let ability =
                compiled
                    .abilities
                    .iter()
                    .find(|ability| {
                        ability.spec.trigger.as_ref().is_some_and(|trigger| {
                            trigger.event == event && trigger.subject == subject
                        })
                    })
                    .unwrap_or_else(|| panic!("{name}: missing trigger {event:?} {subject:?}"));
            check(ability);
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .unwrap_or_else(|error| panic!("{name} link: {error:?}"));
            let catalog = crate::build_catalog(vec![compiled], &linked)
                .unwrap_or_else(|error| panic!("{name} catalog: {error:?}"));
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
            assert_eq!(
                crate::normalize_oracle_for_comparison(
                    &rendered.plain_text(&catalog).expect("rules text"),
                    &[]
                ),
                crate::normalize_oracle_for_comparison(oracle_text, &[]),
                "{name} rules text"
            );
        }
    }
}
