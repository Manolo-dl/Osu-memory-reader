// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/lazer.ts
//   packages/tosu/src/utils/osuMods.ts
//   packages/tosu/src/utils/osuMods.types.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust; a category whose
// size doesn't match the table is left out instead of mapped out of place.

//! Mods selected in song select.
//!
//! A lazer mod is an object of its own class, and only the class tells which
//! mod it is. The game lists its mods by category in a fixed order, so the
//! classes are matched with acronyms by their position in that list.

use std::sync::Mutex;

use super::game::{Game, bindable_ref, list_items};
use super::state::ruleset_id;
use crate::Mods;
use crate::Result;
use crate::process::dotnet::DotNet64;

/// Acronyms of each ruleset's mods by category, in the order the game lists
/// them: difficulty reduction, difficulty increase, conversion, automation,
/// fun, system.
const CATEGORIES: [[&[&str]; 6]; 4] = [
    // osu!
    [
        &["EZ", "NF", "HT", "DC"],
        &["HR", "SD", "PF", "DT", "NC", "HD", "TC", "FL", "BL", "ST", "AC"],
        &["TP", "DA", "CL", "RD", "MR", "AL", "SG"],
        &["AT", "CN", "RX", "AP", "SO"],
        &["TR", "WG", "SI", "GR", "DF", "WU", "WD", "BR", "AD", "MU", "NS", "MG", "RP", "AS", "FR", "BU", "SY", "DP", "BM"],
        &["TD", "SV2"],
    ],
    // taiko
    [
        &["EZ", "NF", "HT", "DC", "SR"],
        &["HR", "SD", "PF", "DT", "NC", "HD", "FL", "AC"],
        &["RD", "DA", "CL", "SW", "SG", "CS"],
        &["AT", "CN", "RX"],
        &["WU", "WD", "MU", "AS"],
        &["TD", "SV2"],
    ],
    // catch
    [
        &["EZ", "NF", "HT", "DC"],
        &["HR", "SD", "PF", "DT", "NC", "HD", "FL", "AC"],
        &["DA", "CL", "MR"],
        &["AT", "CN", "RX"],
        &["WU", "WD", "FF", "MU", "NS", "MF"],
        &["TD", "SV2"],
    ],
    // mania
    [
        &["EZ", "NF", "HT", "DC", "NR"],
        &["HR", "SD", "PF", "DT", "NC", "FI", "HD", "CO", "FL", "AC"],
        &[
            "RD", "DS", "MR", "DA", "CL", "IN", "CS", "HO", "1K", "2K", "3K", "4K", "5K", "6K", "7K", "8K", "9K", "10K",
        ],
        &["AT", "CN"],
        &["WU", "WD", "MU", "AS"],
        &["TD", "SV2"],
    ],
];

/// Until 2026.119.0, Traceable (TC) was a fun mod in osu!, after Deflate.
const OLD_OSU_FUN: &[&str] =
    &["TR", "WG", "SI", "GR", "DF", "WU", "WD", "TC", "BR", "AD", "MU", "NS", "MG", "RP", "AS", "FR", "BU", "SY", "DP", "BM"];
const OLD_OSU_INCREASE: &[&str] = &["HR", "SD", "PF", "DT", "NC", "HD", "FL", "BL", "ST", "AC"];

/// Method table of each mod class → acronym, per ruleset, built the first time
/// a ruleset's mods are read.
#[derive(Default)]
pub(crate) struct ModTables(Mutex<[Option<ModTable>; 4]>);

/// (method table, acronym) of each mod class of a ruleset.
type ModTable = Vec<(u64, &'static str)>;

impl ModTables {
    pub(crate) fn menu_mods(&self, g: &Game, version: Option<&str>) -> Result<Mods> {
        let ruleset = ruleset_id(g)?;
        let Ok(index) = usize::try_from(ruleset) else {
            return Ok(Mods::NONE);
        };
        if index >= CATEGORIES.len() {
            return Ok(Mods::NONE);
        }

        let selected = bindable_ref(g.p, g.ptr(g.o.fields.osu_game_desktop.selected_mods)?)?;
        let items = list_items(g.p, selected)?;
        if items.is_empty() {
            return Ok(Mods::NONE);
        }

        let mut tables = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if tables[index].is_none() {
            tables[index] = Some(build_table(g, index, version)?);
        }
        let table = tables[index].as_deref().unwrap_or_default();

        let mut mods = Mods::NONE;
        for item in items {
            let class = g.p.read_ptr(item)?;
            if let Some(&(_, acronym)) = table.iter().find(|(c, _)| *c == class) {
                mods |= from_acronym(acronym);
            }
        }
        Ok(mods)
    }
}

/// Reads the game's mods of ruleset `index` and pairs their classes with
/// [`CATEGORIES`].
fn build_table(g: &Game, index: usize, version: Option<&str>) -> Result<ModTable> {
    // AvailableMods: Bindable<Dictionary<ModType, IReadOnlyList<Mod>>>.
    let dictionary = bindable_ref(g.p, g.ptr(g.o.fields.osu_game_desktop.available_mods)?)?;
    let entries = g.p.read_ptr(dictionary + 0x10)?;
    let count = g.p.read_i32(dictionary + 0x38)?;
    if entries == 0 || !(0..=16).contains(&count) {
        return Ok(Vec::new());
    }

    let mut categories = CATEGORIES[index];
    if index == 0 && version.is_some_and(is_before_traceable_move) {
        categories[1] = OLD_OSU_INCREASE;
        categories[4] = OLD_OSU_FUN;
    }

    let mut table = Vec::new();
    for (i, acronyms) in categories.iter().enumerate().take(count as usize) {
        // Dictionary entries are 0x18 bytes, with the value (the list) first.
        let list = g.p.read_ptr(entries + 0x10 + 0x18 * i as u64)?;
        let classes = mod_classes(g, list)?;
        // A new mod moves the others: rather than mislabel them, leave the
        // category out until the table knows it.
        if classes.len() == acronyms.len() {
            table.extend(classes.into_iter().zip(acronyms.iter().copied()));
        }
    }
    Ok(table)
}

/// Method tables of the mods in `list`, expanding the groups (`MultiMod`,
/// like DT/NC) into their mods.
fn mod_classes(g: &Game, list: u64) -> Result<Vec<u64>> {
    let mut classes = Vec::new();
    for item in list_items(g.p, list)? {
        let class = g.p.read_ptr(item)?;
        if is_multi_mod(g, class)? {
            for inner in list_items(g.p, g.p.read_ptr(item + 0x10)?)? {
                classes.push(g.p.read_ptr(inner)?);
            }
        } else {
            classes.push(class);
        }
    }
    Ok(classes)
}

/// `MultiMod` recognised by its method table flags, as tosu does.
fn is_multi_mod(g: &Game, class: u64) -> Result<bool> {
    Ok(g.p.read_i32(class)? == 0x0100_0000 && g.p.read_i32(class + 0x3)? == 8193)
}

/// Whether `version` (`2026.119.0`) is from before 2026.119.0 or is it.
fn is_before_traceable_move(version: &str) -> bool {
    let mut parts = version.split('.').map(|part| part.parse::<u32>().ok());
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(year), Some(build)) => (year, build) <= (2026, 119),
        _ => false,
    }
}

/// The stable bit of a lazer mod, as tosu computes it. Mods stable doesn't
/// have give none.
fn from_acronym(acronym: &str) -> Mods {
    match acronym {
        "NF" => Mods::NO_FAIL,
        "EZ" => Mods::EASY,
        "TD" => Mods::TOUCH_DEVICE,
        "HD" => Mods::HIDDEN,
        "HR" => Mods::HARD_ROCK,
        "SD" => Mods::SUDDEN_DEATH,
        "DT" => Mods::DOUBLE_TIME,
        "RX" => Mods::RELAX,
        "HT" => Mods::HALF_TIME,
        "NC" => Mods::NIGHTCORE | Mods::DOUBLE_TIME,
        "FL" => Mods::FLASHLIGHT,
        "AT" => Mods::AUTOPLAY,
        "SO" => Mods::SPUN_OUT,
        "AP" => Mods::AUTOPILOT,
        "PF" => Mods::PERFECT | Mods::SUDDEN_DEATH,
        "1K" => Mods::KEY1,
        "2K" => Mods::KEY2,
        "3K" => Mods::KEY3,
        "4K" => Mods::KEY4,
        "5K" => Mods::KEY5,
        "6K" => Mods::KEY6,
        "7K" => Mods::KEY7,
        "8K" => Mods::KEY8,
        "9K" => Mods::KEY9,
        "10K" => Mods::KEY10,
        "FI" => Mods::FADE_IN,
        "RD" => Mods::RANDOM,
        "CN" => Mods::CINEMA,
        "TP" => Mods::TARGET,
        "SV2" => Mods::SCORE_V2,
        "MR" => Mods::MIRROR,
        _ => Mods::NONE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traceable_move() {
        assert!(is_before_traceable_move("2026.119.0"));
        assert!(is_before_traceable_move("2025.1231.0"));
        assert!(!is_before_traceable_move("2026.1117.0"));
        assert!(!is_before_traceable_move("2026.425.0"));
        assert!(!is_before_traceable_move("nonsense"));
        // Same mods, one moved.
        assert_eq!(OLD_OSU_FUN.len(), CATEGORIES[0][4].len() + 1);
        assert_eq!(OLD_OSU_INCREASE.len(), CATEGORIES[0][1].len() - 1);
    }

    #[test]
    fn acronyms_to_bits() {
        assert_eq!(from_acronym("NC"), Mods::NIGHTCORE | Mods::DOUBLE_TIME);
        assert_eq!(from_acronym("SV2"), Mods::SCORE_V2);
        assert_eq!(from_acronym("CL"), Mods::NONE);
    }
}
