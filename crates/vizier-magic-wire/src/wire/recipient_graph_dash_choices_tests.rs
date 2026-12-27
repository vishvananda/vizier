use vizier_magic::state::{DashCost, StackChoices};

#[test]
fn dash_keeps_bargain_and_evidence_choices_and_wire_tags_distinct() {
    use vizier_magic::{AnalysisHandle, SemanticObjectReference, SemanticObjectReferences};
    crate::wire::prowl_cost::tests::election_roundtrips_and_refuses_unknown_tags();
    crate::wire::spectacle_cost::tests::election_roundtrips_and_refuses_unknown_tags();
    crate::wire::freerunning_cost::tests::election_roundtrips_and_refuses_unknown_tags();
    let mut native = StackChoices {
        dashed: DashCost::Paid,
        bargained: true.into(),
        casualty_paid: false.into(),
        ..Default::default()
    };
    native.set_collect_evidence(Some((3, Vec::new())));
    assert_eq!(
        crate::wire::object::decode_choices(crate::wire::object::encode_choices(&native)).unwrap(),
        native
    );
    let value = SemanticObjectReferences {
        source_control_epoch: None,
        spell_is_copy: false,
        source: None,
        sneak_defender: None,
        choices: Some(vizier_magic::SemanticAnnouncementChoices {
            offered: None,
            offspring: crate::state::OffspringCost::Unpaid,
            collect_evidence: Some((3, vec![SemanticObjectReference::Present(AnalysisHandle(7))])),
            splices: Vec::new(),
            mode_chooser: None,
            target_chooser: None,
            cost_recipient: None,
            gift: vizier_magic::state::GiftPromise::Unannounced,
            main_phase_caster: None,
            held_as_cast: false,
            cast_outside_sorcery_timing: vizier_magic::state::CastTiming::Sorcery,
            times_kicked: 0,
            second_kicker: vizier_magic::state::SecondKickerPayment::default(),
            replicate_payments: std::collections::BTreeMap::new(),
            bargained: true.into(),
            teamwork_paid: false.into(),
            casualty_paid: false.into(),
            waiver_declined: false,
            buyback_paid: false,
            evoked: false,
            web_slinging: false,
            surged: false.into(),
            emerged: false.into(),
            warped: vizier_magic::state::WarpCost::Unpaid,
            blitzed: vizier_magic::state::BlitzCost::Unpaid,
            dashed: DashCost::Paid,
            freerunning: vizier_magic::state::FreerunningCost::Unpaid,
            prowl: vizier_magic::state::ProwlCost::Unpaid,
            spectacle: vizier_magic::state::SpectacleCost::Unpaid,
            sneak: None,
            modes: Vec::new(),
            empty_modes_selected: false,
            variables: Vec::new(),
            restrictions: Vec::new(),
            divisions: Vec::new(),
        }),
        paid_cost: None,
        activated: None,
        triggered: None,
        inherent: None,
        target_groups: Vec::new(),
        ordered: Vec::new(),
    };
    let encoded = super::references(&value).unwrap();
    assert_eq!(super::semantic_references(encoded.clone()).unwrap(), value);
    for field in ["dashed", "bargained"] {
        let mut invalid = encoded.clone();
        let choices = invalid.choices.as_mut().unwrap();
        match field {
            "dashed" => choices.dashed = 2,
            "bargained" => choices.bargained = 2,
            _ => unreachable!(),
        }
        assert!(super::semantic_references(invalid).is_err());
    }
}
