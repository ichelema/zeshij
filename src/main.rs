// ponytail: skeleton phase, remove in F3.9 once app.rs uses every module.
#![allow(dead_code)]

mod config;
mod history;
mod layout;
mod matcher;
mod naming;
mod paths;
mod sources;
mod ui;

use std::collections::BTreeMap;
use zellij_tile::prelude::*;

#[derive(Default)]
struct State;

register_plugin!(State);

impl ZellijPlugin for State {
    fn load(&mut self, _configuration: BTreeMap<String, String>) {}

    fn render(&mut self, _rows: usize, _cols: usize) {
        println!("zesh");
    }
}
