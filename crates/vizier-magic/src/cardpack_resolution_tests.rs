use super::{CardPack, CardPackError};
use vizier_content_magic::{
    ModeChoiceDefinition, ModeDefinition, ResolutionNumberChoiceDefinition,
    ResolutionNumberExpression, ResolutionPaymentCost, ResolutionPaymentDefinition,
    ResolutionPaymentOutcome, TriggerPlayer,
};

#[path = "cardpack_copy_activation_tests.rs"]
mod copy_activation;
#[path = "cardpack_invocation_tests.rs"]
mod invocation;
#[path = "cardpack_resource_sequence_tests.rs"]
mod resource_sequence;
#[path = "cardpack_whole_effect_tests.rs"]
mod whole_effect;

fn pack() -> CardPack {
    CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000971","name":"Library Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Draw three cards, then put two cards from your hand on top of your library in any order."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000972","name":"Library Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Draw two cards, then put a card from your hand on top of your library."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000973","name":"Draw Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Draw a card."}"#,
    ))
    .unwrap()
}

fn number_choice() -> ResolutionNumberChoiceDefinition {
    ResolutionNumberChoiceDefinition {
        variable: 0,
        minimum: ResolutionNumberExpression::Constant(0),
        maximum: ResolutionNumberExpression::Constant(1),
    }
}

#[test]
fn live_resolution_rejects_separate_number_staging_at_admission() {
    attached_packet::assert_admission();
    let pack = pack();
    for name in ["Library Spell", "Library Device"] {
        let mut catalog = pack.catalog().clone();
        let ability = pack.abilities(pack.id_for_name(name).unwrap())[0].id;
        let definition = &mut catalog.abilities[usize::try_from(ability.index()).unwrap()];
        let program = definition.primary_program().unwrap();
        definition.resolution_number_choice = Some(Box::new(number_choice()));
        let hash = catalog.canonical_hash();
        assert_eq!(
            CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash).unwrap_err(),
            CardPackError::UnsupportedResolutionInvocation { ability, program },
            "unsupported staging must reject before executing {name}"
        );
    }
}

#[test]
fn live_mode_rejects_separate_number_staging_at_admission() {
    let pack = pack();
    let mut catalog = pack.catalog().clone();
    let source = &pack.abilities(pack.id_for_name("Library Spell").unwrap())[0];
    let program = source.primary_program().unwrap();
    let draw = pack.abilities(pack.id_for_name("Draw Device").unwrap())[0]
        .primary_program()
        .unwrap();
    let ability = &mut catalog.abilities[usize::try_from(source.id.index()).unwrap()];
    ability.programs.resolution = Some(draw);
    ability.mode_choice = Some(Box::new(ModeChoiceDefinition {
        chooser: vizier_content_magic::ModeChooser::default(),
        branch: None,
        unchosen: None,
        allow_repetition: false,
        commander_both: false,
        maximum_condition: None,
        weights: Vec::new(),
        spree_costs: Vec::new(),
        awaken: None,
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
            targets: vec![],
            program,
        }],
    }));
    ability.resolution_number_choice = Some(Box::new(number_choice()));
    let hash = catalog.canonical_hash();
    assert_eq!(
        CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash).unwrap_err(),
        CardPackError::UnsupportedResolutionInvocation {
            ability: source.id,
            program
        }
    );
}

#[test]
fn live_payment_branches_reject_at_admission() {
    let pack = pack();
    for preparation in [false, true] {
        let mut catalog = pack.catalog().clone();
        let source = &pack.abilities(pack.id_for_name("Library Device").unwrap())[0];
        let program = source.primary_program().unwrap();
        let draw = pack.abilities(pack.id_for_name("Draw Device").unwrap())[0]
            .primary_program()
            .unwrap();
        let ability = &mut catalog.abilities[usize::try_from(source.id.index()).unwrap()];
        ability.programs.resolution = Some(draw);
        ability.resolution_payment = Some(Box::new(ResolutionPaymentDefinition {
            cost: ResolutionPaymentCost::AnyAmount,
            payer: TriggerPlayer::AbilityController,
            effect_on: ResolutionPaymentOutcome::Paid,
            preparation_program: preparation.then_some(program),
            alternate_program: (!preparation).then_some(program),
        }));
        let hash = catalog.canonical_hash();
        assert_eq!(
            CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash).unwrap_err(),
            CardPackError::UnsupportedResolutionInvocation {
                ability: source.id,
                program
            }
        );
    }
}

#[path = "cardpack_attached_packet_tests.rs"]
mod attached_packet;
