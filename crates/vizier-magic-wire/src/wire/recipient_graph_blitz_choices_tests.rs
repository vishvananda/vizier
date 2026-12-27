use vizier_magic::state::{BlitzCost, StackChoices};

pub(crate) fn blitz_keeps_bargain_and_evidence_choices_and_wire_tags_distinct() {
    use vizier_magic::{AnalysisHandle, SemanticObjectReference, SemanticObjectReferences};
    let mut native = StackChoices {
        blitzed: BlitzCost::Paid,
        bargained: true.into(),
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
            teamwork_paid: vizier_magic::state::TeamworkPayment::Unpaid,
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
            replicate_payments: std::collections::BTreeMap::default(),
            offspring: vizier_magic::state::OffspringCost::Unpaid,
            casualty_paid: false.into(),
            bargained: true.into(),
            waiver_declined: false,
            buyback_paid: false,
            evoked: false,
            web_slinging: false,
            surged: false.into(),
            emerged: false.into(),
            warped: vizier_magic::state::WarpCost::Unpaid,
            dashed: vizier_magic::state::DashCost::Unpaid,
            freerunning: vizier_magic::state::FreerunningCost::Unpaid,
            prowl: vizier_magic::state::ProwlCost::Unpaid,
            spectacle: vizier_magic::state::SpectacleCost::Unpaid,
            blitzed: BlitzCost::Paid,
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
    for field in ["blitzed", "bargained"] {
        let mut invalid = encoded.clone();
        let choices = invalid.choices.as_mut().unwrap();
        match field {
            "blitzed" => choices.blitzed = 2,
            "bargained" => choices.bargained = 2,
            _ => unreachable!(),
        }
        assert!(super::semantic_references(invalid).is_err());
    }
}
