//! The program of an alternative cost that a permanent offers to its
//! controller's spells (rules 118.9 and 601.2b): "You may pay {0} rather than
//! pay the mana cost for Zombie creature spells you cast." The spells are
//! named by the typed filter of a cost adjustment. The non-mana components of
//! the cost are the additional costs of the ability that holds the program.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{
    Capability, ObjectNumber, ObjectPredicate, Operation, Program, ProgramKind, Register,
    RestrictionKind, SpellCostPayer, ValueType,
};

use crate::SpellFilterWords;

/// The zone that an offered cost requires the spell to be cast from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferedFrom {
    Any,
    Hand,
    Exile,
}

impl OfferedFrom {
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::Any => 0,
            Self::Hand => 1,
            Self::Exile => 2,
        }
    }

    const fn from_operand(operand: i64) -> Option<Self> {
        match operand {
            0 => Some(Self::Any),
            1 => Some(Self::Hand),
            2 => Some(Self::Exile),
            _ => None,
        }
    }
}

/// What an offer asks by the mana value of the spell that takes it, beside no
/// other mana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferedByValue {
    Nothing,
    /// "Pay {X}, where X is that spell's mana value."
    GenericMana,
    /// "Pay life equal to its mana value" (rule 119.4).
    Life,
}

impl OfferedByValue {
    /// The operand of the generic mana that states a price by the mana
    /// value. A price in mana is never negative.
    #[must_use]
    pub const fn operand(self) -> Option<i64> {
        match self {
            Self::Nothing => None,
            Self::GenericMana => Some(-1),
            Self::Life => Some(-2),
        }
    }

    const fn from_operand(operand: i64) -> Option<Self> {
        match operand {
            0.. => Some(Self::Nothing),
            -1 => Some(Self::GenericMana),
            -2 => Some(Self::Life),
            _ => None,
        }
    }
}

/// One offered alternative cost and the spells that it is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpellCostOffer<'a> {
    pub predicate: Option<&'a ObjectPredicate>,
    pub words: SpellFilterWords<'a>,
    /// Generic, white, blue, black, red, green and colorless mana. All zero is
    /// a cost of nothing.
    pub mana: [u8; 7],
    pub by_value: OfferedByValue,
    pub from: OfferedFrom,
    pub once_each_turn: bool,
    pub own_turn: bool,
    /// The predicate compares with a number that `offer_bound` computes.
    pub computed: bool,
}

/// The offer that `program` states, or `None` for any other program.
#[must_use]
pub fn decode_spell_cost_offer(program: &Program) -> Option<SpellCostOffer<'_>> {
    if program.kind != ProgramKind::ContinuousContribution || !program.captures.is_empty() {
        return None;
    }
    let (Operation::Return, operations) = program.operations.split_last()? else {
        return None;
    };
    decode_offer(program, operations)
}

/// The offer that a rule of a resolution states for its fixed player: the
/// static program, which also loads the capture that names the player.
#[must_use]
pub fn decode_contributed_spell_cost_offer(program: &Program) -> Option<SpellCostOffer<'_>> {
    if program.kind != ProgramKind::ContinuousContribution
        || program.captures.len() != 1
        || !program.parameters.is_empty()
    {
        return None;
    }
    let [
        operations @ ..,
        Operation::LoadCapture { .. },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    decode_offer(program, operations)
}

/// The offer of the operations of `program` before its end.
fn decode_offer<'a>(
    program: &'a Program,
    operations: &'a [Operation],
) -> Option<SpellCostOffer<'a>> {
    // A computed bound reads the source and its controller.
    let computed = !program.parameters.is_empty();
    if computed
        && !matches!(program.parameters.as_slice(), [source, controller]
            if source.value_type == ValueType::Object
                && controller.value_type == ValueType::Player)
    {
        return None;
    }
    let (
        Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostOffer,
            inputs: operands,
        },
        operations,
    ) = operations.split_last()?
    else {
        return None;
    };
    let split = operations.len().checked_sub(operands.len())?;
    let (operations, constants) = operations.split_at(split);
    let mut values = [0_i64; 10];
    if operands.len() != values.len() {
        return None;
    }
    for ((value, operand), constant) in values.iter_mut().zip(operands).zip(constants) {
        let Operation::ConstInt {
            out,
            value: constant,
        } = constant
        else {
            return None;
        };
        if out != operand {
            return None;
        }
        *value = *constant;
    }
    let (
        Operation::EmitSpellCostAdjustment {
            payer: SpellCostPayer::SourceController,
            predicate,
            inputs,
            amount: 1,
            increase: false,
        },
        words,
    ) = operations.split_last()?
    else {
        return None;
    };
    // The words are the last operations; a computed bound is read before
    // them, and its register is the input after theirs.
    let (bound, inputs) = if computed {
        let (bound, inputs) = inputs.split_last()?;
        (Some(*bound), inputs)
    } else {
        (None, inputs.as_slice())
    };
    let start = words.len().checked_sub(inputs.len())?;
    let (computation, words) = words.split_at(start);
    if computation.is_empty() == computed
        || bound.is_some_and(|bound| bound.value_type != ValueType::Int)
        || predicate.is_none() && (computed || !words.is_empty())
    {
        return None;
    }
    for (word, input) in words.iter().zip(inputs) {
        let Operation::ConstSubtype { out, value } = word else {
            return None;
        };
        if out != input || out.value_type != ValueType::Subtype || value.is_empty() {
            return None;
        }
    }
    let bound_input = computed.then_some(words.len());
    if predicate
        .as_ref()
        .is_some_and(|predicate| !offered_predicate_is_supported(predicate, bound_input))
    {
        return None;
    }
    let [
        stated_generic,
        white,
        blue,
        black,
        red,
        green,
        colorless,
        from,
        once,
        own,
    ] = values;
    let by_value = OfferedByValue::from_operand(stated_generic)?;
    let generic = if by_value == OfferedByValue::Nothing {
        stated_generic
    } else if [white, blue, black, red, green, colorless] == [0; 6] {
        0
    } else {
        return None;
    };
    let mut mana = [0_u8; 7];
    for (unit, value) in mana
        .iter_mut()
        .zip([generic, white, blue, black, red, green, colorless])
    {
        *unit = u8::try_from(value).ok()?;
    }
    let flag = |value: i64| match value {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    Some(SpellCostOffer {
        predicate: predicate.as_ref(),
        words: SpellFilterWords(words),
        mana,
        by_value,
        from: OfferedFrom::from_operand(from)?,
        once_each_turn: flag(once)?,
        own_turn: flag(own)?,
        computed,
    })
}

/// Whether an offer can test its spells with `predicate`. With a computed
/// bound, a part of the top conjunction can compare with the input at
/// `bound`.
#[must_use]
pub fn offered_predicate_is_supported(predicate: &ObjectPredicate, bound: Option<usize>) -> bool {
    if let ObjectPredicate::CompareInput { number, input, .. } = predicate {
        let supported = match number {
            ObjectNumber::ManaValue => true,
            ObjectNumber::Power
            | ObjectNumber::Toughness
            | ObjectNumber::ColorCount
            | ObjectNumber::PowerPlusToughness
            | ObjectNumber::BasePower
            | ObjectNumber::BaseToughness
            | ObjectNumber::CommandZoneCasts
            | ObjectNumber::ToxicValue
            | ObjectNumber::CastPositionThisTurn
            | ObjectNumber::ControllerGraveyardCardCount => false,
        };
        return bound == Some(usize::from(*input)) && supported;
    }
    if let ObjectPredicate::All(members) = predicate {
        return members
            .iter()
            .all(|member| offered_predicate_is_supported(member, bound));
    }
    crate::rule_adjustment_predicate_is_supported(predicate)
}

/// The read-only program of an offer's computed bound and the register that
/// holds it. The engine runs it against the source each time it asks for the
/// offer. `None` for an offer without one.
#[must_use]
pub fn offer_bound(program: &Program) -> Option<(Program, u16)> {
    if !decode_spell_cost_offer(program)?.computed {
        return None;
    }
    let (adjustment, inputs) =
        program
            .operations
            .iter()
            .enumerate()
            .find_map(|(index, operation)| {
                if let Operation::EmitSpellCostAdjustment { inputs, .. } = operation {
                    Some((index, inputs))
                } else {
                    None
                }
            })?;
    let (bound, words) = inputs.split_last()?;
    let end = adjustment.checked_sub(words.len())?;
    let mut operations = program.operations.get(..end)?.to_vec();
    operations.push(Operation::Return);
    let mut required_capabilities = program.required_capabilities.clone();
    required_capabilities.remove(&Capability::CostCalculation);
    Some((
        Program {
            kind: ProgramKind::TriggerCondition,
            operations,
            required_capabilities,
            ..program.clone()
        },
        bound.index,
    ))
}

/// The instructions of a permission's price: the adjustment marker, the ten
/// operands and the restriction that reads them.
const PRICE_OPERATIONS: usize = 12;

/// The program of a permission to play cards whose cast pays `mana` instead of
/// the mana cost (rule 118.9). The permission states which spells and from
/// where, so the price names none. `None` for a program without a final return.
#[must_use]
pub fn with_permission_price(mut permission: Program, mana: [u8; 7]) -> Option<Program> {
    let (Operation::Return, body) = permission.operations.split_last()? else {
        return None;
    };
    // The registers of a permission are its subtype words.
    let first = u16::try_from(
        body.iter()
            .filter(|operation| matches!(operation, Operation::ConstSubtype { .. }))
            .count(),
    )
    .ok()?;
    permission.operations.pop();
    permission
        .operations
        .push(Operation::EmitSpellCostAdjustment {
            payer: SpellCostPayer::SourceController,
            predicate: None,
            inputs: Vec::new(),
            amount: 1,
            increase: false,
        });
    let mut operands = Vec::with_capacity(10);
    for (index, value) in (0_u16..).zip(mana.into_iter().map(i64::from).chain([0, 0, 0])) {
        let out = Register::new(first.checked_add(index)?, ValueType::Int);
        operands.push(out);
        permission
            .operations
            .push(Operation::ConstInt { out, value });
    }
    permission.operations.push(Operation::EmitRestriction {
        kind: RestrictionKind::SpellCostOffer,
        inputs: operands,
    });
    permission.operations.push(Operation::Return);
    permission
        .required_capabilities
        .insert(Capability::CostCalculation);
    Some(permission)
}

/// The instructions of a permission before its price, and the price. `None`
/// for a body that ends with no price.
pub(crate) fn split_permission_price(body: &[Operation]) -> Option<(&[Operation], [u8; 7])> {
    let split = body.len().checked_sub(PRICE_OPERATIONS)?;
    let (rows, price) = body.split_at(split);
    let [
        Operation::EmitSpellCostAdjustment {
            payer: SpellCostPayer::SourceController,
            predicate: None,
            inputs,
            amount: 1,
            increase: false,
        },
        constants @ ..,
        Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostOffer,
            inputs: operands,
        },
    ] = price
    else {
        return None;
    };
    if !inputs.is_empty() || constants.len() != operands.len() {
        return None;
    }
    let mut mana = [0_u8; 7];
    for (index, (constant, operand)) in constants.iter().zip(operands).enumerate() {
        let Operation::ConstInt { out, value } = constant else {
            return None;
        };
        if out != operand {
            return None;
        }
        if let Some(unit) = mana.get_mut(index) {
            *unit = u8::try_from(*value).ok()?;
        } else if *value != 0 {
            return None;
        }
    }
    Some((rows, mana))
}

/// The mana that a permission program asks instead of the mana cost.
#[must_use]
pub fn decode_permission_price(program: &Program) -> Option<[u8; 7]> {
    if !crate::has_static_play_permission(program) {
        return None;
    }
    let (Operation::Return, body) = program.operations.split_last()? else {
        return None;
    };
    split_permission_price(body).map(|(_, mana)| mana)
}

/// Which activations of each turn a keyword cost offer is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferedActivations {
    Each,
    /// The first of its class that the player activates each turn.
    First,
}

impl OfferedActivations {
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::Each => 0,
            Self::First => 1,
        }
    }

    fn from_operand(operand: i64) -> Option<Self> {
        [Self::Each, Self::First]
            .into_iter()
            .find(|activations| activations.operand() == operand)
    }
}

/// The class of ability and the activations that `program` offers {0} for, or
/// `None` for any other program.
#[must_use]
pub fn decode_keyword_cost_offer(
    program: &Program,
) -> Option<(crate::ActivationClass, OfferedActivations)> {
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
    {
        return None;
    }
    let [
        Operation::ConstInt {
            out: class_register,
            value: class,
        },
        Operation::ConstInt {
            out: turn_register,
            value: activations,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::KeywordCostOffer,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if inputs.as_slice() != [*class_register, *turn_register] {
        return None;
    }
    let class = crate::ActivationClass::from_operand(*class)?;
    if class == crate::ActivationClass::Boast {
        return None;
    }
    Some((class, OfferedActivations::from_operand(*activations)?))
}
