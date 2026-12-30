// Evaluate additional-cost quantities and staged life payments.
fn projected_player_life(
    initial: CheckedI64,
    game: GameInstanceId,
    player: PlayerId,
    mutations: &[MagicEventKind],
) -> Option<CheckedI64> {
    mutations.iter().try_fold(initial, |life, mutation| {
        let MagicEventKind::LifeChanged {
            game: changed_game,
            player: changed_player,
            before,
            after,
        } = mutation
        else {
            return Some(life);
        };
        if *changed_game != game || *changed_player != player {
            return Some(life);
        }
        (*before == life).then_some(*after)
    })
}

pub(super) fn life_payment_mutation(
    initial: CheckedI64,
    game: GameInstanceId,
    player: PlayerId,
    preceding_mutations: &[MagicEventKind],
    amount: u32,
) -> Option<MagicEventKind> {
    let before = projected_player_life(initial, game, player, preceding_mutations)?;
    let after = before
        .checked_sub(CheckedI64::new(i64::from(amount)))
        .ok()?;
    (after.get() >= 0).then_some(MagicEventKind::LifeChanged {
        game,
        player,
        before,
        after,
    })
}

pub(super) fn evaluate_number(value: &NumberExpr, choices: &StackChoices) -> Option<i64> {
    match value {
        NumberExpr::Constant(value) => Some(*value),
        NumberExpr::Variable(NumberVariable::ChosenX) => choices
            .variables
            .get(&crate::state::VariableId(0))
            .map(|value| value.get()),
        NumberExpr::Variable(
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        )
        | NumberExpr::Extension(
            vizier_content_magic::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | vizier_content_magic::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | vizier_content_magic::NumberQuery::ControlledPermanentColorCount
            | vizier_content_magic::NumberQuery::SelectedManaSymbols { .. }
            | vizier_content_magic::NumberQuery::ControlledBasicLandTypeCount
            | vizier_content_magic::NumberQuery::GraveyardCardTypeCount(_)
            | vizier_content_magic::NumberQuery::TimesKicked(_)
            | vizier_content_magic::NumberQuery::ControllerOpponentsAttackedThisCombat
            | vizier_content_magic::NumberQuery::ControllerAttackingCreatureCount
            | vizier_content_magic::NumberQuery::ControlledColoredCreaturesCount(_)
            | vizier_content_magic::NumberQuery::ControllerHandCardCount
            | vizier_content_magic::NumberQuery::ControllerCommanderColorCount
            | vizier_content_magic::NumberQuery::ControlledCreatureCount
            | vizier_content_magic::NumberQuery::AdditionalCostObjectPower
            | vizier_content_magic::NumberQuery::GrantingObjectCounterCount(_)
            | vizier_content_magic::NumberQuery::SourceCounterCount(_),
        ) => None,
        NumberExpr::Add(left, right) => {
            evaluate_number(left, choices)?.checked_add(evaluate_number(right, choices)?)
        }
        NumberExpr::Subtract(left, right) => {
            evaluate_number(left, choices)?.checked_sub(evaluate_number(right, choices)?)
        }
    }
}
