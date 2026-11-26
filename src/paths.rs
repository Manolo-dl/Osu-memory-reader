// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/instances/osuInstance.ts
//   packages/tosu/src/states/beatmap.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in October 2026: ported from TypeScript to Rust.

use std::path::PathBuf;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// Full paths on disk of the selected beatmap and the folders around it.
///
/// Paths are built from what the game reports and are not checked; a file
/// can be missing if the beatmap was deleted from disk.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "camelCase"))]
#[non_exhaustive]
pub struct BeatmapPaths {
    /// osu! installation folder.
    pub game: PathBuf,
    /// Songs folder.
    pub songs: PathBuf,
    /// Folder of the beatmap set.
    pub folder: PathBuf,
    /// `.osu` file.
    pub osu: PathBuf,
    /// Background image, if the beatmap has one.
    pub background: Option<PathBuf>,
    /// Audio file, if the beatmap has one.
    pub audio: Option<PathBuf>,
}
