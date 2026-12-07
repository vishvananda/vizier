//! Generated player-safe Protobuf transport and bounded frame validation.

mod frame;
mod player_view;
mod player_view_contract;
mod public_mtg;

pub use frame::{
    FIRST_POLICY_COMMAND_ID, FrameError, FrameErrorKind, MAXIMUM_CLIENT_FRAME_BYTES,
    MAXIMUM_CUSTOM_DECK_CARDS, MAXIMUM_SERVER_FRAME_BYTES, ValidatedClientEnvelope,
    ValidatedServerEnvelope, decode_client_frame, decode_server_frame, validate_client_envelope,
    validate_server_envelope,
};
pub use player_view::{decode_player_view_client, decode_player_view_client_at_delivery};
mod player_view_history;
pub use player_view_contract::{
    MAXIMUM_PLAYER_VIEW_BYTES, MAXIMUM_PLAYER_VIEW_DECK_CARDS, MAXIMUM_PLAYER_VIEW_HISTORY_ANCHORS,
    MAXIMUM_PLAYER_VIEW_HISTORY_BATCHES, MAXIMUM_PLAYER_VIEW_HISTORY_BYTES,
    MAXIMUM_PLAYER_VIEW_PARTICIPANTS, PLAYER_VIEW_HISTORY_CODEC_VERSION,
    PLAYER_VIEW_SCHEMA_VERSION, PRESENTED_PLAYER_VIEW_SCHEMA_VERSION,
};
pub use player_view_history::decode_player_view_history;
pub use public_mtg::{BOOLEAN_FALSE_CARD_NAME, BOOLEAN_TRUE_CARD_NAME, MTG_SCHEMA_VERSION};

#[allow(
    clippy::doc_markdown,
    clippy::large_enum_variant,
    clippy::must_use_candidate,
    reason = "prost owns generated layouts and source outside the workspace"
)]
mod generated {
    include!(concat!(
        env!("VIZIER_CLIENT_PROTOCOL_GENERATED"),
        "/vizier.rs"
    ));
}

pub use generated::vizier;
