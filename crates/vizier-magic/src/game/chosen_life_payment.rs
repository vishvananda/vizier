//! "Pay any amount of life" while an ability resolves. The controller names
//! the amount once, from 0 to their life total, and the payment binds it for
//! the consequence (rules 119.4, 118.3b and 118.12).

use super::query::RulesQuery;
use super::{PendingVariable, rule_query_effect};
use crate::state::{GameInt, MagicEventKind, StackChoices, VariableId};
use vizier_content_magic::ResolutionPaymentCost;
use vizier_core::{ObjectId, PlayerId};

struct Offer {
    payer: PlayerId,
    optional: bool,
}

fn offer(query: RulesQuery<'_>, object: ObjectId) -> Option<Offer> {
    let ability = query.resolution_ability(object)?;
    let payment = query
        .pack
        .catalog()
        .ability(ability.definition)?
        .resolution_payment
        .as_ref()?;
    let ResolutionPaymentCost::AnyLife { optional } = payment.cost else {
        return None;
    };
    let payer = super::triggers::resolution_trigger_player(query, &ability, payment.payer)?;
    Some(Offer { payer, optional })
}

pub(super) fn is_payment(query: RulesQuery<'_>, object: ObjectId) -> bool {
    offer(query, object).is_some()
}

pub(super) fn can_decline(query: RulesQuery<'_>, object: ObjectId) -> bool {
    offer(query, object).is_some_and(|offer| offer.optional)
}

/// The amounts the payer can name. Zero is always payable (rule 119.4b),
/// also while the life total cannot change.
pub(super) fn choice(query: RulesQuery<'_>, object: ObjectId) -> Option<PendingVariable> {
    let payer = offer(query, object)?.payer;
    if !query.player_is_playing(payer) {
        return None;
    }
    let locked = rule_query_effect::player_has_rule(
        query,
        payer,
        rule_query_effect::PLAYER_LIFE_TOTAL_LOCKED,
    );
    let maximum = if locked {
        0
    } else {
        query.player(payer)?.life.get().max(0)
    };
    Some(PendingVariable {
        allowed_values: Vec::new(),
        id: VariableId(0),
        minimum: GameInt::ZERO,
        maximum: GameInt::new(maximum),
    })
}

pub(super) fn selected(
    query: RulesQuery<'_>,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<i64> {
    let range = choice(query, object)?;
    let value = *choices.variables.get(&range.id)?;
    (choices.variables.len() == 1 && range.contains(value)).then_some(value.get())
}

/// The event of the chosen payment. A payment of 0 changes no life total.
pub(super) fn event(
    query: RulesQuery<'_>,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<(PlayerId, i64, Option<MagicEventKind>)> {
    let payer = offer(query, object)?.payer;
    let amount = selected(query, object, choices)?;
    let before = query.player(payer)?.life;
    let after = before.checked_sub(GameInt::new(amount)).ok()?;
    let event = (amount > 0).then(|| MagicEventKind::LifeChanged {
        game: query.address().game,
        player: payer,
        before,
        after,
    });
    Some((payer, amount, event))
}
