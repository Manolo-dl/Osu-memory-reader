// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/stable.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

use crate::{Hits, Mods};

/// The leaderboard shown on the left during gameplay.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "camelCase"))]
#[non_exhaustive]
pub struct Leaderboard {
    /// Whether it is shown (the player can hide it with Tab).
    pub visible: bool,
    /// The player's own entry, updated live.
    pub player: Option<LeaderboardEntry>,
    /// All entries, in leaderboard order. Includes the player's.
    pub entries: Vec<LeaderboardEntry>,
}

/// One score of the [`Leaderboard`].
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "camelCase"))]
#[non_exhaustive]
pub struct LeaderboardEntry {
    /// User id, `0` when unknown.
    pub user_id: i32,
    /// Name.
    pub name: String,
    /// Score.
    pub score: i32,
    /// Combo.
    pub combo: u32,
    /// Highest combo.
    pub max_combo: u32,
    /// Mods.
    pub mods: Mods,
    /// Judgement counts. Gekis and katus are always zero here.
    pub hits: Hits,
    /// Position, starting at 1.
    pub position: i32,
    /// Team in multiplayer (`0` none, `1` blue, `2` red).
    pub team: i32,
    /// Whether the player is still alive (multiplayer).
    pub is_passing: bool,
}
