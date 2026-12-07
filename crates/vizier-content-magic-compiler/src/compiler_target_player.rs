use std::collections::BTreeSet;

use crate::semantic_tag::mana::{
    EFFECT_EMPTY_TARGET_PLAYER_MANA_POOL, EFFECT_TAP_LANDS_CONTROLLED_BY_TARGET_PLAYER,
};
use crate::{
    AbilityAst, EffectSpec,
    ability_spec::{TargetSpecPredicate, one, spell_effects},
};
use vizier_core::CanonicalHasher;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType,
};

pub(super) fn tap_lands_and_empty_mana() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::Player)],
            vec![
                EffectSpec::TapLandsControlledByTargetPlayer {
                    mana_ability_only: false,
                },
                EffectSpec::EmptyTargetPlayerManaPool,
            ],
            None,
        ),
        "spell.tap_all_lands_and_empty_mana",
        "mana.target_player_land_tap_and_pool_empty",
    )
}

pub(super) fn draw_then_lose_life(
    effects: Vec<EffectSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(vec![one(TargetSpecPredicate::Player)], effects, None),
        "spell.target_draw_then_lose_life",
        "card_flow.fixed_draw_then_lose_life",
    )
}

pub(super) fn lower_effects(effects: &[EffectSpec]) -> Option<Program> {
    if effects.is_empty() {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let mut next_register = 1;
    let mut required_capabilities = BTreeSet::from([Capability::TargetValidation]);
    let mut operations = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    for effect in effects {
        match effect {
            EffectSpec::TapLandsControlledByTargetPlayer { mana_ability_only } => {
                let policy = Register::new(next_register, ValueType::Bool);
                next_register += 1;
                operations.extend([
                    Operation::ConstBool {
                        out: policy,
                        value: *mana_ability_only,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::TapLandsControlledByTargetPlayer,
                        inputs: vec![target, policy],
                        continuation_slot: None,
                        item_bound: MAXIMUM_BOUNDED_ITEMS,
                    },
                ]);
                required_capabilities.insert(Capability::CoreAction(
                    ActionKind::TapLandsControlledByTargetPlayer,
                ));
            }
            EffectSpec::EmptyTargetPlayerManaPool => {
                operations.push(Operation::ApplyAction {
                    kind: ActionKind::EmptyTargetPlayerManaPool,
                    inputs: vec![target],
                    continuation_slot: None,
                    item_bound: 1,
                });
                required_capabilities.insert(Capability::CoreAction(
                    ActionKind::EmptyTargetPlayerManaPool,
                ));
            }
            _ => return None,
        }
    }
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

pub(super) fn hash_effect(hash: &mut CanonicalHasher, effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::TapLandsControlledByTargetPlayer { mana_ability_only } => {
            hash.tag(EFFECT_TAP_LANDS_CONTROLLED_BY_TARGET_PLAYER);
            hash.bool(*mana_ability_only);
        }
        EffectSpec::EmptyTargetPlayerManaPool => hash.tag(EFFECT_EMPTY_TARGET_PLAYER_MANA_POOL),
        _ => return false,
    }
    true
}
