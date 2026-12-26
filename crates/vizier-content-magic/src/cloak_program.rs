//! Decode the single cloak action's typed source and decision operands.
use vizier_rules::{
    ActionKind, CloakProcedure, Operation, Program, QueryKind, RegionKind, SelectorKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloakInstruction {
    pub procedure: CloakProcedure,
    pub amount: u16,
    pub bound: u16,
    pub tapped: bool,
}

#[must_use]
pub fn decode(program: &Program) -> Option<CloakInstruction> {
    let offset = program.operations.len().checked_sub(5)?;
    let (prefix, tail) = program.operations.split_at(offset);
    let [
        Operation::ConstInt { out: mode, value },
        Operation::ConstInt {
            out: amount,
            value: count,
        },
        Operation::ConstBool {
            out: tapped,
            value: enters_tapped,
        },
        Operation::ApplyAction {
            kind: ActionKind::Cloak,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = tail
    else {
        return None;
    };
    let [cards, player, mode_input, amount_input, tapped_input] = inputs.as_slice() else {
        return None;
    };
    if (mode_input, amount_input, tapped_input) != (mode, amount, tapped) {
        return None;
    }
    let procedure = CloakProcedure::from_tag(*value)?;
    let amount = u16::try_from(*count).ok()?;
    if !procedure.valid_operands(amount, *item_bound, *enters_tapped) {
        return None;
    }
    let valid = match procedure {
        // The cards are a data operand of any lowered set.
        CloakProcedure::ManifestPile => true,
        CloakProcedure::Cards => {
            matches!(prefix,[Operation::ResolveRegion { out:region,kind:RegionKind::Library,owner:Some(owner) },Operation::ConstInt { out:count_register,value },Operation::Select { out,selector:SelectorKind::TopObjectsInRegion,inputs:selection,maximum }] if owner==player && out==cards && selection==&[*region,*count_register] && *value==i64::from(amount) && *maximum==*item_bound && program.parameters==[*player])
        }
        CloakProcedure::TargetAndLibrary => {
            matches!(prefix,[Operation::ValidateTarget {target,target_spec:1},Operation::Query {out:object,kind:QueryKind::TargetObject,inputs:query},Operation::AsObjectSet {out,input}] if query==&[*target] && input==object && out==cards && program.parameters==[*player,*target])
        }
        CloakProcedure::Hand
        | CloakProcedure::InspectedLibraryTop
        | CloakProcedure::DisguiseSubset => {
            prefix.is_empty() && program.parameters == [*player, *cards]
        }
    };
    valid.then_some(CloakInstruction {
        procedure,
        amount,
        bound: *item_bound,
        tapped: *enters_tapped,
    })
}
