//! Mix-bus lane state as the panel remembers it between launches.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Number of mix-bus slots the panel remembers lane state for. Mirrors the
/// engine's `MAX_MIX_SLOTS` (8); slots 0/1 are the transition pair, so the
/// lane editor addresses slots 2..`LANE_SLOTS - 1`.
pub const LANE_SLOTS: usize = 8;

/// One mix-bus lane as the panel remembers it: which source it carries and the
/// trim it applies. Both halves are persisted — the source so the lane comes
/// back on the next launch, the trim so it returns at the same level, pan and
/// mute.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaneState {
    /// File the lane plays, or `None` for an empty slot. Lane sources are files
    /// because the engine opens a decoder per lane; the panel restores them
    /// into the same slot on the next launch.
    pub source: Option<PathBuf>,
    /// Linear lane gain in `[0, 1]` (the engine's lane-gain bound).
    pub gain: f32,
    /// Pan in `[-1, 1]`.
    pub pan: f32,
    /// Whether the lane contributes silence.
    pub muted: bool,
    /// Whether the lane is attached at all.
    pub active: bool,
}

impl Default for LaneState {
    fn default() -> Self {
        Self {
            source: None,
            gain: 1.0,
            pan: 0.0,
            muted: false,
            active: true,
        }
    }
}

impl LaneState {
    /// Whether this lane is the factory value (no source, nothing to replay).
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

pub(super) fn default_lanes() -> [LaneState; LANE_SLOTS] {
    std::array::from_fn(|_| LaneState::default())
}
