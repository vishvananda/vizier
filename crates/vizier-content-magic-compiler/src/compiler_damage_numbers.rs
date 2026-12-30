use crate::{NumberExpr, NumberQuery, NumberVariable};
use vizier_content_text::number::{self, Binary, Lowering};
use vizier_rules::{Operation, Register, ValueType};

pub(super) fn number_expression_register(
    expression: &NumberExpr,
    chosen_x: Register,
    next_register: &mut u16,
    operations: &mut Vec<Operation>,
    parameters: &mut Vec<Register>,
) -> Option<Register> {
    number::lower(
        expression,
        &mut DamageNumber {
            chosen_x,
            next_register,
            operations,
            parameters,
        },
    )
    .ok()
}

struct DamageNumber<'a> {
    chosen_x: Register,
    next_register: &'a mut u16,
    operations: &'a mut Vec<Operation>,
    parameters: &'a mut Vec<Register>,
}
impl Lowering<NumberVariable, NumberQuery> for DamageNumber<'_> {
    type Output = Register;
    type Error = ();

    fn constant(&mut self, value: i64) -> Result<Register, ()> {
        let out = next_int_register(self.next_register, ValueType::Int);
        self.operations.push(Operation::ConstInt { out, value });
        Ok(out)
    }
    fn variable(&mut self, value: &NumberVariable) -> Result<Register, ()> {
        match value {
            NumberVariable::ChosenX => {
                if !self.parameters.contains(&self.chosen_x) {
                    self.parameters.push(self.chosen_x);
                }
                Ok(self.chosen_x)
            }
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed => Err(()),
        }
    }
    fn extension(&mut self, value: &NumberQuery) -> Result<Register, ()> {
        match value {
            NumberQuery::ControlledCreaturesWithCounterCount(_)
            | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | crate::NumberQuery::ControlledPermanentColorCount
            | crate::NumberQuery::SelectedManaSymbols { .. }
            | crate::NumberQuery::ControlledBasicLandTypeCount
            | NumberQuery::GraveyardCardTypeCount(_)
            | crate::NumberQuery::TimesKicked(_)
            | NumberQuery::ControllerOpponentsAttackedThisCombat
            | NumberQuery::ControllerAttackingCreatureCount
            | NumberQuery::ControlledColoredCreaturesCount(_)
            | NumberQuery::ControllerHandCardCount
            | NumberQuery::ControllerCommanderColorCount
            | NumberQuery::ControlledCreatureCount
            | NumberQuery::AdditionalCostObjectPower
            | NumberQuery::GrantingObjectCounterCount(_)
            | NumberQuery::SourceCounterCount(_) => Err(()),
        }
    }
    fn admit_binary(&mut self, operator: Binary) -> Result<(), ()> {
        match operator {
            Binary::Add => Ok(()),
            Binary::Subtract => Err(()),
        }
    }
    fn binary(
        &mut self,
        operator: Binary,
        left: Register,
        right: Register,
    ) -> Result<Register, ()> {
        self.admit_binary(operator)?;
        let out = next_int_register(self.next_register, ValueType::Int);
        self.operations
            .push(Operation::CheckedAdd { out, left, right });
        Ok(out)
    }
}

pub(super) fn next_int_register(next_register: &mut u16, value_type: ValueType) -> Register {
    let register = Register::new(*next_register, value_type);
    *next_register = next_register.checked_add(1).expect("damage register count");
    register
}

#[cfg(test)]
#[path = "compiler_damage_number_tests.rs"]
mod tests;
