// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/stable.ts
//   packages/tosu/src/utils/converters.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

use crate::{Hits, Mods, Ruleset};

/// The score shown on the results screen.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "camelCase"))]
#[non_exhaustive]
pub struct ResultScreen {
    /// Online score id (`0` if the score wasn't submitted).
    pub online_id: i64,
    /// Name of the player.
    pub player_name: String,
    /// Mode played.
    pub mode: Option<Ruleset>,
    /// Mods used.
    pub mods: Mods,
    /// Score.
    pub score: i32,
    /// Highest combo.
    pub max_combo: u32,
    /// Judgement counts. Use [`Hits::accuracy`] and [`Hits::grade`] for the
    /// accuracy and grade.
    pub hits: Hits,
    /// When the score was set, as milliseconds since the Unix epoch.
    pub timestamp_ms: i64,
}
