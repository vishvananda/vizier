use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType,
};

use crate::AbilityAst;
use crate::ability_spec::{EffectRecipient, EffectSpec, spell_effects};
use crate::semantic_tag::procedures::{
    EFFECT_CONDITIONAL_SOURCE_GRAVEYARD_RETURN, EFFECT_MAY_SHUFFLE_TARGET_LIBRARY,
    EFFECT_MOVE_ATTACHED_OBJECT, EFFECT_REORDER_REGION_TOP, EFFECT_SACRIFICE_BOUND_OBJECT,
};

pub(crate) fn draw_then_topdeck_spell(
    draw_count: u16,
    put_count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::LibraryTopChoiceAfterDraw {
                draw_count,
                put_count,
                recipient: EffectRecipient::AbilityController,
            }],
            None,
        ),
        "spell.draw_then_put_chosen_on_library",
        "draw.then_put_chosen_on_library",
    )
}

pub(crate) fn draw_then_topdeck_activation(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    draw_count: u16,
    put_count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::LibraryTopChoiceAfterDraw {
                draw_count,
                put_count,
                recipient: EffectRecipient::AbilityController,
            }],
            duration: None,
        },
        "activated.draw_then_put_chosen_on_library",
        "draw.then_put_chosen_on_library",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if let EffectSpec::LibraryTopChoiceAfterDraw {
        draw_count,
        put_count,
        recipient: EffectRecipient::AbilityController,
    } = effect
    {
        let player = Register::new(0, ValueType::Player);
        let draw = Register::new(1, ValueType::Int);
        let put = Register::new(2, ValueType::Int);
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![player],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::DrawProposal,
                Capability::PlayerDecision,
                Capability::ZoneMoveProposal,
                Capability::CoreAction(ActionKind::LibraryTopChoiceAfterDraw),
            ]),
            operations: vec![
                Operation::ConstInt {
                    out: draw,
                    value: i64::from(*draw_count),
                },
                Operation::ConstInt {
                    out: put,
                    value: i64::from(*put_count),
                },
                Operation::ApplyAction {
                    kind: ActionKind::LibraryTopChoiceAfterDraw,
                    inputs: vec![player, draw, put],
                    continuation_slot: Some(0),
                    item_bound: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ],
        });
    }
    if let EffectSpec::ReturnTargetAndAttachedAurasToOwnersHands { colors } = effect {
        let target = Register::new(0, ValueType::Target);
        let player = Register::new(1, ValueType::Player);
        let mask = Register::new(2, ValueType::Int);
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![target, player],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::TargetValidation,
                Capability::ZoneMoveProposal,
                Capability::CoreAction(ActionKind::ReturnTargetAndOwnedAurasToOwnersHands),
            ]),
            operations: vec![
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::ConstInt {
                    out: mask,
                    value: colors
                        .iter()
                        .fold(0, |bits, color| bits | i64::from(color.runtime_bit())),
                },
                Operation::ApplyAction {
                    kind: ActionKind::ReturnTargetAndOwnedAurasToOwnersHands,
                    inputs: vec![target, player, mask],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        });
    }
    None
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if super::special::hash_effect(hash, effect) {
        return true;
    }
    if matches!(effect, EffectSpec::AttachTargetToTarget) {
        hash.tag(crate::semantic_tag::objects::EFFECT_ATTACH_TARGET_TO_TARGET);
        return true;
    }
    if let EffectSpec::AttachSourceToTarget { optional } = effect {
        crate::semantic_tag::hash_extended_tag(
            hash,
            if *optional {
                crate::semantic_tag::objects::EFFECT_OPTIONAL_SOURCE_ATTACHMENT
            } else {
                crate::semantic_tag::objects::EFFECT_ATTACH_SOURCE_TO_TARGET
            },
        );
        return true;
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::MoveAttachedObject {
        policy:
            crate::MagicAttachedMovementPolicy {
                tapped,
                shuffle_library,
            },
        destination,
    }) = effect
    {
        hash.tag(EFFECT_MOVE_ATTACHED_OBJECT);
        crate::hash::hash_zone_move_destination(hash, *destination);
        hash.bool(*tapped);
        hash.bool(*shuffle_library);
        return true;
    }
    if let EffectSpec::ReturnTargetAndAttachedAurasToOwnersHands { colors } = effect {
        hash.tag(crate::semantic_tag::objects::EFFECT_RETURN_TARGET_ATTACHED_AURAS_TO_HANDS);
        hash.u64(colors.len().try_into().expect("aura color count"));
        for color in colors {
            hash.tag(color.runtime_bit());
        }
        return true;
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::RegionCardSelection {
        source,
        destination,
        filter: card_types,
    }) = effect
    {
        crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::procedures::EFFECT_MAY_MOVE_REGION_CARD,
        );
        vizier_content_magic::program_hash::hash_region_kind(hash, *source);
        vizier_content_magic::program_hash::hash_region_kind(hash, *destination);
        hash.u64(card_types.len().try_into().expect("card types"));
        for kind in card_types {
            hash.tag(kind.runtime_bit());
        }
        return true;
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::Mill { count, recipient }) = effect {
        hash.tag(crate::semantic_tag::procedures::EFFECT_MILL);
        if let crate::NumberExpr::Constant(value) = count {
            hash.u32(u32::try_from(*value).expect("admitted mill count"));
        } else {
            hash.u32(u32::MAX);
            crate::hash::hash_number_expr(hash, count);
        }
        crate::hash::hash_effect_recipient(hash, *recipient);
        return true;
    }
    let tag = match effect {
        EffectSpec::ReorderRegionTop {
            destination: None, ..
        } => EFFECT_REORDER_REGION_TOP,
        EffectSpec::ReorderRegionTop {
            destination: Some(_),
            ..
        } => crate::semantic_tag::procedures::EFFECT_CHOOSE_TOP_REGION_OBJECT_TO_REGION_AND_REORDER,
        EffectSpec::MayShuffleTargetLibrary => EFFECT_MAY_SHUFFLE_TARGET_LIBRARY,
        EffectSpec::SacrificeBoundObject => EFFECT_SACRIFICE_BOUND_OBJECT,
        EffectSpec::LinkedObjectControlLossSacrifice => {
            crate::semantic_tag::procedures::EFFECT_LINKED_OBJECT_CONTROL_LOSS_SACRIFICE
        }
        EffectSpec::ConditionalSourceGraveyardReturn => EFFECT_CONDITIONAL_SOURCE_GRAVEYARD_RETURN,
        _ => return false,
    };
    hash.tag(tag);
    true
}
