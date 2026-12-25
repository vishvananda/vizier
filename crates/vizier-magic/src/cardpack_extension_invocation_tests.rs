use super::*;
use crate::CardPackError;
use vizier_content_magic::{
    ModeChoiceDefinition, ModeDefinition, ResolutionNumberChoiceDefinition,
    ResolutionNumberExpression, ResolutionPaymentCost, ResolutionPaymentDefinition,
    ResolutionPaymentOutcome, TriggerPlayer,
};

fn fixture() -> (CardPack, vizier_content_magic_compiler::CompiledCatalog) {
    let parent = CardPack::from_json_lines(r#"{"oracle_id":"10000000-0000-4000-8000-000000001101","name":"Library Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Draw three cards, then put two cards from your hand on top of your library in any order."}"#).unwrap();
    let source: CardSource = serde_json::from_str(r#"{"oracle_id":"10000000-0000-4000-8000-000000001102","name":"New Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Draw a card."}"#).unwrap();
    let compiled = CatalogCompiler::append_to_catalog(
        parent.catalog(),
        parent.ruleset(),
        &[CardCompilerInput::Oracle(source)],
        None,
    )
    .unwrap();
    (parent, compiled)
}

fn number_choice() -> ResolutionNumberChoiceDefinition {
    ResolutionNumberChoiceDefinition {
        variable: 0,
        minimum: ResolutionNumberExpression::Constant(0),
        maximum: ResolutionNumberExpression::Constant(1),
    }
}

#[test]
fn appended_invocations_check_old_programs_in_every_resolution_branch() {
    let (parent, compiled) = fixture();
    let prior = &parent.abilities(parent.id_for_name("Library Spell").unwrap())[0];
    let program = prior.primary_program().unwrap();
    let first = parent.catalog.abilities.len();
    for branch in 0..4 {
        let mut catalog = compiled.catalog.clone();
        let ability = &mut catalog.abilities[first];
        let id = ability.id;
        ability.resolution_number_choice = Some(Box::new(number_choice()));
        match branch {
            0 => ability.programs.resolution = Some(program),
            1 => {
                ability.mode_choice = Some(Box::new(ModeChoiceDefinition {
                    chooser: vizier_content_magic::ModeChooser::default(),
                    branch: None,
                    unchosen: None,
                    allow_repetition: false,
                    commander_both: false,
                    maximum_condition: None,
                    awaken: None,
                    weights: Vec::new(),
                    spree_costs: Vec::new(),
                    cleave: None,
                    overload: None,
                    escalate: None,
                    entwine: None,
                    minimum: 1,
                    maximum: 1,
                    modes: vec![ModeDefinition {
                        resolution_object_choice: None,
                        continuous_programs: Vec::new(),
                        token_definitions: Vec::new(),
                        ordinal: 0,
                        targets: Vec::new(),
                        program,
                    }],
                }));
            }
            2 | 3 => {
                ability.resolution_payment = Some(Box::new(ResolutionPaymentDefinition {
                    cost: ResolutionPaymentCost::AnyAmount,
                    payer: TriggerPlayer::AbilityController,
                    effect_on: ResolutionPaymentOutcome::Paid,
                    preparation_program: (branch == 2).then_some(program),
                    alternate_program: (branch == 3).then_some(program),
                }));
            }
            _ => unreachable!("four resolution paths"),
        }
        assert!(catalog.extends_without_relinking(parent.catalog()));
        let expected = CardPack::from_compiled_catalog(
            catalog.clone(),
            compiled.ruleset.clone(),
            compiled.canonical_hash,
        );
        assert_eq!(
            expected,
            Err(CardPackError::UnsupportedResolutionInvocation {
                ability: id,
                program
            })
        );
        crate::state::profile::begin_transition_counts();
        let actual = CardPack::from_compiled_catalog_extending(
            &parent,
            catalog,
            compiled.ruleset.clone(),
            compiled.canonical_hash,
        );
        let counts = crate::state::profile::finish_transition_counts();
        assert_eq!(actual, expected, "resolution branch {branch}");
        assert_eq!(
            counts.resolution_abilities_verified_at_load,
            compiled.catalog.abilities.len() - first
        );
    }
    // Reusing an old program in a supported new invocation remains legal.
    let mut catalog = compiled.catalog.clone();
    catalog.abilities[first].programs.resolution = Some(program);
    assert!(catalog.extends_without_relinking(parent.catalog()));
    let expected = CardPack::from_compiled_catalog(
        catalog.clone(),
        compiled.ruleset.clone(),
        compiled.canonical_hash,
    )
    .unwrap();
    assert_eq!(
        CardPack::from_compiled_catalog_extending(
            &parent,
            catalog,
            compiled.ruleset,
            compiled.canonical_hash
        )
        .unwrap(),
        expected
    );
}

#[test]
fn changed_old_invocations_force_full_admission_and_keep_first_error() {
    let (parent, compiled) = fixture();
    let prior = &parent.abilities(parent.id_for_name("Library Spell").unwrap())[0];
    let program = prior.primary_program().unwrap();
    let mut catalog = compiled.catalog;
    let prior_index = usize::try_from(prior.id.index()).unwrap();
    catalog.abilities[prior_index].resolution_number_choice = Some(Box::new(number_choice()));
    let first = parent.catalog.abilities.len();
    catalog.abilities[first].programs.resolution = Some(program);
    catalog.abilities[first].resolution_number_choice = Some(Box::new(number_choice()));
    assert!(!catalog.extends_without_relinking(parent.catalog()));
    let expected = CardPack::from_compiled_catalog(
        catalog.clone(),
        compiled.ruleset.clone(),
        compiled.canonical_hash,
    );
    assert_eq!(
        expected,
        Err(CardPackError::UnsupportedResolutionInvocation {
            ability: prior.id,
            program
        })
    );
    crate::state::profile::begin_transition_counts();
    let actual = CardPack::from_compiled_catalog_extending(
        &parent,
        catalog,
        compiled.ruleset,
        compiled.canonical_hash,
    );
    let counts = crate::state::profile::finish_transition_counts();
    assert_eq!(actual, expected);
    assert_eq!(
        counts.resolution_abilities_verified_at_load,
        prior_index + 1
    );
}
