use super::{
    AbilityDefinition, AbilityZone, ProgramDecoder, RulesTextErrorKind, RulesTextToken,
    TargetChooser, TargetPredicate, TokenBuilder, append_card_type_list,
};

pub(super) fn render_target_group_move(
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    let target_group = decoder.move_target_group_to_library_in_chosen_order()?;
    let [player, cards] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "player and dependent card target groups",
        ));
    };
    let TargetPredicate::TargetPlayerZoneCards {
        zone: AbilityZone::Graveyard,
        card_types,
        player_target_group: 1,
    } = &cards.predicate
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target-player graveyard cards",
        ));
    };
    if !matches!(player.predicate, TargetPredicate::Player)
        || target_group != 2
        || cards.minimum != 0
        || cards.maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || !cards.distinct
        || cards.chooser != TargetChooser::AbilityController
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "dependent chosen-order target contract",
        ));
    }
    output.text("Put any number of target ");
    append_card_type_list(&mut output, card_types, "or");
    output.text(if card_types.is_empty() {
        "cards"
    } else {
        " cards"
    });
    output.text(" from target player's graveyard on top of their library in any order.");
    Ok(output.finish())
}
