//! "You may play a land and cast a permanent spell of each permanent type
//! from your graveyard" (rules 110.4 and 601.2b). Each share is a permission
//! of its own with one use each turn, so the engine's records of uses count
//! them: a card with two types takes the share that its player names, and a
//! used share permits nothing. A land is played with the share of lands and
//! is never cast (rule 305.1).
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;

/// The types whose cards become permanents as their spells resolve, without
/// land (rule 110.4).
const SPELL_TYPES: [CardType; 5] = [
    CardType::Artifact,
    CardType::Battle,
    CardType::Creature,
    CardType::Enchantment,
    CardType::Planeswalker,
];

/// One static for each share, the share of lands first. `None` is another
/// static.
pub(super) fn shares(ability: &ir::Ability) -> Option<Vec<ir::Ability>> {
    let ir::Ability::Static {
        kind,
        affected,
        changes,
    } = ability
    else {
        return None;
    };
    let [
        ir::Change::PlayerRule(ir::PlayerRule::PlayPermission {
            cards:
                ir::ObjectSet::Zone {
                    filter: ir::ObjectFilter::Any,
                    kind: card_kind,
                    scope,
                },
            origins,
            action: ir::CardPlayAction::Either,
            filter: ir::ObjectFilter::Any,
            terms: Some(terms),
            cast_effects: None,
            counter_payment: None,
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    if !matches!(
        terms.limit,
        Some(ir::PlayLimit::OnePerCardType(ir::TypeClass::Permanent))
    ) {
        return None;
    }
    let mut terms = terms.clone();
    terms.limit = Some(ir::PlayLimit::EachTurn(1));
    let share = |action, card_filter| ir::Ability::Static {
        kind: kind.clone(),
        affected: affected.clone(),
        changes: vec![ir::Change::PlayerRule(ir::PlayerRule::PlayPermission {
            cards: ir::ObjectSet::Zone {
                filter: card_filter,
                kind: card_kind.clone(),
                scope: scope.clone(),
            },
            origins: origins.clone(),
            action,
            filter: ir::ObjectFilter::Any,
            terms: Some(terms.clone()),
            cast_effects: None,
            counter_payment: None,
        })],
    };
    let lands = share(ir::CardPlayAction::PlayLand, ir::ObjectFilter::Any);
    let spells = SPELL_TYPES.into_iter().map(|card_type| {
        share(
            ir::CardPlayAction::CastSpell,
            ir::ObjectFilter::CardType(card_type),
        )
    });
    Some(std::iter::once(lands).chain(spells).collect())
}
