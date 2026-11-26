// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/stable.ts
//   packages/tosu/src/utils/bindings.ts
//   packages/common/enums/osu.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust.

//! Game settings and keybinds.

use crate::process::Process;
use crate::process::dotnet::DotNet32;
use crate::stable::{Addresses, Sig};
use crate::{
    GroupType, LeaderboardType, ProgressBarType, ReleaseStream, Result, ScoreMeterType, Settings, SortType, VirtualKey,
};

/// More than this many entries means the dictionary pointer is stale.
const MAX_ENTRIES: i32 = 4096;

/// Entries of a .NET `Dictionary` as (key, value) words: entries array at
/// +0x8, count at +0x1C; each entry is 16 bytes with the key at +0x0.
fn dictionary_entries(p: &Process, dictionary: u64) -> Result<Vec<[u8; 16]>> {
    let entries = p.read_ptr(dictionary + 0x8)?;
    let count = p.read_i32(dictionary + 0x1c)?;
    if entries == 0 || !(0..=MAX_ENTRIES).contains(&count) {
        return Ok(Vec::new());
    }
    let mut buf = vec![0u8; count as usize * 16];
    p.read_into(entries + 0x8, &mut buf)?;
    Ok(buf.as_chunks::<16>().0.to_vec())
}

fn word(entry: &[u8; 16], offset: usize) -> u32 {
    u32::from_le_bytes([entry[offset], entry[offset + 1], entry[offset + 2], entry[offset + 3]])
}

/// Bindable values: numbers are doubles at +0x4, flags and enums at +0xC,
/// strings are pointed to from +0x4.
struct Bindable<'a> {
    p: &'a Process,
    address: u64,
}

impl Bindable<'_> {
    fn int(&self) -> Result<i32> {
        Ok(self.double()?.round() as i32)
    }

    fn double(&self) -> Result<f64> {
        self.p.read_f64(self.address + 0x4)
    }

    fn bool(&self) -> Result<bool> {
        self.p.read_bool(self.address + 0xc)
    }

    fn raw(&self) -> Result<i32> {
        self.p.read_i32(self.address + 0xc)
    }

    fn string(&self) -> Result<String> {
        self.p.read_cs_string_ptr(self.address + 0x4)
    }
}

pub(crate) fn read(p: &Process, a: &Addresses) -> Result<Settings> {
    let mut s = Settings::default();

    let config = p.read_ptr_ptr(a.get(p, Sig::Configuration)?)?;
    for entry in dictionary_entries(p, config)? {
        let (key, value) = (u64::from(word(&entry, 0)), u64::from(word(&entry, 4)));
        if key == 0 || value == 0 {
            continue;
        }
        let b = Bindable { p, address: value };
        match p.read_cs_string(key)?.as_str() {
            "VolumeUniversal" => s.audio.master_volume = b.int()?,
            "VolumeMusic" => s.audio.music_volume = b.int()?,
            "VolumeEffect" => s.audio.effect_volume = b.int()?,
            "Offset" => s.audio.offset = b.int()?,
            "IgnoreBeatmapSamples" => s.audio.ignore_beatmap_sounds = b.bool()?,
            "SkinSamples" => s.audio.use_skin_samples = b.bool()?,
            "LastVersion" => s.client.version = b.string()?,
            "_ReleaseStream" => s.client.branch = ReleaseStream::from_raw(b.raw()?),
            "UpdatePending" => s.client.update_available = b.bool()?,
            "DimLevel" => s.background.dim = b.int()?,
            "ShowStoryboard" => s.background.storyboard = b.bool()?,
            "CursorSize" => s.cursor.size = b.double()?,
            "AutomaticCursorSizing" => s.cursor.auto_size = b.bool()?,
            "UseSkinCursor" => s.cursor.use_skin_cursor = b.bool()?,
            "MouseSpeed" => s.mouse.sensitivity = b.double()?,
            "RawInput" => s.mouse.raw_input = b.bool()?,
            "MouseDisableButtons" => s.mouse.disable_buttons = b.bool()?,
            "MouseDisableWheel" => s.mouse.disable_wheel = b.bool()?,
            "Fullscreen" => s.resolution.fullscreen = b.bool()?,
            "Width" => s.resolution.width = b.int()?,
            "Height" => s.resolution.height = b.int()?,
            "WidthFullscreen" => s.resolution.width_fullscreen = b.int()?,
            "HeightFullscreen" => s.resolution.height_fullscreen = b.int()?,
            "ManiaSpeed" => s.mania.scroll_speed = b.int()?,
            "ManiaSpeedBPMScale" => s.mania.speed_bpm_scale = b.bool()?,
            "UsePerBeatmapManiaSpeed" => s.mania.use_per_beatmap_speed_scale = b.bool()?,
            "Skin" => s.skin.name = b.string()?,
            "EditorDefaultSkin" => s.skin.use_default_skin_in_editor = b.bool()?,
            "ComboColourSliderBall" => s.skin.tint_slider_ball = b.bool()?,
            "IgnoreBeatmapSkins" => s.skin.ignore_beatmap_skins = b.bool()?,
            "UseTaikoSkin" => s.skin.use_taiko_skin = b.bool()?,
            "ScoreMeter" => s.score_meter.kind = ScoreMeterType::from_raw(b.raw()?),
            "ScoreMeterScale" => s.score_meter.size = b.double()?,
            "ProgressBarType" => s.progress_bar = ProgressBarType::from_raw(b.raw()?),
            "RankType" => s.leaderboard = LeaderboardType::from_raw(b.raw()?),
            "TreeSortMode" => s.group = GroupType::from_raw(b.raw()?),
            "TreeSortMode2" => s.sort = SortType::from_raw(b.raw()?),
            _ => {}
        }
    }

    let bindings = p.read_ptr_ptr(a.get(p, Sig::Bindings)?)?;
    let k = &mut s.keybinds;
    for entry in dictionary_entries(p, bindings)? {
        // Key: binding id at +0x0; value: virtual-key code at +0xC.
        let key = VirtualKey(word(&entry, 0xc));
        let slot = match word(&entry, 0) {
            2 => &mut k.osu_left,
            3 => &mut k.osu_right,
            4 => &mut k.osu_smoke,
            6 => &mut k.taiko_inner_left,
            7 => &mut k.taiko_inner_right,
            8 => &mut k.taiko_outer_left,
            9 => &mut k.taiko_outer_right,
            11 => &mut k.fruits_left,
            12 => &mut k.fruits_right,
            13 => &mut k.fruits_dash,
            15 => &mut k.increase_speed,
            16 => &mut k.decrease_speed,
            18 => &mut k.pause,
            19 => &mut k.skip,
            20 => &mut k.toggle_scoreboard,
            21 => &mut k.increase_audio_offset,
            22 => &mut k.decrease_audio_offset,
            23 => &mut k.quick_retry,
            _ => continue,
        };
        *slot = key;
    }

    Ok(s)
}

/// Scroll speed in use, including per-beatmap speeds.
pub(crate) fn mania_scroll_speed(p: &Process, a: &Addresses) -> Result<i32> {
    let address = a.get(p, Sig::ManiaSpeed)?;
    p.read_i32(p.read_ptr(address + 0x1)?)
}
