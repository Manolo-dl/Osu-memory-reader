// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/common/enums/osu.ts
//   packages/tosu/src/memory/stable.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust.

//! Global game state: screen, clocks, menu mods, skin and UI flags.

use crate::process::Process;
use crate::process::dotnet::DotNet32;
use crate::stable::{self, Addresses, Sig};
use crate::{ChatStatus, GameState, Mods, Result};

pub(crate) fn status(p: &Process, a: &Addresses) -> Result<GameState> {
    Ok(GameState::from_raw(p.read_ptr_ptr(a.get(p, Sig::Status)?)? as i32))
}

/// Screen-specific objects are reused for other screens, so their readers
/// check the screen first.
pub(crate) fn is_on(p: &Process, a: &Addresses, screen: GameState) -> Result<bool> {
    Ok(status(p, a)? == screen)
}

pub(crate) fn play_time(p: &Process, a: &Addresses) -> Result<i32> {
    p.read_i32(p.read_ptr(a.get(p, Sig::PlayTime)? + 0x5)?)
}

pub(crate) fn game_time(p: &Process, a: &Addresses) -> Result<i32> {
    Ok(p.read_ptr_ptr(a.get(p, Sig::GameTime)?)? as i32)
}

pub(crate) fn menu_mods(p: &Process, a: &Addresses) -> Result<Mods> {
    Ok(Mods::from_bits(p.read_ptr_ptr(a.get(p, Sig::MenuMods)?)? as u32))
}

pub(crate) fn chat_status(p: &Process, a: &Addresses) -> Result<ChatStatus> {
    Ok(ChatStatus::from_raw(i32::from(p.read_u8(p.read_ptr(a.get(p, Sig::ChatChecker)?)?)?)))
}

pub(crate) fn is_interface_visible(p: &Process, a: &Addresses) -> Result<bool> {
    // [[SettingsClass + 0x8] + 0x4] + 0xC
    let settings = p.read_ptr(a.get(p, Sig::SettingsClass)? + 0x8)?;
    p.read_bool(p.read_ptr(settings + 0x4)? + 0xc)
}

pub(crate) fn is_watching_replay(p: &Process, a: &Addresses) -> Result<bool> {
    Ok(p.read_u8(p.read_ptr(a.get(p, Sig::CanRunSlowly)? + 0x46)?)? == 1)
}

pub(crate) fn is_replay_ui_hidden(p: &Process, a: &Addresses) -> Result<bool> {
    if !is_watching_replay(p, a)? {
        return Ok(false);
    }
    let ruleset = stable::ruleset(p, a)?;
    if ruleset == 0 {
        return Ok(false);
    }
    p.read_bool(ruleset + 0x1d8)
}

pub(crate) fn skin_folder(p: &Process, a: &Addresses) -> Result<String> {
    let skin_osu = p.read_ptr(a.get(p, Sig::SkinData)? + 0x7)?;
    if skin_osu == 0 {
        return Ok(String::new());
    }
    let skin_base = p.read_ptr(skin_osu)?;
    if skin_base == 0 {
        return Ok(String::new());
    }
    p.read_cs_string_ptr(skin_base + 0x44)
}

/// Songs folder exactly as written in the game settings (`BeatmapDirectory`).
pub(crate) fn songs_folder(p: &Process, a: &Addresses) -> Result<String> {
    // [[[SettingsClass + 0x8] + 0xB8] + 0x4]
    let settings = p.read_ptr(a.get(p, Sig::SettingsClass)? + 0x8)?;
    p.read_cs_string_ptr(p.read_ptr(settings + 0xb8)? + 0x4)
}

pub(crate) fn audio_length(p: &Process, a: &Addresses) -> Result<f64> {
    p.read_f64(p.read_ptr_ptr(a.get(p, Sig::AudioLength)?)? + 0x4)
}
