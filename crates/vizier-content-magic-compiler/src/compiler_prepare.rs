//! Admission for the permanent and its separately castable prepare spell.

use crate::source::NormalizedCard;
use crate::{AbilityAst, EffectRecipient, EffectSpec};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn lower_source(kind: ProgramKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::PrepareObject)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::PrepareObject,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn enters_prepared() -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::StaticEffects {
            active_zones: vec![crate::AbilityZone::Battlefield],
            effects: vec![EffectSpec::PrepareObject {
                recipient: EffectRecipient::Source,
            }],
            duration: Some(crate::EffectDuration::WhileSource),
        },
        "static.enters_prepared",
        "prepare.object",
    )
}

pub(super) fn lower_effect(
    effect: &EffectSpec,
    ability_kind: crate::AbilityKind,
) -> Option<Program> {
    let kind = match ability_kind {
        crate::AbilityKind::Static => ProgramKind::Replacement,
        crate::AbilityKind::Triggered => ProgramKind::TriggerResolution,
        _ => ProgramKind::Resolution,
    };
    match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::RemoveDesignation {
            designation: crate::ObjectDesignation::Prepared,
            recipient: EffectRecipient::Target,
        }) => {
            let target = Register::new(0, ValueType::Target);
            let status = Register::new(1, ValueType::Int);
            Some(Program {
                version: IR_VERSION,
                continuation_version: CONTINUATION_VERSION,
                kind,
                parameters: vec![target],
                captures: Vec::new(),
                required_capabilities: BTreeSet::from([
                    Capability::TargetValidation,
                    Capability::CoreAction(ActionKind::ClearObjectStatus),
                ]),
                operations: vec![
                    Operation::ValidateTarget {
                        target,
                        target_spec: 1,
                    },
                    Operation::ConstInt {
                        out: status,
                        value: vizier_rules::ObjectStatusRemoval::Prepared.operand(),
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::ClearObjectStatus,
                        inputs: vec![target, status],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::Return,
                ],
            })
        }
        EffectSpec::PrepareObject {
            recipient: EffectRecipient::Source,
        } => Some(lower_source(kind)),
        EffectSpec::PrepareObject {
            recipient: EffectRecipient::Target,
        } => Some(crate::compiler_effects::target_action_program(
            ActionKind::PrepareObject,
            kind,
        )),
        _ => None,
    }
}

pub(super) fn validate(card: &NormalizedCard) -> Result<(), &'static str> {
    let [permanent, spell] = card.faces.as_slice() else {
        return Err("prepare layout requires a permanent face and one prepare spell face");
    };
    if permanent
        .type_line
        .card_types
        .iter()
        .any(|kind| kind == "Instant" || kind == "Sorcery")
        || !permanent.type_line.card_types.iter().any(|kind| {
            matches!(
                kind.as_str(),
                "Artifact" | "Battle" | "Creature" | "Enchantment" | "Planeswalker"
            )
        })
    {
        return Err("prepare main face must be a permanent");
    }
    if spell.type_line.card_types.len() != 1
        || !matches!(
            spell.type_line.card_types[0].as_str(),
            "Instant" | "Sorcery"
        )
    {
        return Err("prepare spell face must be an instant or sorcery");
    }
    if spell.oracle_text.trim().is_empty() {
        return Err("prepare spell face needs spell text");
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::validate;
    use crate::{CardSource, source::normalize};

    fn source(spell_type: &str) -> crate::source::NormalizedCard {
        let json = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000000722","name":"Generic Scout // Scout's Plan","layout":"prepare","card_faces":[{{"name":"Generic Scout","mana_cost":"{{1}}{{G}}","type_line":"Creature — Scout","oracle_text":"When this creature enters, it becomes prepared.","power":"2","toughness":"2"}},{{"name":"Scout's Plan","mana_cost":"{{G}}","type_line":"{spell_type}","oracle_text":"Draw a card."}}]}}"#
        );
        normalize(serde_json::from_str::<CardSource>(&json).unwrap()).unwrap()
    }

    pub(crate) fn validates_prepare_spell_role_from_layout() {
        assert_compiler_and_renderer();
        for type_line in [
            "Instant",
            "Sorcery",
            "Instant — Prepare",
            "Sorcery — Prepare",
        ] {
            assert!(validate(&source(type_line)).is_ok());
        }
        assert_eq!(
            validate(&source("Artifact — Prepare")),
            Err("prepare spell face must be an instant or sorcery")
        );
    }
    fn assert_compiler_and_renderer() {
        let rules = crate::default_ruleset().unwrap();
        for oracle in [
            "This creature enters prepared.",
            "When this creature enters, it becomes prepared.",
            "Whenever this creature attacks, it becomes prepared.",
            "At the beginning of your end step, it becomes prepared.",
            "{0}: This creature becomes prepared.",
            "{1}, {T}: Target creature becomes prepared.",
        ] {
            let encoded = serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-000000007223",
                "name":"Generic Prepared Scout", "layout":"prepare",
                "card_faces":[
                    {"name":"Generic Prepared Scout", "mana_cost":"{1}{G}", "type_line":"Creature — Scout", "oracle_text":oracle, "power":"2", "toughness":"2"},
                    {"name":"Generic Prepare Spell", "mana_cost":"{G}", "type_line":"Instant — Prepare", "oracle_text":"You gain 3 life."}
                ]
            });
            let compiled = crate::compile_oracle_fixture(&encoded.to_string(), &rules)
                .unwrap_or_else(|error| panic!("{oracle}: {error:?}"));
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            crate::catalog_ability_shapes(&catalog).unwrap_or_else(|error| {
                panic!(
                    "{oracle}: {error:?}, abilities {:?}, programs {:?}",
                    catalog.abilities, catalog.programs
                )
            });
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{oracle}: {:?}", rendered.errors);
            assert!(
                rendered.plain_text(&catalog).unwrap().contains(oracle),
                "{oracle}"
            );
        }
    }

    #[test]
    fn printed_harmonized_trio_taps_two_creatures_and_renders_both_faces() {
        let source = serde_json::json!({
            "oracle_id": "f6036065-7196-44d4-8a27-2199f0e1a03c",
            "name": "Harmonized Trio // Brainstorm", "layout": "prepare",
            "keywords": ["Prepared"],
            "card_faces": [
                {"name": "Harmonized Trio", "mana_cost": "{U}",
                 "type_line": "Creature — Merfolk Bard Wizard", "power": "1", "toughness": "1",
                 "oracle_text": "{T}, Tap two untapped creatures you control: This creature becomes prepared. (While it's prepared, you may cast a copy of its spell. Doing so unprepares it.)"},
                {"name": "Brainstorm", "mana_cost": "{U}", "type_line": "Instant",
                 "oracle_text": "Draw three cards, then put two cards from your hand on top of your library in any order."}
            ]
        });
        let rules = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &rules)
            .expect("complete printed prepared card");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| {
                ability.spec.effects.iter().any(|effect| {
                    matches!(
                        effect,
                        crate::EffectSpec::PrepareObject {
                            recipient: crate::EffectRecipient::Source
                        }
                    )
                })
            })
            .expect("source preparation activation");
        assert!(ability.spec.activation.as_ref().unwrap().taps_source);
        assert!(matches!(
            ability.spec.additional_costs.as_slice(),
            [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::TapPermanentCount { count: 2, .. }
            )]
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let renderer = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None);
        let card = &catalog.cards[0];
        let front = renderer.render_card(card.id);
        assert!(front.is_complete(), "{:?}", front.errors);
        let spell = renderer.render_face(card.id, card.faces[1]);
        assert!(spell.is_complete(), "{:?}", spell.errors);
        assert_eq!(
            spell.plain_text(&catalog).unwrap(),
            "Draw three cards, then put two cards from your hand on top of your library in any order."
        );
    }
}

#[cfg(test)]
mod unprepare_tests {
    use super::*;

    #[test]
    fn targeted_unprepare_has_one_exact_status_operand() {
        let effect = EffectSpec::Primitive(crate::EffectPrimitive::RemoveDesignation {
            designation: crate::ObjectDesignation::Prepared,
            recipient: EffectRecipient::Target,
        });
        let program = lower_effect(&effect, crate::AbilityKind::Triggered).unwrap();
        assert_eq!(program.kind, ProgramKind::TriggerResolution);
        let [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt { out, value },
            Operation::ApplyAction {
                kind,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("one validated target and status action required");
        };
        assert_eq!(*kind, ActionKind::ClearObjectStatus);
        assert_eq!(
            *value,
            vizier_rules::ObjectStatusRemoval::Prepared.operand()
        );
        assert_eq!(inputs.as_slice(), &[*target, *out]);
        let suspect = EffectSpec::Primitive(crate::EffectPrimitive::RemoveDesignation {
            designation: crate::ObjectDesignation::Suspected,
            recipient: EffectRecipient::Target,
        });
        assert!(lower_effect(&suspect, crate::AbilityKind::Triggered).is_none());
    }
}

#[cfg(all(test, feature = "oracle-grammar"))]
mod printed_tomekeeper_tests {
    #[test]
    fn printed_optional_modes_have_exact_typed_effects_and_rendering() {
        let oracle = "When this creature enters, choose up to one —\n• Target creature becomes prepared. (Only creatures with prepare spells can become prepared.)\n• Target creature becomes unprepared.";
        let source = serde_json::json!({
            "oracle_id": "08a0e845-9ef9-4de1-b9fe-4530357346ca",
            "name": "Biblioplex Tomekeeper", "layout": "normal", "mana_cost": "{4}",
            "type_line": "Artifact Creature — Construct", "power": "3", "toughness": "4",
            "oracle_text": oracle
        });
        let rules = crate::default_ruleset().unwrap();
        let mut wrong_target = source.clone();
        wrong_target["oracle_text"] = oracle
            .replace(
                "Target creature becomes unprepared.",
                "Target artifact becomes unprepared.",
            )
            .into();
        assert!(crate::compile_oracle_fixture(&wrong_target.to_string(), &rules).is_err());
        let card = crate::compile_oracle_fixture(&source.to_string(), &rules)
            .expect("complete printed optional modal trigger");
        let ability = card
            .abilities
            .iter()
            .find(|ability| ability.spec.mode_choice.is_some())
            .expect("typed mode choice");
        let choice = ability.spec.mode_choice.as_ref().unwrap();
        assert_eq!(
            (choice.minimum, choice.maximum, choice.modes.len()),
            (0, 1, 2)
        );
        assert!(matches!(
            choice.modes[0].effects.as_slice(),
            [crate::EffectSpec::PrepareObject {
                recipient: crate::EffectRecipient::Target
            }]
        ));
        assert!(matches!(
            choice.modes[1].effects.as_slice(),
            [crate::EffectSpec::Primitive(
                crate::EffectPrimitive::RemoveDesignation {
                    designation: crate::ObjectDesignation::Prepared,
                    recipient: crate::EffectRecipient::Target
                }
            )]
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle);
        let without_reminders =
            crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
        assert!(
            without_reminders.is_complete(),
            "{:?}",
            without_reminders.errors
        );
        assert!(
            !without_reminders
                .plain_text(&catalog)
                .unwrap()
                .contains("Only creatures with prepare spells")
        );
    }
}
