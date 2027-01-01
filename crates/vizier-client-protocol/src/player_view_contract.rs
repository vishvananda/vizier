//! Versions shared by the lightweight presentation decoder and engine codec.

pub const PLAYER_VIEW_SCHEMA_VERSION: u32 = 12;
pub const PRESENTED_PLAYER_VIEW_SCHEMA_VERSION: u32 = 12;
pub const MAXIMUM_PLAYER_VIEW_BYTES: usize = 32 * 1024 * 1024;
pub const MAXIMUM_PLAYER_VIEW_DECK_CARDS: u32 = 500;
pub const MAXIMUM_PLAYER_VIEW_PARTICIPANTS: usize = 16;
pub const PLAYER_VIEW_HISTORY_CODEC_VERSION: u32 = 7;
pub const MAXIMUM_PLAYER_VIEW_HISTORY_BYTES: usize = 1024 * 1024;
pub const MAXIMUM_PLAYER_VIEW_HISTORY_BATCHES: usize = 64;
pub const MAXIMUM_PLAYER_VIEW_HISTORY_ANCHORS: usize = 1024;
