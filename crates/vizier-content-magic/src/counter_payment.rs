use crate::model::{ManaColor, NumberExpr};

/// What the target's controller may pay to keep the effect from happening.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CounterPaymentAmount {
    /// Mana the compiler already knows, or the caster's chosen X.
    Mana(NumberExpr),
    /// Life equal to the target permanent's toughness as the effect resolves.
    ///
    /// The compiler cannot know this amount, so the program carries
    /// [`CounterPaymentSpec::TARGET_TOUGHNESS_SENTINEL`] in the action's
    /// amount operand and the runtime reads the live toughness. The sentinel
    /// is negative, and a mana amount never is, so the two never collide.
    TargetToughness,
    /// A colored mana symbol or a generic mana amount keeps the target spell
    /// from being countered. This is the typed form of "{B} or {3}".
    ManaAlternatives { colored: ManaColor, generic: i64 },
}

/// Reusable policy for the "unless its controller pays" resolution choice.
///
/// One spec drives both printed outcomes: an unpaid mana cost counters the
/// target stack object, and an unpaid life cost destroys the target permanent
/// without letting it regenerate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterPaymentSpec {
    amount: CounterPaymentAmount,
    pub tap_mana_lands_if_unpaid: bool,
    pub empty_mana_pool_if_unpaid: bool,
}

impl CounterPaymentSpec {
    /// The complete fixed-mana mode shape shared by renderer and resolution.
    #[must_use]
    pub fn fixed_mana_mode(program: &vizier_rules::Program) -> Option<i64> {
        use vizier_rules::{ActionKind, Operation, ProgramKind};

        let [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt { out: amount, value },
            Operation::ConstBool {
                out: tap,
                value: false,
            },
            Operation::ConstBool {
                out: empty,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::CounterTargetUnlessControllerPays,
                inputs,
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return None;
        };
        (program.kind == ProgramKind::Resolution
            && program.captures.is_empty()
            && program.parameters == [*target]
            && inputs.as_slice() == [*target, *amount, *tap, *empty]
            && *value >= 0)
            .then_some(*value)
    }

    /// Whether this mode's mana tax is fixed by the announcement: the program
    /// computes it from constants and announced numbers alone, such as "twice
    /// {X}", so a rebuilt occurrence asks for the same amount. The work is
    /// linear in the program.
    #[must_use]
    pub fn announced_mana_mode(program: &vizier_rules::Program) -> bool {
        use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

        let [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            amount @ ..,
            Operation::ApplyAction {
                kind: ActionKind::CounterTargetUnlessControllerPays,
                inputs,
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return false;
        };
        // A mode of a modal triggered ability is a trigger program.
        matches!(
            program.kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        ) && program.captures.is_empty()
            && program
                .parameters
                .iter()
                .all(|parameter| parameter == target || parameter.value_type == ValueType::Int)
            && inputs.first() == Some(target)
            && amount.iter().all(|operation| {
                matches!(
                    operation,
                    Operation::ConstInt { value: 0.., .. }
                        | Operation::ConstBool { value: false, .. }
                        | Operation::CheckedAdd { .. }
                        | Operation::CheckedSubtract { .. }
                        | Operation::CheckedSubtractFloorZero { .. }
                        | Operation::CheckedMultiply { .. }
                )
            })
    }

    /// The amount operand's reserved encoding for the target's toughness.
    pub const TARGET_TOUGHNESS_SENTINEL: i64 = -1;
    const MANA_ALTERNATIVES_OFFSET: i64 = 2;
    const MANA_COLOR_COUNT: i64 = 5;

    #[must_use]
    pub fn mana(
        amount: NumberExpr,
        tap_mana_lands_if_unpaid: bool,
        empty_mana_pool_if_unpaid: bool,
    ) -> Self {
        Self {
            amount: CounterPaymentAmount::Mana(amount),
            tap_mana_lands_if_unpaid,
            empty_mana_pool_if_unpaid,
        }
    }

    /// Life equal to the target's toughness, which no unpaid mana policy can
    /// accompany: the printed wording destroys the permanent instead of
    /// touching its controller's lands or pool.
    #[must_use]
    pub const fn target_toughness() -> Self {
        Self {
            amount: CounterPaymentAmount::TargetToughness,
            tap_mana_lands_if_unpaid: false,
            empty_mana_pool_if_unpaid: false,
        }
    }

    /// A fixed colored symbol or generic amount the target controller may pay.
    #[must_use]
    pub const fn mana_alternatives(colored: ManaColor, generic: i64) -> Self {
        Self {
            amount: CounterPaymentAmount::ManaAlternatives { colored, generic },
            tap_mana_lands_if_unpaid: false,
            empty_mana_pool_if_unpaid: false,
        }
    }

    #[must_use]
    pub const fn is_target_toughness(&self) -> bool {
        matches!(&self.amount, CounterPaymentAmount::TargetToughness)
    }

    #[must_use]
    pub const fn mana_alternative_values(&self) -> Option<(ManaColor, i64)> {
        match &self.amount {
            CounterPaymentAmount::ManaAlternatives { colored, generic } => {
                Some((*colored, *generic))
            }
            CounterPaymentAmount::Mana(_) | CounterPaymentAmount::TargetToughness => None,
        }
    }

    /// Encodes a colored-or-generic choice in the existing action amount
    /// operand. Values below the reserved toughness sentinel were previously
    /// invalid, so this extends the action without changing any valid program.
    #[must_use]
    pub fn encode_mana_alternatives(colored: ManaColor, generic: i64) -> Option<i64> {
        let color = match colored {
            ManaColor::White => 0,
            ManaColor::Blue => 1,
            ManaColor::Black => 2,
            ManaColor::Red => 3,
            ManaColor::Green => 4,
            ManaColor::Colorless => return None,
        };
        (generic > 0)
            .then_some(generic)?
            .checked_mul(Self::MANA_COLOR_COUNT)?
            .checked_add(color)?
            .checked_add(Self::MANA_ALTERNATIVES_OFFSET)?
            .checked_neg()
    }

    #[must_use]
    pub fn decode_mana_alternatives(encoded: i64) -> Option<(ManaColor, i64)> {
        let packed = encoded
            .checked_neg()?
            .checked_sub(Self::MANA_ALTERNATIVES_OFFSET)?;
        let generic = packed / Self::MANA_COLOR_COUNT;
        if generic <= 0 {
            return None;
        }
        let colored = match packed % Self::MANA_COLOR_COUNT {
            0 => ManaColor::White,
            1 => ManaColor::Blue,
            2 => ManaColor::Black,
            3 => ManaColor::Red,
            4 => ManaColor::Green,
            _ => return None,
        };
        Some((colored, generic))
    }

    #[must_use]
    pub const fn mana_amount(&self) -> Option<&NumberExpr> {
        match &self.amount {
            CounterPaymentAmount::Mana(amount) => Some(amount),
            CounterPaymentAmount::TargetToughness
            | CounterPaymentAmount::ManaAlternatives { .. } => None,
        }
    }
}
