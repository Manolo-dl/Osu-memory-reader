// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/stable.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// State of the tournament manager (the `osu! -tournament` client).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "camelCase"))]
#[non_exhaustive]
pub struct Tourney {
    /// State the manager shares with the spectator clients over IPC.
    pub ipc_state: i32,
    /// Best of N.
    pub best_of: i32,
    /// Left (red) team.
    pub left: TourneyTeam,
    /// Right (blue) team.
    pub right: TourneyTeam,
    /// Whether the stars (points) are shown.
    pub stars_visible: bool,
    /// Whether the scores are shown.
    pub score_visible: bool,
}

/// One side of the [`Tourney`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "camelCase"))]
#[non_exhaustive]
pub struct TourneyTeam {
    /// Team name.
    pub name: String,
    /// Points won in the match.
    pub stars: i32,
    /// Score of the current map.
    pub score: i32,
}

/// A message of the `#multiplayer` channel in the tournament manager.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "camelCase"))]
#[non_exhaustive]
pub struct ChatMessage {
    /// Time as the chat shows it, e.g. `18:04`.
    pub time: String,
    /// Sender.
    pub name: String,
    /// Text. `!mp` commands are included.
    pub content: String,
}

/// The user a tournament spectator client is watching.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "camelCase"))]
#[non_exhaustive]
pub struct TourneyUser {
    /// User id.
    pub id: i32,
    /// Username.
    pub name: String,
    /// Country code.
    pub country: String,
    /// Accuracy in percent.
    pub accuracy: f64,
    /// Ranked score.
    pub ranked_score: i64,
    /// Play count.
    pub play_count: i32,
    /// Global rank.
    pub global_rank: i32,
    /// Performance points.
    pub pp: i32,
}
