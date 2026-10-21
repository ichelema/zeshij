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
