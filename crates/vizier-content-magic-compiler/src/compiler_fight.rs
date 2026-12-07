use crate::ability_spec::{EffectSpec, FightParticipant};
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, AbilityZone, EffectDuration, EffectRecipient, NumberExpr,
    PermanentType, SourceTapCondition, TargetSpecControllerRelation, TargetSpecOwnerRelation,
    TargetSpecPredicate, TriggerControllerScope, TriggerSpec, TriggerSubject,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DecisionKind, IR_VERSION, Operation, Program,
    ProgramKind, Register, SelectorKind, ValueType,
};

/// `Fight` in source keyword metadata labels an action in rules text. It is
/// not an intrinsic keyword line on the printed card.
pub(super) fn remove_mechanic_keyword(keywords: &mut Vec<String>) {
    keywords.retain(|keyword| keyword != "Fight");
}

pub(super) fn target_predicate(
    predicate: &TargetSpecPredicate,
) -> Option<vizier_content_magic::TargetPredicate> {
    let TargetSpecPredicate::CreatureWithoutSharedTypesWithTarget { target_group } = predicate
    else {
        return None;
    };
    Some(
        vizier_content_magic::TargetPredicate::CreatureWithoutSharedTypesWithTarget {
            target_group: *target_group,
        },
    )
}

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    lower_spell(spec)
        .or_else(|| lower_modified_spell(spec))
        .or_else(|| lower_entry(spec))
}

fn lower_spell(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Fight {
            first: FightParticipant::TargetGroup(0),
            second: FightParticipant::TargetGroup(1),
            optional: false,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != crate::AbilityKind::Spell || spec.targets.len() != 2 {
        return None;
    }
    let first = Register::new(0, ValueType::Target);
    let second = Register::new(1, ValueType::Target);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![first, second],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::Fight),
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: first,
                target_spec: 1,
            },
            Operation::ValidateTarget {
                target: second,
                target_spec: 2,
            },
            fight_action(first, second),
            Operation::Return,
        ],
    })
}

fn lower_modified_spell(spec: &AbilitySpec) -> Option<Program> {
    let (power, toughness) = modifier(spec)?;
    let mut program = crate::compiler_continuous_effect::pump_resolution(
        power,
        toughness,
        EffectDuration::UntilEndOfTurn,
    );
    let first = *program.parameters.first()?;
    let second = Register::new(
        crate::compiler::spell_cantrip::next_register_index(&program)?,
        ValueType::Target,
    );
    program.parameters.push(second);
    program.operations.pop();
    program.operations.extend([
        Operation::ValidateTarget {
            target: second,
            target_spec: 2,
        },
        fight_action(first, second),
        Operation::Return,
    ]);
    program.required_capabilities.extend([
        Capability::CoreAction(ActionKind::Fight),
        Capability::DamageProposal,
    ]);
    Some(program)
}

fn fight_action(first: Register, second: Register) -> Operation {
    Operation::ApplyAction {
        kind: ActionKind::Fight,
        inputs: vec![first, second],
        continuation_slot: None,
        item_bound: 2,
    }
}

pub(super) fn modifier(spec: &AbilitySpec) -> Option<(&NumberExpr, &NumberExpr)> {
    let [
        EffectSpec::Pump {
            power: power @ NumberExpr::Constant(_),
            toughness: toughness @ NumberExpr::Constant(_),
            recipient: EffectRecipient::Target,
        },
        EffectSpec::Fight {
            first: FightParticipant::TargetGroup(0),
            second: FightParticipant::TargetGroup(1),
            optional: false,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let [first, second] = spec.targets.as_slice() else {
        return None;
    };
    (spec.kind == AbilityKind::Spell
        && spec.duration == Some(EffectDuration::UntilEndOfTurn)
        && spec.mode_choice.is_none()
        && [first, second]
            .into_iter()
            .all(|target| target.minimum == 1 && target.maximum == 1))
    .then_some((power, toughness))
}

fn lower_entry(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Fight {
            first: FightParticipant::Source,
            second: FightParticipant::TargetGroup(0),
            optional,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != crate::AbilityKind::Triggered || spec.targets.len() != 1 {
        return None;
    }
    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let source_target = Register::new(2, ValueType::Target);
    let controller = Register::new(3, ValueType::Player);
    let options = Register::new(4, ValueType::DecisionOptionSet);
    let accepted = Register::new(5, ValueType::Bool);
    let fight = Operation::ApplyAction {
        kind: ActionKind::Fight,
        inputs: vec![source_target, target],
        continuation_slot: None,
        item_bound: 2,
    };
    let mut operations = vec![
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::AsTarget {
            out: source_target,
            input: source,
        },
    ];
    let mut required_capabilities = BTreeSet::from([
        Capability::TargetValidation,
        Capability::CoreAction(ActionKind::Fight),
        Capability::DamageProposal,
    ]);
    let mut parameters = vec![source, target];
    if *optional {
        parameters.push(controller);
        required_capabilities.extend([Capability::CandidateSelection, Capability::PlayerDecision]);
        operations.extend([
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::Choose {
                out: accepted,
                player: controller,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::If {
                condition: accepted,
                then_operations: vec![fight],
                else_operations: Vec::new(),
            },
        ]);
    } else {
        operations.push(fight);
    }
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

pub(super) fn controlled_spell(
    targets: [TargetSpecPredicate; 2],
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            targets.into_iter().map(crate::ability_spec::one).collect(),
            vec![fight_pair()],
            None,
        ),
        "spell.fight_controlled_pair",
        "fight.controlled_pair",
    )
}

pub(super) fn modified_spell(
    targets: [TargetSpecPredicate; 2],
    power: i64,
    toughness: i64,
    explicit_then: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            targets.into_iter().map(crate::ability_spec::one).collect(),
            vec![
                EffectSpec::Pump {
                    power: NumberExpr::Constant(power),
                    toughness: NumberExpr::Constant(toughness),
                    recipient: EffectRecipient::Target,
                },
                fight_pair(),
            ],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.temporary_modifier_then_fight",
        if explicit_then {
            "fight.modifier_then_controlled_pair_explicit"
        } else {
            "fight.modifier_then_controlled_pair"
        },
    )
}

pub(super) fn fight_pair() -> EffectSpec {
    EffectSpec::Fight {
        first: FightParticipant::TargetGroup(0),
        second: FightParticipant::TargetGroup(1),
        optional: false,
    }
}

pub(super) fn disjoint_spell() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![
                crate::ability_spec::one(TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Creature,
                ])),
                crate::ability_spec::one(
                    TargetSpecPredicate::CreatureWithoutSharedTypesWithTarget { target_group: 1 },
                ),
            ],
            vec![fight_pair()],
            None,
        ),
        "spell.fight_disjoint_creatures",
        "fight.target_pair",
    )
}

pub(super) fn entry(
    predicate: TargetSpecPredicate,
    optional: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: crate::TriggerEventKind::ZoneChange,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: Some(AbilityZone::Battlefield),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        crate::ability_spec::trigger_ast_with_targets(
            trigger,
            vec![crate::ability_spec::one(predicate)],
            vec![EffectSpec::Fight {
                first: FightParticipant::Source,
                second: FightParticipant::TargetGroup(0),
                optional,
            }],
        ),
        "trigger.source_enters_fight",
        "fight.source_entry",
    )
}

pub(super) fn fight_creature(
    controller: TargetSpecControllerRelation,
    exclude_source: bool,
) -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![PermanentType::Creature],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller,
        owner: TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source,
        comparisons: Vec::new(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn oracle_entry_fight_lowers_from_generic_text() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for text in [
            "When this creature enters, you may have it fight another target creature. (Each deals damage equal to its power to the other.)",
            "When this creature enters, you may have it fight target creature you don't control.",
        ] {
            let source = format!(
                "{{\"oracle_id\":\"00000000-0000-0000-0000-000000000301\",\"name\":\"Generic Fighter\",\"layout\":\"normal\",\"mana_cost\":\"{{2}}{{G}}\",\"type_line\":\"Creature — Beast\",\"oracle_text\":{text:?},\"power\":\"3\",\"toughness\":\"4\",\"keywords\":[\"Fight\"]}}"
            );
            let card = crate::compile_json_line(&source, &ruleset).expect(text);
            assert!(!card.card.keywords.iter().any(|keyword| keyword == "Fight"));
            let ability = &card.abilities[0];
            assert_eq!(ability.spec.targets.len(), 1);
            assert_eq!(
                ability.spec.effects,
                [EffectSpec::Fight {
                    first: FightParticipant::Source,
                    second: FightParticipant::TargetGroup(0),
                    optional: true,
                }]
            );
            assert_eq!(
                card.abilities[0].program.kind,
                ProgramKind::TriggerResolution
            );
        }
    }

    pub(crate) fn oracle_two_target_fight_requires_disjoint_creature_types() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000302","name":"Generic Duel","layout":"normal","mana_cost":"{3}{R}","type_line":"Sorcery","oracle_text":"Choose two target creatures that share no creature types. Those creatures fight each other. (Each deals damage equal to its power to the other.)","keywords":["Fight"]}"#;
        let card = crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
            .expect("two target fight");
        assert!(!card.card.keywords.iter().any(|keyword| keyword == "Fight"));
        assert_eq!(card.abilities[0].spec.targets.len(), 2);
        assert!(matches!(
            card.abilities[0].spec.targets[1].predicate,
            TargetSpecPredicate::CreatureWithoutSharedTypesWithTarget { target_group: 1 }
        ));
        assert!(matches!(
            card.abilities[0].spec.effects.as_slice(),
            [EffectSpec::Fight {
                first: FightParticipant::TargetGroup(0),
                second: FightParticipant::TargetGroup(1),
                optional: false,
            }]
        ));
    }
}
