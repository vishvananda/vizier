//! Permissions that a resolving spell gives for the cards of an earlier
//! instruction (rules 400.7, 601.3 and 611.2c).

use crate::gather::Gather as _;
use vizier_rules::{
    DurationKind, DurationPlayer, DurationStep, GrantMana, Operation, PlayActions,
    PlayPermissionCards, PlayTerms, PlayZone,
};

fn compile(text: &str) -> Result<crate::CompiledCard, String> {
    compile_as("Sorcery", text)
}

fn compile_as(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source(type_line, text);
    let (_, card) = grammar.compile_with_path(&input, &rules);
    card.map_err(|error| format!("{error:?}"))
}

/// The actions and deadline of every grant of the spell.
fn grants(card: &crate::CompiledCard) -> Vec<(PlayActions, Option<DurationKind>)> {
    let operations = &card.abilities[0].program.operations;
    operations
        .iter()
        .filter_map(|operation| {
            let Operation::EmitPlayPermission {
                permission, inputs, ..
            } = operation
            else {
                return None;
            };
            let PlayPermissionCards::Granted = permission.cards else {
                panic!("a resolving spell grants: {permission:?}");
            };
            let expiry = *inputs.last()?;
            let duration = operations.iter().find_map(|operation| {
                if let Operation::ConstDuration { out, value } = operation
                    && *out == expiry
                {
                    Some(value.clone())
                } else {
                    None
                }
            });
            Some((permission.actions, duration))
        })
        .gather()
}

#[test]
fn an_exile_and_a_permission_are_two_instructions() {
    let next_turn = DurationKind::UntilNextStep {
        player: DurationPlayer::EffectController,
        step: DurationStep::Cleanup,
    };
    for (text, actions, duration) in [
        (
            "Exile the top card of your library. You may play that card this turn.",
            PlayActions::LandsAndSpells,
            DurationKind::UntilEndOfTurn,
        ),
        (
            "Exile the top two cards of your library. Until the end of your next turn, you may play those cards.",
            PlayActions::LandsAndSpells,
            next_turn,
        ),
        (
            "Target opponent exiles the top card of their library. You may play that card this turn.",
            PlayActions::LandsAndSpells,
            DurationKind::UntilEndOfTurn,
        ),
    ] {
        let card = compile(text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert_eq!(grants(&card), [(actions, Some(duration))], "{text}");
    }
}

#[test]
fn a_waived_cost_and_a_spending_rule_are_terms_of_the_grant() {
    for (type_line, text, free, mana) in [
        (
            "Creature — Zombie Ninja",
            "Whenever this creature deals combat damage to a player, that player exiles the top two cards of their library. Until end of turn, you may play those cards without paying their mana costs.",
            true,
            GrantMana::Normal,
        ),
        (
            "Creature — Lizard Rogue",
            "Whenever this creature attacks, exile the top card of each player's library. You may play those cards this turn, and you may spend mana as though it were mana of any color to cast those spells.",
            false,
            GrantMana::AnyColor,
        ),
    ] {
        let card = compile_as(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let terms = card.abilities[0]
            .program
            .operations
            .iter()
            .filter_map(|operation| {
                let Operation::EmitPlayPermission { permission, .. } = operation else {
                    return None;
                };
                let PlayPermissionCards::Granted = permission.cards else {
                    return None;
                };
                Some(permission.terms)
            })
            .gather::<Vec<_>>();
        let expected = PlayTerms {
            free,
            life: false,
            mana,
            ..PlayTerms::NORMAL
        };
        assert_eq!(terms, [expected], "{text}");
    }
}

#[test]
fn a_target_card_of_the_controllers_graveyard_takes_the_permission() {
    let card =
        compile("Choose target artifact card in your graveyard. You may cast that card this turn.")
            .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        grants(&card),
        [(PlayActions::Spells, Some(DurationKind::UntilEndOfTurn))]
    );
    // The offers read no other player's graveyard.
    assert!(
        compile(
            "Choose target artifact card in an opponent's graveyard. You may cast that card this turn."
        )
        .is_err()
    );
}

#[test]
fn a_milled_card_can_be_played_from_the_graveyard() {
    let card = compile("Mill a card. You may play that card this turn.").unwrap();
    assert_eq!(
        grants(&card),
        [(
            PlayActions::LandsAndSpells,
            Some(DurationKind::UntilEndOfTurn)
        )]
    );
    let zones: Vec<PlayZone> = card.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::EmitPlayPermission { permission, .. } = operation {
                Some(permission.zone)
            } else {
                None
            }
        })
        .gather();
    assert_eq!(zones, [PlayZone::GraveyardOrExile]);
}

#[test]
fn a_permission_outside_exile_or_past_the_reader_is_refused() {
    // The grant reads only the mill of its own controller. The binding of the
    // text refuses another player's graveyard before the grant reads it.
    let error =
        compile("Target opponent mills a card. You may play that card this turn.").unwrap_err();
    assert!(
        error.contains("play permission card set falls outside its origins"),
        "{error}"
    );
    // A player who is not looking cannot have the permission yet.
    let text = "Exile the top card of your library face down. You may play that card this turn.";
    assert!(compile(text).is_err(), "{text}");
}
