//! CR 701.47: amass a named kind of Army.

use std::collections::BTreeSet;

use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

use crate::{
    AbilityKind, EffectSpec, ManaColor, PermanentType, ResolutionObjectChoiceSpec,
    TargetSpecControllerRelation, TargetSpecOwnerRelation, TargetSpecPredicate, TokenSpec,
    TriggerPlayer,
};

pub(super) fn amass(subtype: &str, amount: u16) -> EffectSpec {
    EffectSpec::Amass {
        subtype: subtype.to_owned(),
        amount,
        token: TokenSpec {
            mana_cost: None,
            entry_mode: crate::TokenEntryMode::Standard,
            transform_into: None,
            name: format!("{subtype} Army Token"),
            copy_target: false,
            colors: vec![ManaColor::Black],
            supertypes: Vec::new(),
            permanent_types: vec![PermanentType::Creature],
            subtypes: vec!["Army".to_owned(), subtype.to_owned()],
            power: 0,
            toughness: 0,
            loyalty: None,
            keywords: Vec::new(),
            abilities: Vec::new(),
            abilities_as_sentence: false,
            ability_identities: std::collections::BTreeMap::default(),
            self_reference_is_creature: false,
            copy_changes: Vec::new(),
            named_card: false,
            size_at_creation: [false; 2],
        },
    }
}

pub(super) fn resolution_choice() -> ResolutionObjectChoiceSpec {
    ResolutionObjectChoiceSpec {
        predicate: TargetSpecPredicate::PermanentCharacteristics {
            required_types: vec![PermanentType::Creature],
            required_supertypes: Vec::new(),
            required_subtypes: vec!["Army".to_owned()],
            required_keywords: Vec::new(),
            required_colors: Vec::new(),
            excluded_types: Vec::new(),
            excluded_colors: Vec::new(),
            excluded_supertypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            controller: TargetSpecControllerRelation::SourceController,
            owner: TargetSpecOwnerRelation::Any,
            nontoken: false,
            attacking: None,
            exclude_source: false,
            comparisons: Vec::new(),
        },
        source_player: TriggerPlayer::AbilityController,
        chooser: TriggerPlayer::AbilityController,
        minimum: 1,
        maximum: 1,
        reveal: false,
    }
}

pub(super) fn lower_composed(spec: &crate::AbilitySpec) -> Option<Program> {
    if let Some(program) = crate::compiler_amass_composed::lower_program(spec) {
        return Some(program);
    }
    let [
        EffectSpec::CounterTarget(crate::EffectRecipient::Target),
        EffectSpec::Amass {
            subtype, amount, ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(program(subtype, *amount, spec.kind, true))
}

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Amass {
        subtype, amount, ..
    } = effect
    else {
        return None;
    };
    Some(program(subtype, *amount, kind, false))
}

fn program(subtype: &str, amount: u16, ability_kind: AbilityKind, counter_spell: bool) -> Program {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(u16::from(counter_spell), ValueType::Player);
    let number = Register::new(player.index + 1, ValueType::Int);
    let army_type = Register::new(player.index + 2, ValueType::Subtype);
    let mut operations = Vec::new();
    let mut capabilities = BTreeSet::from([Capability::CoreAction(ActionKind::Amass)]);
    if counter_spell {
        capabilities.insert(Capability::TargetValidation);
        capabilities.insert(Capability::CoreAction(ActionKind::CounterStackObject));
        operations.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
        operations.push(Operation::ApplyAction {
            kind: ActionKind::CounterStackObject,
            inputs: vec![target],
            continuation_slot: None,
            item_bound: 1,
        });
    }
    operations.extend([
        Operation::ConstInt {
            out: number,
            value: i64::from(amount),
        },
        Operation::ConstSubtype {
            out: army_type,
            value: subtype.to_owned(),
        },
        Operation::ApplyAction {
            kind: ActionKind::Amass,
            inputs: vec![player, number, army_type],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if ability_kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: if counter_spell {
            vec![target, player]
        } else {
            vec![player]
        },
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::program;
    use crate::{AbilityKind, PermanentType, TargetSpecPredicate};
    use vizier_rules::{ActionKind, Capability, Operation};

    pub(crate) fn amass_programs_use_the_same_typed_action_for_spells_and_triggers() {
        let mut builder = crate::default_ruleset().expect("ruleset").to_builder();
        builder.provide_capability(Capability::CoreAction(ActionKind::Amass));
        let ruleset = builder.freeze().expect("amass ruleset");
        for kind in [AbilityKind::Spell, AbilityKind::Triggered] {
            let program = program("Goblin", 2, kind, false);
            ruleset.verify(&program).expect("verified amass action");
            assert!(program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::Amass,
                    ..
                }
            )));
        }
    }

    pub(crate) fn printed_amass_forms_round_trip_from_typed_programs() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (name, type_line, power, toughness, subtype, amount, oracle) in [
            (
                "Generic Zombie Muster",
                "Sorcery",
                None,
                None,
                "Zombie",
                3,
                "Amass Zombies 3. (Put three +1/+1 counters on an Army you control. It's also a Zombie. If you don't control an Army, create a 0/0 black Zombie Army creature token first.)",
            ),
            (
                "Generic Orc Rebuttal",
                "Instant",
                None,
                None,
                "Orc",
                1,
                "Counter target spell.\nAmass Orcs 1. (Put a +1/+1 counter on an Army you control. It's also an Orc. If you don't control an Army, create a 0/0 black Orc Army creature token first.)",
            ),
            (
                "Generic Goblin Observer",
                "Creature — Goblin",
                Some("2"),
                Some("2"),
                "Goblin",
                2,
                "Whenever you attack, amass Goblins 2. (Put two +1/+1 counters on an Army you control. It's also a Goblin. If you don't control an Army, create a 0/0 black Goblin Army creature token first.)",
            ),
            (
                "Generic Orc Martyr",
                "Creature — Orc",
                Some("2"),
                Some("1"),
                "Orc",
                1,
                "When this creature dies, amass Orcs 1. (Put a +1/+1 counter on an Army you control. It's also an Orc. If you don't control an Army, create a 0/0 black Orc Army creature token first.)",
            ),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000a05", "name": name,
                "layout": "normal", "type_line": type_line, "oracle_text": oracle,
                "power": power, "toughness": toughness, "keywords": ["Amass"],
            })
            .to_string();
            let card =
                crate::compiler::compile_oracle_fixture(&source, &ruleset).expect("Oracle amass");
            assert_eq!(card.tokens.len(), 1, "{name} token definitions");
            let ability = &card.abilities[0];
            assert!(
                ability.program.operations.iter().any(|operation| {
                    let Operation::ApplyAction {
                        kind: ActionKind::Amass,
                        inputs,
                        ..
                    } = operation else {
                        return false;
                    };
                    let [_, number, army_type] = inputs.as_slice() else {
                        return false;
                    };
                    ability.program.operations.iter().any(|op| matches!(op,
                        Operation::ConstInt { out, value } if out == number && *value == amount
                    )) && ability.program.operations.iter().any(|op| matches!(op,
                        Operation::ConstSubtype { out, value } if out == army_type && value == subtype
                    ))
                }),
                "{name}: amass operands"
            );
            let choice = ability
                .spec
                .resolution_object_choice
                .as_ref()
                .expect("Army choice");
            assert!(matches!(
                &choice.predicate,
                TargetSpecPredicate::PermanentCharacteristics { required_types, .. }
                    if required_types == &[PermanentType::Creature]
            ));
            let evidence = crate::draft_evidence(&[card]).expect("evidence");
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence)
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let loaded = crate::load_cardpack(&bytes).expect("load amass artifact");
            let catalog = &loaded.catalog;
            let rendered = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(catalog)
                .expect("rules text");
            // A node-displayed ability shows its printed words without the
            // reminder text.
            let printed = oracle
                .lines()
                .map(|line| line.split(" (").next().unwrap_or(line))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                rendered == printed || rendered == oracle,
                "{name}: {rendered}"
            );
        }
    }
}
