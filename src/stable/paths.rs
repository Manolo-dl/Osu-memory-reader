// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/instances/osuInstance.ts
//   packages/tosu/src/states/beatmap.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in October 2026: ported from TypeScript to Rust.

//! Paths on disk of the beatmap files, from the songs folder in the settings.

use std::path::{Path, PathBuf};

use crate::process::Process;
use crate::{Beatmap, BeatmapPaths};

/// Mirrors tosu: the songs folder comes from the game settings and is relative
/// to the game folder unless it is absolute. `raw_songs` empty means `Songs`.
pub(crate) fn resolve(process: &Process, game: PathBuf, raw_songs: &str, beatmap: &Beatmap) -> BeatmapPaths {
    let songs = songs_folder(process, &game, raw_songs);

    let folder = songs.join(process.host_path(&beatmap.folder));
    let file_in_folder = |name: &str| (!name.is_empty()).then(|| folder.join(process.host_path(name)));

    BeatmapPaths {
        osu: folder.join(process.host_path(&beatmap.filename)),
        background: file_in_folder(&beatmap.background_filename),
        audio: file_in_folder(&beatmap.audio_filename),
        game,
        songs,
        folder,
    }
}

/// `raw_songs` relative to `game` unless absolute; empty means `Songs`.
pub(crate) fn songs_folder(process: &Process, game: &Path, raw_songs: &str) -> PathBuf {
    match raw_songs.trim() {
        "" => game.join("Songs"),
        raw => {
            let path = process.host_path(raw);
            if path.is_absolute() { path } else { game.join(path) }
        }
    }
}
