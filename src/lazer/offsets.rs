// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/lazer.ts
//   packages/tosu/src/instances/lazerInstance.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust; offsets are
// resolved into plain fields once, instead of looked up by name on each read.

//! Field offsets of osu! lazer, which change with every release.
//!
//! tosu publishes them per version as JSON (`tosu.app/offsets/<version>.json`).
//! The newest one when this crate was built is bundled; others are read from
//! the cache folder or, with the `lazer-download` feature, downloaded.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::{env, fs};

use serde_json::{Map, Value};

use crate::process::Process;
use crate::{Error, Result};

/// Offsets of tosu for the newest lazer version when this crate was built.
const BUNDLED: &str = include_str!("offsets.json");

/// `GameBaseVtable` for offset files that don't set it (from lazer 2026.518.0).
const FALLBACK_GAME_BASE_VTABLE: u64 = 7_730_957_910_016;

/// Defines the offsets the readers use, grouped by class, with the JSON names
/// to look them up by. A class or field with several names takes the first
/// one present, which keeps older offset files working after a rename.
macro_rules! offsets {
    ($(
        $group:ident: $classes:tt {
            $($field:ident: $names:tt),* $(,)?
        }
    )*) => {
        /// Offsets of each class, in bytes from the start of its objects.
        #[allow(non_camel_case_types)]
        pub(crate) mod class {
            $(
                #[derive(Debug, Clone, Copy)]
                pub(crate) struct $group {
                    $(pub(crate) $field: u64,)*
                }
            )*
        }

        /// The offsets the readers use.
        #[derive(Debug, Clone, Copy)]
        pub(crate) struct Fields {
            $(pub(crate) $group: class::$group,)*
        }

        impl Fields {
            fn resolve(json: &Map<String, Value>) -> Result<Self> {
                Ok(Self {
                    $($group: class::$group {
                        $($field: field(json, &$classes, &$names)?,)*
                    },)*
                })
            }
        }
    };
}

offsets! {
    osu_game: ["osu.Game.OsuGame"] {
        osu_logo: ["osuLogo"],
        screen_stack: ["<ScreenStack>k__BackingField", "ScreenStack"],
        chat_overlay: ["chatOverlay"],
    }
    osu_game_base: ["osu.Game.OsuGameBase"] {
        api: ["<API>k__BackingField"],
        spectator_client: ["<SpectatorClient>k__BackingField"],
        score_manager: ["<ScoreManager>k__BackingField"],
        multiplayer_client: ["<MultiplayerClient>k__BackingField"],
        leaderboard_manager: ["<LeaderboardManager>k__BackingField"],
        beatmap_clock: ["beatmapClock"],
        storage: ["<Storage>k__BackingField"],
        beatmap: ["<Beatmap>k__BackingField"],
        realm: ["realm"],
    }
    osu_game_desktop: ["osu.Desktop.OsuGameDesktop"] {
        available_mods: ["AvailableMods"],
        selected_mods: ["SelectedMods"],
        ruleset: ["Ruleset"],
    }
    song_select: [
        "osu.Game.Screens.Select.SoloSongSelect",
        "osu.Game.Screens.SelectV2.SoloSongSelect",
        "osu.Game.Screens.Select.SongSelect"
    ] {
        game: ["<game>k__BackingField"],
    }
    submitting_player: ["osu.Game.Screens.Play.SubmittingPlayer"] {
        api: ["<api>k__BackingField"],
        spectator_client: ["<spectatorClient>k__BackingField"],
    }
    player: ["osu.Game.Screens.Play.Player"] {
        api: ["<api>k__BackingField"],
        score_manager: ["<scoreManager>k__BackingField"],
    }
    player_loader: ["osu.Game.Screens.Play.PlayerLoader"] {
        leaderboard_manager: ["<leaderboardManager>k__BackingField"],
    }
    osu_screen: ["osu.Game.Screens.OsuScreen"] {
        logo: ["<logo>k__BackingField"],
    }
    solo_results_screen: ["osu.Game.Screens.Ranking.SoloResultsScreen"] {
        api: ["<api>k__BackingField"],
    }
    editor: ["osu.Game.Screens.Edit.Editor"] {
        api: ["<api>k__BackingField"],
        realm: ["<realm>k__BackingField"],
    }
    online_play_screen: ["osu.Game.Screens.OnlinePlay.OnlinePlayScreen"] {
        api: ["<API>k__BackingField"],
    }
    multiplayer_screen: ["osu.Game.Screens.OnlinePlay.Multiplayer.Multiplayer"] {
        client: ["<client>k__BackingField"],
    }
    online_multiplayer_client: ["osu.Game.Online.Multiplayer.OnlineMultiplayerClient"] {
        is_connected: ["<IsConnected>k__BackingField"],
    }
    multiplayer_client: ["osu.Game.Online.Multiplayer.MultiplayerClient"] {
        room: ["room"],
    }
    screen_stack: ["osu.Framework.Screens.ScreenStack"] {
        stack: ["stack"],
    }
    chat_overlay: ["osu.Game.Overlays.ChatOverlay"] {
        state: ["State"],
    }
    framed_beatmap_clock: ["osu.Game.Beatmaps.FramedBeatmapClock"] {
        final_clock_source: ["finalClockSource"],
        decoupled_track: ["decoupledTrack"],
    }
    decoupling_framed_clock: ["osu.Framework.Timing.DecouplingFramedClock"] {
        source: ["<Source>k__BackingField"],
    }
    track: ["osu.Framework.Audio.Track.Track"] {
        length: ["length"],
    }
    framed_clock: ["osu.Framework.Timing.FramedClock"] {
        current_time: ["<CurrentTime>k__BackingField"],
    }
    external_link_opener: ["osu.Game.Online.Chat.ExternalLinkOpener"] {
        api: ["<api>k__BackingField"],
    }
    api_access: ["osu.Game.Online.API.APIAccess"] {
        game: ["game"],
    }
    wrapped_storage: ["osu.Game.IO.WrappedStorage"] {
        underlying_storage: ["<UnderlyingStorage>k__BackingField"],
    }
    storage: ["osu.Framework.Platform.Storage"] {
        base_path: ["<BasePath>k__BackingField"],
    }
    working_beatmap: ["osu.Game.Beatmaps.WorkingBeatmapCache+BeatmapManagerWorkingBeatmap"] {
        beatmap_info: ["BeatmapInfo"],
        beatmap_set_info: ["BeatmapSetInfo"],
    }
    beatmap_info: ["osu.Game.Beatmaps.BeatmapInfo"] {
        online_id: ["<OnlineID>k__BackingField"],
        md5_hash: ["<MD5Hash>k__BackingField"],
        status: ["<StatusInt>k__BackingField"],
        metadata: ["<Metadata>k__BackingField"],
        difficulty: ["<Difficulty>k__BackingField"],
        difficulty_name: ["<DifficultyName>k__BackingField"],
        total_object_count: ["<TotalObjectCount>k__BackingField"],
        hash: ["<Hash>k__BackingField"],
    }
    beatmap_set_info: ["osu.Game.Beatmaps.BeatmapSetInfo"] {
        online_id: ["<OnlineID>k__BackingField"],
    }
    beatmap_metadata: ["osu.Game.Beatmaps.BeatmapMetadata"] {
        title: ["<Title>k__BackingField"],
        title_unicode: ["<TitleUnicode>k__BackingField"],
        artist: ["<Artist>k__BackingField"],
        artist_unicode: ["<ArtistUnicode>k__BackingField"],
        author: ["<Author>k__BackingField"],
        audio_file: ["<AudioFile>k__BackingField"],
        background_file: ["<BackgroundFile>k__BackingField"],
    }
    beatmap_difficulty: ["osu.Game.Beatmaps.BeatmapDifficulty"] {
        drain_rate: ["<DrainRate>k__BackingField"],
        circle_size: ["<CircleSize>k__BackingField"],
        overall_difficulty: ["<OverallDifficulty>k__BackingField"],
        approach_rate: ["<ApproachRate>k__BackingField"],
    }
    realm_user: ["osu.Game.Models.RealmUser"] {
        username: ["<Username>k__BackingField"],
    }
    ruleset_info: ["osu.Game.Rulesets.RulesetInfo"] {
        online_id: ["<OnlineID>k__BackingField"],
    }
}

/// The offset of `names` in the first of `classes` that has one.
fn field(json: &Map<String, Value>, classes: &[&str], names: &[&str]) -> Result<u64> {
    classes
        .iter()
        .filter_map(|class| json.get(*class)?.as_object())
        .find_map(|fields| names.iter().find_map(|name| fields.get(*name)?.as_u64()))
        .ok_or_else(|| Error::InvalidOffsets { reason: format!("no `{}.{}`", classes[classes.len() - 1], names[0]) })
}

impl Fields {
    /// Bytes of the game object (`OsuGameDesktop`) the readers use, from its
    /// start, so they can be read in one call.
    pub(crate) fn game_span(&self) -> Range<u64> {
        let g = &self.osu_game;
        let b = &self.osu_game_base;
        let d = &self.osu_game_desktop;
        let fields = [
            g.osu_logo,
            g.screen_stack,
            g.chat_overlay,
            b.api,
            b.spectator_client,
            b.score_manager,
            b.multiplayer_client,
            b.leaderboard_manager,
            b.beatmap_clock,
            b.storage,
            b.beatmap,
            b.realm,
            d.available_mods,
            d.selected_mods,
            d.ruleset,
        ];
        // From 0, to include the method table pointer that identifies the object.
        0..span_end(&fields)
    }

    /// Bytes of a screen object that tell which screen it is.
    pub(crate) fn screen_span(&self) -> Range<u64> {
        let fields = [
            self.song_select.game,
            self.submitting_player.api,
            self.submitting_player.spectator_client,
            self.player.api,
            self.player.score_manager,
            self.player_loader.leaderboard_manager,
            self.osu_screen.logo,
            self.solo_results_screen.api,
            self.editor.api,
            self.editor.realm,
            self.online_play_screen.api,
            self.multiplayer_screen.client,
        ];
        fields.iter().min().copied().unwrap_or(0)..span_end(&fields)
    }
}

/// End of the last 8-byte field.
fn span_end(fields: &[u64]) -> u64 {
    fields.iter().max().map_or(0, |last| last + 8)
}

/// Field offsets for one osu! lazer version, as tosu publishes them.
///
/// [`LazerReader::attach`](crate::LazerReader::attach) finds the right ones by
/// itself (see [`load`](Self::load)); build them yourself only to use a file
/// of your own, with [`from_json`](Self::from_json) and
/// [`LazerReader::attach_pid_with_offsets`](crate::LazerReader::attach_pid_with_offsets).
#[derive(Debug, Clone)]
pub struct LazerOffsets {
    version: String,
    pub(crate) game_base_vtable: u64,
    pub(crate) fields: Fields,
}

impl LazerOffsets {
    /// Parses an offsets file in tosu's format.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidOffsets`] if it isn't valid JSON or lacks an offset the
    /// readers need.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Value =
            serde_json::from_str(json).map_err(|e| Error::InvalidOffsets { reason: format!("not valid JSON: {e}") })?;
        let map = value.as_object().ok_or(Error::InvalidOffsets { reason: "not a JSON object".into() })?;
        let version = map.get("OsuVersion").and_then(Value::as_str).unwrap_or_default().to_string();
        let game_base_vtable = map.get("GameBaseVtable").and_then(Value::as_u64).unwrap_or(FALLBACK_GAME_BASE_VTABLE);
        Ok(Self { version, game_base_vtable, fields: Fields::resolve(map)? })
    }

    /// The offsets bundled with this crate: tosu's for the newest lazer version
    /// when the crate was released.
    pub fn bundled() -> Self {
        static PARSED: OnceLock<LazerOffsets> = OnceLock::new();
        PARSED.get_or_init(|| Self::from_json(BUNDLED).expect("the bundled lazer offsets are valid")).clone()
    }

    /// The lazer version these offsets are for (e.g. `2026.1117.0`). Empty if
    /// the file doesn't say.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Offsets for lazer `version`: the bundled ones if they match, else the
    /// ones in the cache folder, else (with the `lazer-download` feature) the
    /// ones from tosu's servers, which are then cached.
    ///
    /// The cache folder is `osu-memory-reader/lazer-offsets` in
    /// `$XDG_CACHE_HOME` (or `~/.cache`) on Linux and in `%LOCALAPPDATA%` on
    /// Windows. Downloading blocks for up to 10 seconds per server.
    ///
    /// # Errors
    ///
    /// [`Error::OffsetsUnavailable`] if there are none for that version.
    pub fn load(version: &str) -> Result<Self> {
        let bundled = Self::bundled();
        if bundled.version == version {
            return Ok(bundled);
        }
        if !is_version(version) {
            return Err(Error::OffsetsUnavailable { version: version.to_string() });
        }

        let cached = cache_file(version);
        if let Some(offsets) = cached.as_deref().and_then(|path| Self::from_file(path, version)) {
            return Ok(offsets);
        }

        #[cfg(feature = "lazer-download")]
        if let Some(json) = download::fetch(version)
            && let Ok(offsets) = Self::from_json(&json)
            && offsets.version == version
        {
            if let Some(path) = cached
                && let Some(folder) = path.parent()
            {
                // The cache only saves downloads; failing to write it is not an error.
                let _ = fs::create_dir_all(folder).and_then(|()| fs::write(&path, &json));
            }
            return Ok(offsets);
        }

        Err(Error::OffsetsUnavailable { version: version.to_string() })
    }

    /// Offsets in `path`, if it holds valid ones for `version`.
    fn from_file(path: &Path, version: &str) -> Option<Self> {
        let offsets = Self::from_json(&fs::read_to_string(path).ok()?).ok()?;
        (offsets.version == version).then_some(offsets)
    }
}

/// Versions look like `2026.1117.0`; anything else is not used in a path or URL.
fn is_version(version: &str) -> bool {
    !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

fn cache_file(version: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    let root = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let root = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")));
    Some(root?.join("osu-memory-reader").join("lazer-offsets").join(format!("{version}.json")))
}

/// Version of the running lazer, from the `osu!.deps.json` next to its
/// executable: the `osu!/2026.1117.0-lazer` library entry.
pub(crate) fn game_version(process: &Process) -> Option<String> {
    let deps = process.executable()?.parent()?.join("osu!.deps.json");
    let json: Value = serde_json::from_str(&fs::read_to_string(deps).ok()?).ok()?;
    let key = json.get("libraries")?.as_object()?.keys().find(|key| key.starts_with("osu!/"))?;
    version_from_library(key)
}

fn version_from_library(key: &str) -> Option<String> {
    let version = key.strip_prefix("osu!/")?;
    let version = version.split_once('-').map_or(version, |(version, _)| version);
    is_version(version).then(|| version.to_string())
}

#[cfg(feature = "lazer-download")]
mod download {
    use std::time::Duration;

    /// Same servers and order as tosu.
    const SERVERS: [&str; 2] = ["https://tosu.app/offsets", "https://osuck.net/offsets"];
    const TIMEOUT: Duration = Duration::from_secs(10);
    const USER_AGENT: &str = concat!("osu-memory-reader/", env!("CARGO_PKG_VERSION"));

    /// The offsets file for `version` from the first server that has it.
    pub(super) fn fetch(version: &str) -> Option<String> {
        let agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).build().new_agent();
        SERVERS.iter().find_map(|server| {
            let mut response =
                agent.get(format!("{server}/{version}.json")).header("User-Agent", USER_AGENT).call().ok()?;
            response.body_mut().read_to_string().ok()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_offsets_parse() {
        let offsets = LazerOffsets::bundled();
        assert!(is_version(offsets.version()), "{}", offsets.version());
        assert_ne!(offsets.fields.osu_game.screen_stack, 0);
        assert!(offsets.fields.game_span().end > offsets.fields.osu_game.osu_logo);
    }

    #[test]
    fn renamed_fields_and_classes() {
        let json = BUNDLED
            .replace("\"<ScreenStack>k__BackingField\"", "\"ScreenStack\"")
            .replace("osu.Game.Screens.Select.SongSelect\"", "osu.Game.Screens.SelectV2.SoloSongSelect\"");
        let offsets = LazerOffsets::from_json(&json).unwrap();
        assert_eq!(offsets.fields.osu_game.screen_stack, LazerOffsets::bundled().fields.osu_game.screen_stack);
        assert_eq!(offsets.fields.song_select.game, LazerOffsets::bundled().fields.song_select.game);
    }

    #[test]
    fn missing_field_is_an_error() {
        let json = BUNDLED.replace("\"osuLogo\"", "\"somethingElse\"");
        let error = LazerOffsets::from_json(&json).unwrap_err();
        assert!(error.to_string().contains("osu.Game.OsuGame.osuLogo"), "{error}");
        assert!(LazerOffsets::from_json("[]").is_err());
    }

    #[test]
    fn versions() {
        assert_eq!(version_from_library("osu!/2026.525.0-lazer").as_deref(), Some("2026.525.0"));
        assert_eq!(version_from_library("osu!/2026.518.0-tachyon").as_deref(), Some("2026.518.0"));
        assert_eq!(version_from_library("osu!/2026.518.0").as_deref(), Some("2026.518.0"));
        assert_eq!(version_from_library("osu!/../../etc"), None);
        assert!(!is_version(""));
    }
}
