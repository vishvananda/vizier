//! Disguise shares morph's special actions, with a separate copiable ward profile.

use crate::AbilityAst;

/// A granted-only definition: the printed face never owns ward. The face-down
/// characteristic profile installs this ordinary typed ward trigger instead.
pub(super) fn granted_ward(
    mechanic: &str,
    ordinal: usize,
) -> Option<(u32, AbilityAst, &'static str, &'static str)> {
    if mechanic != "disguise" && mechanic != "cloak" {
        return None;
    }
    let (ast, syntax, _) = crate::compiler_ward::ward(crate::ResolutionPaymentCostSpec::Fixed(
        crate::ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Generic(2)],
        },
    ));
    Some((
        u32::MAX - u32::try_from(ordinal).ok()?,
        ast,
        syntax,
        if mechanic == "cloak" {
            "cloak.ward"
        } else {
            "disguise.ward"
        },
    ))
}

#[cfg(test)]
#[path = "compiler_disguise_tests.rs"]
pub(crate) mod tests;
