//! Secret votes and numbers, and the near misses that stay refused.
use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::{Operation, SecretVoters, VoteDomain};

fn ballot(text: &str) -> Result<Option<VoteDomain>, String> {
    typed_ballot("Sorcery", text)
}

fn typed_ballot(kind: &str, text: &str) -> Result<Option<VoteDomain>, String> {
    let source = probe_source(kind, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.map_err(|_| format!("{:?}", compiler.audit_nodes(&source)))?;
    let program = &card.abilities.last().expect("an ability").program;
    let domain = program.operations.iter().find_map(|operation| {
        if let Operation::ConstVoteDomain { value, .. } = operation {
            Some(value.clone())
        } else {
            None
        }
    });
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(domain)
}

#[test]
fn a_secret_vote_over_two_words_names_its_voters() {
    let secret = |names: [&str; 2], opponents_only| {
        Some(VoteDomain::Secret {
            names: names.map(str::to_owned).to_vec(),
            opponents_only,
        })
    };
    assert_eq!(
        ballot(
            "Secret council — Each player secretly votes for truth or consequences, then those \
             votes are revealed. You draw cards equal to the number of truth votes. Then choose an \
             opponent at random. Node Probe deals 3 damage to that player for each consequences \
             vote."
        ),
        Ok(secret(["truth", "consequences"], false))
    );
    assert_eq!(
        ballot(
            "Each opponent secretly chooses silence or snitch, then the choices are revealed. If \
             each opponent chose silence, Node Probe deals 4 damage to each of them. If each \
             opponent chose snitch, Node Probe deals 8 damage to each of them. Otherwise, Node \
             Probe deals 12 damage to each opponent who chose silence."
        ),
        Ok(secret(["silence", "snitch"], true))
    );
}

#[test]
fn a_secret_vote_for_a_player_names_who_can_be_named() {
    assert_eq!(
        ballot(
            "Secret council — Each player secretly votes for another player, then those votes are \
             revealed. For each vote you received, draw a card."
        ),
        Ok(Some(VoteDomain::Players { others_only: true }))
    );
    // The players of a loop cannot choose a card from their hands yet.
    assert!(
        ballot(
            "Secret council — Each player secretly votes for a player, then those votes are \
             revealed. Each player draws a card for each vote they received. Each player who \
             received no votes may put a permanent card from their hand onto the battlefield."
        )
        .is_err()
    );
}

#[test]
fn a_secret_number_is_a_hidden_ballot_over_numbers() {
    let numbers = Some(VoteDomain::Number {
        lowest: 0,
        highest: 62,
        voters: SecretVoters::Everyone,
    });
    assert_eq!(
        typed_ballot(
            "Creature",
            "When this creature enters, each player secretly chooses a number. Then those numbers \
             are revealed. Each player with the highest number loses that much life. If you are \
             one of those players, put two +1/+1 counters on this creature."
        ),
        Ok(numbers)
    );
    // A choice after another instruction stays refused.
    assert!(
        typed_ballot(
            "Creature",
            "At the beginning of your upkeep, exile the top three cards of your library. Each \
             opponent secretly chooses a number 0 or greater. Then those numbers are revealed. \
             Choose an opponent with the highest number. Node Probe deals that much damage to \
             them, then they may cast a spell from among those cards without paying its mana \
             cost. You put a card from among them that wasn't cast this way into your hand."
        )
        .is_err()
    );
}
