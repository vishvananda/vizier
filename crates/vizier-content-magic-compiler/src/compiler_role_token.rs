//! Predefined Role bodies and creation use the ordinary token and Aura owners.

use crate::ability_spec::static_effect_ast;
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, AbilityZone, EffectRecipient, EffectSpec, NumberExpr,
    PermanentType, StaticPermanentEffect, TargetSpecPredicate, TokenSpec,
};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};
#[path = "compiler_role_creation.rs"]
mod creation;

pub(crate) fn role(name: &str) -> Option<TokenSpec> {
    let enchant = crate::compiler_aura::aura(TargetSpecPredicate::PermanentTypes(vec![
        PermanentType::Creature,
    ]));
    let selector = crate::compiler_static::attached_creature_selector(vec![]);
    let pump = |keyword| {
        crate::compiler_static::attached_characteristics::fixed_characteristics(
            selector.clone(),
            Some((1, 1)),
            keyword,
            None,
        )
        .0
    };
    let mut abilities = vec![enchant];
    match name {
        "Young Hero" => abilities.push(crate::compiler_young_hero_role::grant(selector.clone())),
        "Cursed" => abilities.push(static_effect_ast(
            EffectSpec::StaticSelectedPermanentEffects {
                selector: selector.clone(),
                effects: vec![StaticPermanentEffect::SetBasePowerToughness {
                    power: 1,
                    toughness: 1,
                }],
            },
        )),
        "Monster" => abilities.push(pump(vec![crate::GrantedKeyword::Trample])),
        "Royal" => {
            abilities.push(pump(vec![]));
            let (ward, syntax, mechanic) = crate::compiler_ward::ward(
                crate::ResolutionPaymentCostSpec::Fixed(crate::ManaCostExpr {
                    symbols: vec![crate::ManaSymbol::Generic(1)],
                }),
            );
            abilities.push(AbilityAst::StaticGrantAbility {
                condition: None,
                selector: selector.clone(),
                granted: Box::new(ward),
                granted_syntax: syntax,
                granted_mechanic: mechanic,
                granted_ability_ordinal: 0,
            });
        }
        "Sorcerer" => {
            abilities.push(pump(vec![]));
            let (granted, granted_syntax, granted_mechanic) =
                crate::compiler_ordered_zones::attack_scry(1);
            abilities.push(AbilityAst::StaticGrantAbility {
                condition: None,
                selector: selector.clone(),
                granted: Box::new(granted),
                granted_syntax,
                granted_mechanic,
                granted_ability_ordinal: 0,
            });
        }
        "Virtuous" => abilities.push(crate::compiler_virtuous_role::body()),
        "Wicked" => {
            abilities.push(pump(vec![]));
            abilities.push(crate::compiler_triggers::source_zone_change_effect_ast(
                Some(AbilityZone::Battlefield),
                Some(AbilityZone::Graveyard),
                EffectSpec::LoseLife {
                    amount: NumberExpr::Constant(1),
                    recipient: EffectRecipient::OpponentsOfAbilityController,
                },
            ));
        }
        _ => return None,
    }
    Some(TokenSpec {
        mana_cost: None,
        entry_mode: crate::TokenEntryMode::Standard,
        name: name.to_owned(),
        transform_into: None,
        copy_target: false,
        colors: Vec::new(),
        supertypes: Vec::new(),
        permanent_types: vec![PermanentType::Enchantment],
        subtypes: vec!["Aura".to_owned(), "Role".to_owned()],
        power: 0,
        toughness: 0,
        loyalty: None,
        keywords: Vec::new(),
        abilities,
        abilities_as_sentence: false,
        ability_identities: std::collections::BTreeMap::default(),
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
        named_card: false,
        size_at_creation: [false; 2],
    })
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = super::compiler_role_reflexive::lower(spec) {
        return Some(program);
    }
    if let Some(program) = creation::lower(spec) {
        return Some(program);
    }
    let (recipient, tap) = match spec.effects.as_slice() {
        [
            EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached {
                recipient, ..
            }),
        ] => (*recipient, false),
        [
            EffectSpec::SetTapped {
                tapped: true,
                recipient: EffectRecipient::Target,
            },
            EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached {
                recipient: EffectRecipient::Target,
                ..
            }),
        ] => (EffectRecipient::Target, true),
        _ => return None,
    };
    let target = Register::new(0, ValueType::Target);
    let definition = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    let mut capabilities = [
        Capability::CoreAction(ActionKind::TokenCreationAttached),
        Capability::CreateTokenProposal,
    ]
    .into_iter()
    .collect::<std::collections::BTreeSet<_>>();
    let mut operations = Vec::new();
    if recipient == EffectRecipient::Target {
        capabilities.insert(Capability::TargetValidation);
        operations.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
    } else if recipient != EffectRecipient::Source || spec.kind != AbilityKind::Triggered {
        return None;
    }
    if tap {
        capabilities.insert(Capability::CoreAction(ActionKind::SetObjectTapped));
        let tapped = Register::new(3, ValueType::Bool);
        operations.extend([
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
        ]);
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::TokenCreationAttached,
            inputs: vec![target, definition, controller],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![target, definition, controller],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    };
    if let [target] = spec.targets.as_slice()
        && target.minimum == 0
    {
        crate::compiler_target_group_effect::lift(program, 1, target.maximum)
    } else {
        Some(program)
    }
}

#[cfg(test)]
#[path = "compiler_role_sorcerer_tests.rs"]
pub(crate) mod sorcerer_tests;
#[cfg(test)]
#[path = "compiler_role_token_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "compiler_role_monster_tests.rs"]
pub(crate) mod monster_tests;

pub(crate) fn hash_creation(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) {
    let EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached {
        token,
        recipient,
        trigger,
    }) = effect
    else {
        unreachable!("attached creation hash owner")
    };
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::objects::EFFECT_CREATE_ATTACHED_TOKEN,
    );
    crate::hash::hash_effect_recipient(hash, *recipient);
    crate::hash::hash_token_spec(hash, &crate::ResolutionNumberExpression::Constant(1), token);
    crate::compiler_role_reflexive::hash_trigger(hash, trigger.as_deref());
}
