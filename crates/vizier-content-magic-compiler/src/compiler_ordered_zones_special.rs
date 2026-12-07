use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    RegionKind, Register, ValueType,
};

use crate::AbilityAst;
use crate::ability_spec::{AbilitySpec, EffectSpec, TargetSpecPredicate, one, spell_effects};
use crate::semantic_tag::procedures::{
    EFFECT_CHOOSE_REPEATED_OPPONENT_GRAVEYARD_CARD,
    EFFECT_CHOOSE_TARGET_PLAYER_HAND_CARDS_IN_CHOSEN_ORDER,
};

pub(crate) fn repeated_opponent_graveyard_card(
    mana_kind: crate::ManaKind,
    amount: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::OpponentPlayer)],
            vec![EffectSpec::RepeatedRegionCardChoiceWithOptionalManaPayment { mana_kind, amount }],
            None,
        ),
        "spell.repeated_opponent_graveyard_choice",
        "zone.repeated_opponent_graveyard_choice_optional_payment",
    )
}

pub(crate) fn order_target_hand_cards(count: u16) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::Player)],
            vec![EffectSpec::OrderRegionCardsIntoRegion { count }],
            None,
        ),
        "spell.choose_target_player_hand_cards_in_chosen_order",
        "zone.choose_target_player_hand_cards_in_chosen_order",
    )
}

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    let effects = spec.effects.as_slice();
    lower_repeated_opponent_graveyard_card(effects)
        .or_else(|| lower_choose_target_player_hand_cards_in_chosen_order(effects))
}

fn lower_repeated_opponent_graveyard_card(effects: &[EffectSpec]) -> Option<Program> {
    let [EffectSpec::RepeatedRegionCardChoiceWithOptionalManaPayment { mana_kind, amount }] =
        effects
    else {
        return None;
    };
    let opponent = Register::new(0, ValueType::Player);
    let controller = Register::new(1, ValueType::Player);
    let graveyard = Register::new(2, ValueType::Region);
    let hand = Register::new(3, ValueType::Region);
    let mana_kind_register = Register::new(4, ValueType::Int);
    let mana_amount = Register::new(5, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![opponent, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CostPayment,
            Capability::CoreAction(ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(controller),
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(controller),
            },
            Operation::ConstInt {
                out: mana_kind_register,
                value: crate::compiler_mana::mana_kind_tag(*mana_kind),
            },
            Operation::ConstInt {
                out: mana_amount,
                value: i64::from(*amount),
            },
            Operation::ApplyAction {
                kind: ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment,
                inputs: vec![
                    opponent,
                    controller,
                    graveyard,
                    hand,
                    mana_kind_register,
                    mana_amount,
                ],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

fn lower_choose_target_player_hand_cards_in_chosen_order(
    effects: &[EffectSpec],
) -> Option<Program> {
    let [EffectSpec::OrderRegionCardsIntoRegion { count }] = effects else {
        return None;
    };
    let target_player = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    let hand = Register::new(2, ValueType::Region);
    let library = Register::new(3, ValueType::Region);
    let count_register = Register::new(4, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target_player, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::OrderRegionCardsIntoRegion),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(target_player),
            },
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(target_player),
            },
            Operation::ConstInt {
                out: count_register,
                value: i64::from(*count),
            },
            Operation::ApplyAction {
                kind: ActionKind::OrderRegionCardsIntoRegion,
                inputs: vec![target_player, hand, library, count_register],
                continuation_slot: Some(0),
                item_bound: *count,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let tag = match effect {
        EffectSpec::OrderRegionCardsIntoRegion { .. } => {
            EFFECT_CHOOSE_TARGET_PLAYER_HAND_CARDS_IN_CHOSEN_ORDER
        }
        EffectSpec::RepeatedRegionCardChoiceWithOptionalManaPayment { .. } => {
            EFFECT_CHOOSE_REPEATED_OPPONENT_GRAVEYARD_CARD
        }
        _ => return false,
    };
    hash.tag(tag);
    match effect {
        EffectSpec::OrderRegionCardsIntoRegion { count } => hash.u32(u32::from(*count)),
        EffectSpec::RepeatedRegionCardChoiceWithOptionalManaPayment { mana_kind, amount } => {
            hash.tag(match mana_kind {
                crate::ManaKind::White => 1,
                crate::ManaKind::Blue => 2,
                crate::ManaKind::Black => 3,
                crate::ManaKind::Red => 4,
                crate::ManaKind::Green => 5,
                crate::ManaKind::Colorless => 6,
            });
            hash.u32(u32::from(*amount));
        }
        _ => unreachable!("matched ordered-zone special effect"),
    }
    true
}
