//! Original-printing filters use the packed expansion vocabulary.
use oracle_ir_grammar::model::ir;

use super::{Lowered, activation, single_operation, unannounced};

pub(super) fn state_trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, ObjectRef, ObjectSet, PlayerSet};
    if !unannounced(announcement)
        || !matches!(
            single_operation(body)?,
            ir::Operation::Sacrifice {
                players: PlayerSet::All,
                objects: ObjectSet::EventGroup,
                choose: None
            }
        )
    {
        return None;
    }
    let ir::EventSpec::ObjectBecomes(Filter::AllOf(filters)) = event else {
        return None;
    };
    let [
        Filter::NameFirstPrintedIn(printing),
        Filter::Not(source),
        Filter::Not(token),
    ] = filters.as_slice()
    else {
        return None;
    };
    if !matches!(source.as_ref(), Filter::SameObject(ObjectRef::Source))
        || !matches!(token.as_ref(), Filter::Token)
    {
        return None;
    }
    Some(crate::compiler_expansion::state_trigger(expansion(
        *printing,
    )?))
}

pub(super) fn action_restrictions(changes: &[ir::Change]) -> Option<Lowered> {
    use ir::{
        Change::PlayerRule, ObjectFilter::NameFirstPrintedIn, PlayerAction, PlayerRule::Prohibit,
    };
    let [
        PlayerRule(Prohibit(PlayerAction::CastSpell {
            from: None,
            filter: NameFirstPrintedIn(spells),
        })),
        PlayerRule(Prohibit(PlayerAction::PlayLand {
            from: None,
            filter: NameFirstPrintedIn(lands),
        })),
    ] = changes
    else {
        return None;
    };
    let expansion = expansion(*spells).filter(|code| Some(*code) == self::expansion(*lands))?;
    Some(crate::compiler_expansion::restrict_casts_and_lands(
        expansion,
    ))
}

pub(super) fn sacrifice(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::ObjectFilter as Filter;
    unannounced(announcement).then_some(())?;
    let ir::Operation::Sacrifice {
        players: ir::PlayerSet::All,
        objects,
        choose: None,
    } = single_operation(body)?
    else {
        return None;
    };
    let Filter::AllOf(filters) = objects.battlefield_filter()? else {
        return None;
    };
    let ([Filter::NameFirstPrintedIn(printing), Filter::Not(token)]
    | [Filter::Not(token), Filter::NameFirstPrintedIn(printing)]) = filters.as_slice()
    else {
        return None;
    };
    if !matches!(token.as_ref(), Filter::Token) {
        return None;
    }
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    Some(crate::compiler_expansion::sacrifice_original_printings(
        activation,
        additional.into_iter().collect(),
        expansion(*printing)?,
    ))
}

fn expansion(printing: ir::FirstPrinting) -> Option<crate::ExpansionCode> {
    crate::ExpansionCode::from_oracle_name(match printing {
        ir::FirstPrinting::ArabianNights => "Arabian Nights",
        ir::FirstPrinting::Antiquities => "Antiquities",
        ir::FirstPrinting::Homelands => return None,
    })
}
