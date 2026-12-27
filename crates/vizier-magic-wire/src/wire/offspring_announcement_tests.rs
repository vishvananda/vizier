//! The independent recipient payload retains the additional-cost election.
use super::{references, semantic_references};
use vizier_magic::state::{GiftPromise, OffspringCost, WarpCost};
use vizier_magic::{SemanticAnnouncementChoices, SemanticObjectReferences};

pub(in crate::wire) fn paid_election_roundtrips_and_unknown_recipient_tag_refuses() {
    for offspring in [OffspringCost::Unpaid, OffspringCost::Paid] {
        let value = SemanticObjectReferences {
            source_control_epoch: None,
            spell_is_copy: false,
            sneak_defender: None,
            source: None,
            choices: Some(SemanticAnnouncementChoices {
                offered: None,
                teamwork_paid: vizier_magic::state::TeamworkPayment::Unpaid,
                collect_evidence: None,
                bargained: false.into(),
                blitzed: vizier_magic::state::BlitzCost::Unpaid,
                casualty_paid: false.into(),
                dashed: crate::state::DashCost::Unpaid,
                freerunning: crate::state::FreerunningCost::Unpaid,
                prowl: crate::state::ProwlCost::Unpaid,
                spectacle: crate::state::SpectacleCost::Unpaid,
                splices: Vec::new(),
                mode_chooser: None,
                target_chooser: None,
                cost_recipient: None,
                gift: GiftPromise::Unannounced,
                main_phase_caster: None,
                held_as_cast: false,
                cast_outside_sorcery_timing: vizier_magic::state::CastTiming::Sorcery,
                times_kicked: 0,
                second_kicker: vizier_magic::state::SecondKickerPayment::default(),
                replicate_payments: std::collections::BTreeMap::new(),
                waiver_declined: false,
                buyback_paid: false,
                evoked: false,
                web_slinging: false,
                surged: false.into(),
                emerged: false.into(),
                offspring,
                warped: WarpCost::Unpaid,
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
        let encoded = references(&value).unwrap();
        assert_eq!(semantic_references(encoded.clone()).unwrap(), value);
        let mut unknown = encoded;
        unknown.choices.as_mut().unwrap().offspring = 2;
        assert!(semantic_references(unknown).is_err());
    }
}
