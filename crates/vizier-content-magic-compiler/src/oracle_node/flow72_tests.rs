//! Secret choices of objects and numbers, and the near misses that stay
//! refused.
use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::{Operation, SecretVoters, VoteDomain};

fn domain(kind: &str, text: &str) -> Result<Option<VoteDomain>, String> {
    let source = probe_source(kind, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.map_err(|_| format!("{:?}", compiler.audit_nodes(&source)))?;
    let domain = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .find_map(|operation| {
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
fn a_secret_choice_of_objects_names_its_choosers_and_candidates() {
    assert_eq!(
        domain(
            "Sorcery",
            "Each player secretly chooses a creature they control and a creature they don't \
             control. Then those choices are revealed. Destroy each creature chosen this way."
        ),
        Ok(Some(VoteDomain::Chosen {
            voters: SecretVoters::Everyone,
            own_and_other: true,
        }))
    );
    assert_eq!(
        domain(
            "Creature",
            "When this creature enters, you and target opponent each secretly choose a creature \
             that player controls. Then those choices are revealed, and that player sacrifices \
             those creatures."
        ),
        Ok(Some(VoteDomain::Chosen {
            voters: SecretVoters::ControllerAndTarget,
            own_and_other: false,
        }))
    );
}
