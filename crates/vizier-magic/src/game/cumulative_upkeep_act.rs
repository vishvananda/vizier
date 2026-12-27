//! The act of paying or not paying a cumulative upkeep (rule 702.24), and of
//! paying an echo cost (rule 702.30a).

use vizier_content_magic::{AbilityDefinition, ResolutionPaymentOutcome};

use super::MagicEngine;
use crate::state::{MagicEventKind, ObjectReference, PerformedKeywordAction, StackAbilityState};

/// The event of the one payment decision of a cumulative upkeep, whatever
/// form the cost has. `None` for another payment, and for a source that has
/// left the battlefield, which has no upkeep to pay.
pub(super) fn performed(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
    outcome: ResolutionPaymentOutcome,
) -> Option<MagicEventKind> {
    let mechanic = engine
        .pack
        .catalog()
        .registries
        .mechanics
        .get(definition.mechanic)?;
    let action = match mechanic.external_id.as_str() {
        "upkeep.cumulative_payment"
        | "upkeep.cumulative_life_payment"
        | "upkeep.cumulative_sacrifice_land_payment" => match outcome {
            ResolutionPaymentOutcome::Paid => PerformedKeywordAction::PayCumulativeUpkeep,
            ResolutionPaymentOutcome::Declined => PerformedKeywordAction::DeclineCumulativeUpkeep,
        },
        "echo.pay_or_sacrifice"
            if outcome == ResolutionPaymentOutcome::Paid && engine.pack.watches_object_acts() =>
        {
            PerformedKeywordAction::PayEcho
        }
        _ => return None,
    };
    let ObjectReference::Live(source) = ability.source else {
        return None;
    };
    engine.state.objects().get(source)?;
    Some(MagicEventKind::KeywordActionPerformed {
        game: engine.state.active_game_id(),
        player: ability.controller,
        action,
        amount: 0,
        object: Some(source),
        other: None,
    })
}
