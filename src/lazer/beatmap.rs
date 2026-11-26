// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/lazer.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust; the beatmap is
// cached by checksum, and its file names point to their hashed files.

//! The selected beatmap, and where lazer stores its files.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::game::{Game, MAX_ITEMS, bindable_ref, list_items};
use super::state::ruleset_id;
use crate::process::dotnet::DotNet64;
use crate::{Beatmap, BeatmapPaths, Error, RankedStatus, Result, Ruleset};

/// The last beatmap read: rereading it all on every poll would take dozens of
/// reads, and it rarely changes.
#[derive(Default)]
pub(crate) struct BeatmapCache(Mutex<Option<Cached>>);

#[derive(Clone)]
struct Cached {
    /// `BeatmapInfo` it was read from.
    info: u64,
    beatmap: Beatmap,
    /// SHA-256 of the `.osu` file: its name in lazer's file store.
    hash: String,
    /// Files of the beatmap set: (name, SHA-256).
    files: Vec<(String, String)>,
}

/// `BeatmapInfo` and `BeatmapSetInfo` of the working beatmap.
fn current(g: &Game) -> Result<(u64, u64)> {
    let f = &g.o.fields;
    let bindable = g.ptr(f.osu_game_base.beatmap)?;
    if bindable == 0 {
        return Ok((0, 0));
    }
    let working = bindable_ref(g.p, bindable)?;
    if working == 0 {
        return Ok((0, 0));
    }
    let info = g.p.read_ptr(working + f.working_beatmap.beatmap_info)?;
    let set = g.p.read_ptr(working + f.working_beatmap.beatmap_set_info)?;
    Ok((info, set))
}

/// lazer's online status, mapped to stable's as tosu does.
fn ranked_status(raw: i32) -> RankedStatus {
    match raw {
        // Locally modified, none.
        -4 | -3 => RankedStatus::NotSubmitted,
        // Graveyard, WIP, pending.
        -2..=0 => RankedStatus::Pending,
        1 => RankedStatus::Ranked,
        2 => RankedStatus::Approved,
        3 => RankedStatus::Qualified,
        4 => RankedStatus::Loved,
        _ => RankedStatus::Unknown,
    }
}

impl BeatmapCache {
    pub(crate) fn read(&self, g: &Game) -> Result<Option<Beatmap>> {
        Ok(self.read_cached(g)?.map(|cached| cached.beatmap))
    }

    fn read_cached(&self, g: &Game) -> Result<Option<Cached>> {
        let f = &g.o.fields;
        let (info, set) = current(g)?;
        if info == 0 || set == 0 {
            return Ok(None);
        }

        let checksum = g.p.read_cs_string_ptr(info + f.beatmap_info.md5_hash)?;
        let mode = Ruleset::from_id(ruleset_id(g)?);
        let status = ranked_status(g.p.read_i32(info + f.beatmap_info.status)?);

        let mut cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = cache.as_mut()
            && cached.info == info
            && cached.beatmap.checksum == checksum
        {
            cached.beatmap.mode = mode;
            cached.beatmap.ranked_status = status;
            return Ok(Some(cached.clone()));
        }

        let mut cached = read_full(g, info, set, checksum)?;
        cached.beatmap.mode = mode;
        cached.beatmap.ranked_status = status;
        *cache = Some(cached.clone());
        Ok(Some(cached))
    }

    /// Paths of `beatmap`'s files in lazer's file store, under `data` (lazer's
    /// data folder).
    pub(crate) fn paths(&self, g: &Game, data: PathBuf, beatmap: &Beatmap) -> Result<BeatmapPaths> {
        let cached = {
            let cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
            cache.as_ref().filter(|c| c.beatmap.checksum == beatmap.checksum).cloned()
        };
        let cached = match cached {
            Some(cached) => cached,
            None => self
                .read_cached(g)?
                .filter(|c| c.beatmap.checksum == beatmap.checksum)
                // The beatmap is no longer selected, so its files can't be read.
                .ok_or(Error::Inconsistent { what: "beatmap" })?,
        };

        let files = data.join("files");
        let file = |name: &str| {
            cached.files.iter().find(|(file, _)| file == name).map(|(_, hash)| stored_file(&files, hash))
        };
        Ok(BeatmapPaths {
            osu: stored_file(&files, &cached.hash),
            background: (!beatmap.background_filename.is_empty()).then(|| file(&beatmap.background_filename)).flatten(),
            audio: (!beatmap.audio_filename.is_empty()).then(|| file(&beatmap.audio_filename)).flatten(),
            game: data,
            songs: files.clone(),
            folder: files,
        })
    }
}

/// lazer stores each file under its SHA-256: `files/a/ab/abcdef...`.
fn stored_file(files: &Path, hash: &str) -> PathBuf {
    match (hash.get(..1), hash.get(..2)) {
        (Some(first), Some(two)) => files.join(first).join(two).join(hash),
        _ => files.join(hash),
    }
}

fn read_full(g: &Game, info: u64, set: u64, checksum: String) -> Result<Cached> {
    let f = &g.o.fields;
    let p = g.p;
    let metadata = p.read_ptr(info + f.beatmap_info.metadata)?;
    let difficulty = p.read_ptr(info + f.beatmap_info.difficulty)?;
    let author = p.read_ptr(metadata + f.beatmap_metadata.author)?;
    let hash = p.read_cs_string_ptr(info + f.beatmap_info.hash)?;
    let files = read_files(g, set)?;

    // lazer keeps the original file names only in the set's file list.
    let filename = files.iter().find(|(_, file_hash)| *file_hash == hash).map(|(name, _)| name.clone()).unwrap_or_default();

    let beatmap = Beatmap {
        mode: None,
        artist: p.read_cs_string_ptr(metadata + f.beatmap_metadata.artist)?,
        artist_unicode: p.read_cs_string_ptr(metadata + f.beatmap_metadata.artist_unicode)?,
        title: p.read_cs_string_ptr(metadata + f.beatmap_metadata.title)?,
        title_unicode: p.read_cs_string_ptr(metadata + f.beatmap_metadata.title_unicode)?,
        creator: if author == 0 { String::new() } else { p.read_cs_string_ptr(author + f.realm_user.username)? },
        difficulty: p.read_cs_string_ptr(info + f.beatmap_info.difficulty_name)?,
        ar: p.read_f32(difficulty + f.beatmap_difficulty.approach_rate)?,
        cs: p.read_f32(difficulty + f.beatmap_difficulty.circle_size)?,
        hp: p.read_f32(difficulty + f.beatmap_difficulty.drain_rate)?,
        od: p.read_f32(difficulty + f.beatmap_difficulty.overall_difficulty)?,
        map_id: p.read_i32(info + f.beatmap_info.online_id)?,
        set_id: p.read_i32(set + f.beatmap_set_info.online_id)?,
        ranked_status: RankedStatus::Unknown,
        object_count: p.read_i32(info + f.beatmap_info.total_object_count)?,
        folder: String::new(),
        filename,
        audio_filename: p.read_cs_string_ptr(metadata + f.beatmap_metadata.audio_file)?,
        background_filename: p.read_cs_string_ptr(metadata + f.beatmap_metadata.background_file)?,
        checksum,
    };
    Ok(Cached { info, beatmap, hash, files })
}

/// Files of a beatmap set as (name, SHA-256). The offsets of these realm
/// objects are not in tosu's offsets files; these are tosu's.
fn read_files(g: &Game, set: u64) -> Result<Vec<(String, String)>> {
    let p = g.p;
    // BeatmapSetInfo.Files: List<RealmNamedFileUsage>.
    let list = p.read_ptr(set + 0x20)?;
    let items = list_items(p, list)?;
    if items.len() > MAX_ITEMS as usize {
        return Ok(Vec::new());
    }
    let mut files = Vec::with_capacity(items.len());
    for usage in items {
        if usage == 0 {
            continue;
        }
        // RealmNamedFileUsage: File (RealmFile, hash at +0x18) at +0x18, Filename at +0x20.
        let file = p.read_ptr(usage + 0x18)?;
        let hash = if file == 0 { String::new() } else { p.read_cs_string_ptr(file + 0x18)? };
        files.push((p.read_cs_string_ptr(usage + 0x20)?, hash));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_file_layout() {
        let files = Path::new("/data/files");
        assert_eq!(stored_file(files, "abcdef"), Path::new("/data/files/a/ab/abcdef"));
    }

    #[test]
    fn ranked_statuses() {
        assert_eq!(ranked_status(-3), RankedStatus::NotSubmitted);
        assert_eq!(ranked_status(-2), RankedStatus::Pending);
        assert_eq!(ranked_status(1), RankedStatus::Ranked);
        assert_eq!(ranked_status(4), RankedStatus::Loved);
        assert_eq!(ranked_status(9), RankedStatus::Unknown);
    }
}
