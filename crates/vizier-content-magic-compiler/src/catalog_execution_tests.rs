use super::*;
use crate::{CardCompilerInput, CatalogCompiler as PublicCompiler, default_ruleset};

fn compiler<P: OutputPolicy>(base: &Ruleset) -> Compiler<'_, P> {
    Compiler {
        base,
        canonical_hash: Some(Hash256([9; 32])),
        text_policy: CatalogRulesTextPolicy::AllowSyntheticOverlay,
        assembly: Assembly::Fresh,
        admitted_parent: None,
        output: std::marker::PhantomData,
    }
}

#[test]
fn execution_overlays_match_published_graphs_and_keep_synthetic_identity_separate() {
    let (_, base) = PublicCompiler::prepare(Vec::new()).unwrap();
    let parent = vizier_content_magic::AdmittedCatalog::new(&base.catalog, &base.ruleset).unwrap();
    for fixture in [
        include_str!("../../../fixtures/cards/registered-frame-costs.jsonl"),
        include_str!("../../../fixtures/cards/registered-variable-constraints.jsonl"),
        include_str!("../../../fixtures/cards/registered-card-restrictions.jsonl"),
    ] {
        for line in fixture.lines().filter(|line| !line.is_empty()) {
            let input = [CardCompilerInput::Oracle(
                serde_json::from_str(line).unwrap(),
            )];
            let identity = Hash256([9; 32]);
            let published =
                PublicCompiler::append_to_admitted_catalog(&parent, &input, Some(identity))
                    .unwrap();
            let execution =
                PublicCompiler::append_execution_to_admitted_catalog(&parent, &input, identity)
                    .unwrap();
            assert_eq!(execution.catalog, published.catalog);
            assert_eq!(execution.ruleset, published.ruleset);
            assert_eq!(execution.canonical_hash, published.canonical_hash);
            let graph_hash = execution.catalog.canonical_hash();
            assert_eq!(published.frame_syntax.catalog_hash, graph_hash);
            assert_eq!(published.ability_syntax.catalog_hash, graph_hash);
            assert_ne!(graph_hash, identity);
            assert!(
                published
                    .syntax_evidence
                    .uses()
                    .values()
                    .all(|receipt| receipt.carrier_hash == graph_hash)
            );
        }
    }
}

fn card(ruleset: &Ruleset) -> CompiledCard {
    crate::compile_oracle_fixture(
        include_str!("../../../fixtures/cards/registered-frame-costs.jsonl")
            .lines()
            .nth(1)
            .unwrap(),
        ruleset,
    )
    .unwrap()
}

#[test]
fn execution_compilation_keeps_source_and_program_admission_refusals() {
    let ruleset = default_ruleset().unwrap();
    for mutation in 0..3 {
        let mut card = card(&ruleset);
        match mutation {
            0 => card.frame_syntax.clear(),
            1 => card.abilities[0].program.version = u16::MAX,
            2 => card.card.oracle_id.clear(),
            _ => unreachable!(),
        }
        let published = build_admit_and_record(compiler::<Published>(&ruleset), vec![card.clone()])
            .err()
            .unwrap();
        let execution = build_admit_and_record(compiler::<Execution>(&ruleset), vec![card])
            .err()
            .unwrap();
        assert_eq!(execution, published);
    }
}

fn record_mutated<P: OutputPolicy>(
    ruleset: &Ruleset,
    mutation: usize,
) -> Result<P::Output, CatalogCompilationError> {
    use vizier_content_text::syntax::{Recognized, SyntaxForm};

    let input = card(ruleset);
    let draft = compiler::<P>(ruleset).build(vec![input.clone()]).unwrap();
    let Admitted(mut draft) = Compiler::<P>::admit(draft).unwrap();
    let source = input.frame_syntax[0].clone();
    let tampered = match mutation {
        0 => {
            draft.catalog.faces[0].buyback = None;
            None
        }
        1 | 3 => {
            let identity = source.identity();
            let form = SyntaxForm {
                id: if mutation == 1 {
                    "unregistered.probe"
                } else {
                    identity.id
                },
                mechanic: identity.mechanic,
                fixtures: if mutation == 3 {
                    &[]
                } else {
                    identity.fixtures
                },
                recognizer: (),
            };
            Some(
                Recognized {
                    form: &form,
                    value: source.into_value(),
                }
                .into_registered(),
            )
        }
        2 => Some(source.map(|mut source| {
            source.source_start = usize::MAX;
            source
        })),
        _ => unreachable!(),
    };
    if let Some(tampered) = tampered {
        draft.pending[0] =
            crate::catalog_frame_syntax::capture(&input.card, &input.kicker_costs, &tampered)
                .unwrap();
    }
    P::record(draft)
}

#[test]
fn execution_recording_still_checks_frame_bindings_identity_and_source_spans() {
    let ruleset = default_ruleset().unwrap();
    for mutation in 0..4 {
        let published = record_mutated::<Published>(&ruleset, mutation)
            .err()
            .unwrap();
        let execution = record_mutated::<Execution>(&ruleset, mutation)
            .err()
            .unwrap();
        assert_eq!(execution, published);
    }
}
