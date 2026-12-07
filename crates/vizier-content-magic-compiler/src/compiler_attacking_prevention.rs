use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::{
    AbilityAst, DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject,
    DamageSourceSpec, EffectSpec, ManaColor, ManaCostExpr, ManaSymbol, PreventedDamageKind,
    PreventionPaymentSpec,
};

pub(crate) fn colored_attacker_payment(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    source_color: ManaColor,
    mana_cost: ManaCostExpr,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                crate::EffectPrimitive::PreventDamage {
                    amount: DamagePreventionAmount::All,
                    subject: DamagePreventionSubject::All,
                    source: DamageSourceSpec::AttackingCreaturesOfColor(source_color),
                    kind: PreventedDamageKind::Combat,
                    rider: DamagePreventionRider::RepeatablePayment(PreventionPaymentSpec {
                        mana_cost,
                        amount: i64::MAX,
                    }),
                },
            )],
            duration: None,
        },
        "activated.attacking_colored_combat_prevention_payment",
        "damage.prevention.attacking_colored_unless_paid",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: DamagePreventionAmount::All,
            subject: DamagePreventionSubject::Recipient(crate::EffectRecipient::AbilityController),
            source: DamageSourceSpec::AttackingCreaturesWithoutFlying,
            kind: PreventedDamageKind::Any,
            rider: DamagePreventionRider::None,
        })
    ) {
        let player = Register::new(0, ValueType::Player);
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![player],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::CoreAction(
                ActionKind::InstallAttackingCreaturesWithoutFlyingDamagePrevention,
            )]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::InstallAttackingCreaturesWithoutFlyingDamagePrevention,
                    inputs: vec![player],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        });
    }
    let EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
        amount: DamagePreventionAmount::All,
        subject: DamagePreventionSubject::All,
        source: DamageSourceSpec::AttackingCreaturesOfColor(source_color),
        kind: PreventedDamageKind::Combat,
        rider: DamagePreventionRider::RepeatablePayment(payment),
    }) = effect
    else {
        return None;
    };
    let [ManaSymbol::Generic(generic), ManaSymbol::Kind(colored)] =
        payment.mana_cost.symbols.as_slice()
    else {
        return None;
    };
    if *colored != source_color.to_mana_kind() || *generic == 0 || payment.amount != i64::MAX {
        return None;
    }
    let battlefield = Register::new(0, ValueType::Region);
    let creature_mask = Register::new(1, ValueType::Int);
    let creatures = Register::new(2, ValueType::ObjectSet);
    let color_mask = Register::new(3, ValueType::Int);
    let colored_creatures = Register::new(4, ValueType::ObjectSet);
    let attackers = Register::new(5, ValueType::ObjectSet);
    let targets = Register::new(6, ValueType::TargetSet);
    let generic_cost = Register::new(7, ValueType::Int);
    let color_register = Register::new(8, ValueType::Int);
    let ability = Register::new(9, ValueType::Ability);
    let grant_first_strike = Register::new(10, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::PlayerDecision,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CombatTargetPaymentChoice),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: creature_mask,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: creatures,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, creature_mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: color_mask,
                value: i64::from(source_color.runtime_bit()),
            },
            Operation::Select {
                out: colored_creatures,
                selector: SelectorKind::ObjectsInSetWithColor,
                inputs: vec![creatures, color_mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: attackers,
                selector: SelectorKind::ObjectsInSetAttacking,
                inputs: vec![colored_creatures],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: targets,
                selector: SelectorKind::TargetsFromObjects,
                inputs: vec![attackers],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: generic_cost,
                value: i64::from(*generic),
            },
            Operation::ConstInt {
                out: color_register,
                value: crate::compiler_mana::mana_kind_tag(source_color.to_mana_kind()),
            },
            Operation::ConstBool {
                out: grant_first_strike,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::CombatTargetPaymentChoice,
                inputs: vec![
                    ability,
                    targets,
                    generic_cost,
                    generic_cost,
                    grant_first_strike,
                    color_register,
                ],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

trait ManaColorKind {
    fn to_mana_kind(self) -> crate::ManaKind;
}

impl ManaColorKind for ManaColor {
    fn to_mana_kind(self) -> crate::ManaKind {
        match self {
            ManaColor::White => crate::ManaKind::White,
            ManaColor::Blue => crate::ManaKind::Blue,
            ManaColor::Black => crate::ManaKind::Black,
            ManaColor::Red => crate::ManaKind::Red,
            ManaColor::Green => crate::ManaKind::Green,
            ManaColor::Colorless => crate::ManaKind::Colorless,
        }
    }
}
