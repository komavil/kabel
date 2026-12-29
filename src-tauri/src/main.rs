// SPDX-License-Identifier: AGPL-3.0-or-later
// Pas de console Windows derrière la fenêtre en version publiée.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    kabel_lib::run()
}
