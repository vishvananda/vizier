use crate::{AbilityAst, NumberExpr};

pub(crate) fn bushido(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        super::combat_relation::source_combat_block_pump(
            NumberExpr::Constant(amount),
            NumberExpr::Constant(amount),
        ),
        "keyword.bushido",
        "keyword.bushido",
    )
}

#[cfg(test)]
pub(crate) mod tests;
