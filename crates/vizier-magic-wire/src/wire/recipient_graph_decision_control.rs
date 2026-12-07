//! Structural seat decoding. Checkpoint admission validates membership and
//! continuation subject; a fresh root rederives authority under production rules.
use vizier_core::PlayerId;
use vizier_magic::SemanticDecisionControl;
use vizier_protocol::vizier::recipient::v1::DecisionControl;

pub(super) fn encode(control: SemanticDecisionControl) -> DecisionControl {
    DecisionControl {
        subject: control.subject.0,
        authority: control.authority.0,
    }
}

pub(super) fn decode(control: DecisionControl) -> SemanticDecisionControl {
    SemanticDecisionControl {
        subject: PlayerId(control.subject),
        authority: PlayerId(control.authority),
    }
}
