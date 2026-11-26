// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/common/enums/osu.ts
//   packages/tosu/src/memory/stable.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust.

//! Global game state types: the screen and the chat visibility.

use crate::macros::raw_enum;

raw_enum! {
    /// Screen the game is on.
    pub enum GameState {
        /// Main menu.
        Menu = 0 => "menu",
        /// Beatmap editor.
        Edit = 1 => "edit",
        /// Playing, watching a replay or spectating.
        Play = 2 => "play",
        /// The game is closing.
        Exit = 3 => "exit",
        /// Song select for the editor.
        SelectEdit = 4 => "selectEdit",
        /// Song select for playing.
        SelectPlay = 5 => "selectPlay",
        /// Song select for tournament drawings.
        SelectDrawings = 6 => "selectDrawings",
        /// Results screen.
        ResultScreen = 7 => "resultScreen",
        /// Updater.
        Update = 8 => "update",
        /// Loading.
        Busy = 9 => "busy",
        /// The game itself reports an unknown state.
        Unknown = 10 => "unknown",
        /// Multiplayer lobby.
        Lobby = 11 => "lobby",
        /// Multiplayer room.
        MatchSetup = 12 => "matchSetup",
        /// Song select inside a multiplayer room.
        SelectMulti = 13 => "selectMulti",
        /// Multiplayer results (head to head).
        RankingVs = 14 => "rankingVs",
        /// osu!direct.
        OnlineSelection = 15 => "onlineSelection",
        /// Offset wizard.
        OptionsOffsetWizard = 16 => "optionsOffsetWizard",
        /// Multiplayer results (tag co-op).
        RankingTagCoop = 17 => "rankingTagCoop",
        /// Multiplayer results (team VS).
        RankingTeam = 18 => "rankingTeam",
        /// Importing beatmaps.
        BeatmapImport = 19 => "beatmapImport",
        /// Package updater.
        PackageUpdater = 20 => "packageUpdater",
        /// Benchmark.
        Benchmark = 21 => "benchmark",
        /// Tournament client.
        Tourney = 22 => "tourney",
        /// Charts.
        Charts = 23 => "charts",
    }
}

raw_enum! {
    /// Visibility of the in-game chat.
    pub enum ChatStatus {
        /// Hidden.
        Hidden = 0 => "hidden",
        /// Visible.
        Visible = 1 => "visible",
        /// Visible with the friends list.
        VisibleWithFriendsList = 2 => "visibleWithFriendsList",
    }
}
