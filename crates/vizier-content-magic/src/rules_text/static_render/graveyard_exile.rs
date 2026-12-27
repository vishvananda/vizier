use vizier_rules::ObjectPredicate;

use crate::{CardNameId, RegionCardType, RulesTextErrorKind, RulesTextToken, StaticGraveyardExile};

/// The printed form of the two replacements that the renderer knows.
pub(super) fn render(
    name: CardNameId,
    rule: &StaticGraveyardExile,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    // Neither printed form states counters of the arrival.
    if rule.counters.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "graveyard replacement with counters",
        ));
    }
    if rule.of_source_anywhere() && !rule.cards_only {
        return Ok(vec![
            RulesTextToken::Text("If ".to_owned()),
            RulesTextToken::CardName(name),
            RulesTextToken::Text(
                " would be put into a graveyard from anywhere, exile it instead.".to_owned(),
            ),
        ]);
    }
    let spells = RegionCardType::Instant.runtime_bit() | RegionCardType::Sorcery.runtime_bit();
    if rule.cards_only
        && !rule.from_battlefield
        && rule.predicate.as_ref().and_then(card_types) == Some(spells)
    {
        return Ok(vec![RulesTextToken::Text(
            "If an instant or sorcery card would be put into a graveyard from anywhere, exile it instead."
                .to_owned(),
        )]);
    }
    Err(RulesTextErrorKind::InvalidProgramShape(
        "described graveyard replacement",
    ))
}

/// The card types of which a predicate that tests only types takes any.
fn card_types(predicate: &ObjectPredicate) -> Option<u8> {
    if let ObjectPredicate::CardTypes(mask) = predicate {
        return Some(*mask);
    }
    if let ObjectPredicate::All(members) = predicate
        && let [only] = members.as_slice()
    {
        return card_types(only);
    }
    let ObjectPredicate::Any(members) = predicate else {
        return None;
    };
    members
        .iter()
        .try_fold(0, |mask, member| Some(mask | card_types(member)?))
}
