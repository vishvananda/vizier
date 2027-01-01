//! Terms of a permission that a resolution grants: an exile rider, the cards
//! of a mill and a deadline at an end step (rules 514.2, 601.3, 611.2c,
//! 614.1a and 701.17c).

use crate::gather::Gather as _;
use vizier_rules::choice_prefix::{staged_choice, staged_sequence, waiting_positions};
use vizier_rules::{
    DurationKind, DurationPlayer, DurationStep, Operation, PlayPermissionCards, PlayZone,
};
use vizier_rules::{EntryTerm, PlayTerms};

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source(type_line, text);
    let (_, card) = grammar.compile_with_path(&input, &rules);
    card.map_err(|error| format!("{error:?}"))
}

/// The zone, the exile term and the deadline of every grant of a card.
fn grants(card: &crate::CompiledCard) -> Vec<(PlayZone, bool, Option<DurationKind>)> {
    card.abilities
        .iter()
        .flat_map(|ability| {
            let operations = &ability.program.operations;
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
                        return None;
                    };
                    let terms = permission.terms;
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
                    Some((
                        permission.zone,
                        terms.graveyard == vizier_rules::SpellGraveyard::Exile,
                        duration,
                    ))
                })
                .gather::<Vec<_>>()
        })
        .gather()
}

fn grant_of(type_line: &str, text: &str) -> (PlayZone, bool, Option<DurationKind>) {
    let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let mut found = grants(&card);
    assert_eq!(found.len(), 1, "{text}: {found:?}");
    found.remove(0)
}

#[test]
fn an_exile_rider_is_a_term_of_the_grant() {
    assert_eq!(
        grant_of(
            "Sorcery",
            "You may cast target instant or sorcery card from your graveyard this turn. If that spell would be put into your graveyard, exile it instead.",
        ),
        (
            PlayZone::Graveyard,
            true,
            Some(DurationKind::UntilEndOfTurn)
        )
    );
    assert_eq!(
        grant_of(
            "Sorcery",
            "You may cast target instant or sorcery card from your graveyard this turn.",
        ),
        (
            PlayZone::Graveyard,
            false,
            Some(DurationKind::UntilEndOfTurn)
        )
    );
}

#[test]
fn a_grant_names_the_cards_of_the_mill_of_its_controller() {
    assert_eq!(
        grant_of(
            "Artifact",
            "When this artifact enters, mill a card. You may play that card this turn.",
        ),
        (
            PlayZone::GraveyardOrExile,
            false,
            Some(DurationKind::UntilEndOfTurn)
        )
    );
}

#[test]
fn a_mill_of_another_player_grants_nothing() {
    let text = "Target opponent mills a card. You may play that card this turn.";
    let refused = compile("Sorcery", text);
    assert!(refused.is_err(), "{text}: {refused:?}");
}

#[test]
fn a_deadline_at_the_next_end_step_is_its_own_duration() {
    assert_eq!(
        grant_of(
            "Sorcery",
            "Exile the top card of your library. You may play that card until your next end step.",
        ),
        (
            PlayZone::Exile,
            false,
            Some(DurationKind::UntilNextStep {
                player: DurationPlayer::EffectController,
                step: DurationStep::End,
            })
        )
    );
}

#[test]
fn a_rebuild_keeps_the_arrivals_that_an_offer_reads() {
    let text = "When this creature enters, exile the top card of your library. You may cast that card. If you don't, this creature deals 2 damage to each opponent.";
    let card = compile("Creature — Human", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let program = &card.abilities[0].program;
    assert!(staged_sequence(program), "{text}");
    let positions = waiting_positions(program).expect("no loop holds the offer");
    let staged = staged_choice(program, &positions[0]).expect("the offer can be rebuilt");
    // The state after the exile does not hold the capture of its arrivals.
    assert!(!staged.kept.is_empty(), "{text}: {staged:?}");
}

#[test]
fn a_static_permission_holds_its_terms_and_its_added_cost() {
    let cases = [
        (
            "You may cast artifact spells from your graveyard by paying 3 life in addition to paying their other costs. If you cast a spell this way, that artifact enters with a finality counter on it.",
            EntryTerm::Finality,
            false,
        ),
        (
            "Once during each of your turns, you may cast an instant or sorcery spell from your graveyard by sacrificing a creature in addition to paying its other costs. If a spell cast this way would be put into your graveyard, exile it instead.",
            EntryTerm::None,
            true,
        ),
    ];
    for (text, entry, exiles) in cases {
        let card =
            compile("Creature — Human", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let found = card.abilities.iter().find_map(|ability| {
            ability.program.operations.iter().find_map(|operation| {
                if let Operation::EmitPlayPermission { permission, .. } = operation {
                    Some((permission.terms, ability.spec.additional_costs.len()))
                } else {
                    None
                }
            })
        });
        let expected = PlayTerms {
            entry,
            graveyard: if exiles {
                vizier_rules::SpellGraveyard::Exile
            } else {
                vizier_rules::SpellGraveyard::Unchanged
            },
            ..PlayTerms::NORMAL
        };
        assert_eq!(found, Some((expected, 1)), "{text}");
        // The pack admits a static ability that adds a cost to its casts.
        let rules = crate::default_ruleset().unwrap();
        let bytes = crate::artifact::encode_structured_fixture_artifact(vec![card], &rules)
            .unwrap_or_else(|error| panic!("{text}: {error:?}"));
        crate::load_cardpack(&bytes).unwrap_or_else(|error| panic!("{text}: {error:?}"));
    }
}
