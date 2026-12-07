use super::{TokenBuilder, append_colors};
use crate::TargetPredicate;

pub(super) fn append(output: &mut TokenBuilder, predicate: &TargetPredicate) {
    let (colors, suffix) = match predicate {
        TargetPredicate::SpellColors(colors) => (colors, " spell"),
        TargetPredicate::SpellOrPermanentColors(colors) => (colors, " spell or permanent"),
        TargetPredicate::SpellOrCreatureColors(colors) => (colors, " spell or creature"),
        TargetPredicate::SourceControllerGraveyardCreatureWithMutate => {
            output.text("creature card with mutate in your graveyard");
            return;
        }
        _ => unreachable!("casting target phrase dispatch"),
    };
    append_colors(output, colors);
    output.text(suffix);
}
