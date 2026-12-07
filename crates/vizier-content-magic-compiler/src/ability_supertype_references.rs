//! Registry leaves used by selected characteristic operations as well as selectors.
use crate::{StaticPermanentEffect, StaticPermanentSelector};
pub(super) fn selected<'a>(
    selector: &'a StaticPermanentSelector,
    effects: &'a [StaticPermanentEffect],
) -> impl Iterator<Item = &'static str> + 'a {
    selector
        .supertype
        .map(crate::Supertype::oracle_name)
        .into_iter()
        .chain(effects.iter().filter_map(|effect| match effect {
            StaticPermanentEffect::GrantSupertype(kind)
            | StaticPermanentEffect::RemoveSupertype(kind) => Some(kind.oracle_name()),
            _ => None,
        }))
}
