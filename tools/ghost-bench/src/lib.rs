use plugins::prelude::*;

#[cfg(feature = "groups")]
type Selection = Option<GhostGroup>;

#[cfg(not(feature = "groups"))]
type Selection = Vec<(GhostId, Ghost)>;

#[plugin]
struct Bench {
    #[skip]
    items: Selection,
}

fn item(i: usize) -> Ghost {
    let code = ["chair_norja", "table_norja_med", "plant_big_cactus", "bed_polyfon"][i % 4];
    let layer = (i / 100) as f32 * 0.125;
    Ghost::new(code, (2 + (i % 10) as i32, 2 + (i / 10 % 10) as i32)).height(layer).opacity(78).outline(Color::rgb(73, 226, 243))
}

#[actions]
impl Bench {
    /// Load test ghosts or shift their original positions.
    #[command("ghostbench")]
    fn change(&mut self, words: String) {
        let words = words.trim();
        if let Some(size) = words.strip_prefix("load ") {
            Scenery.remove_ghosts();
            let count = size.parse::<usize>().unwrap().min(5000);
            #[cfg(feature = "groups")]
            {
                let ghosts: Vec<_> = (0..count).map(item).collect();
                self.items = GhostGroup::show(&ghosts);
                assert!(self.items.is_some());
            }
            #[cfg(not(feature = "groups"))]
            {
                self.items.clear();
                for i in 0..count {
                    let ghost = item(i);
                    self.items.push((ghost.show(), ghost));
                }
            }
        } else if let Some(x) = words.strip_prefix("shift ") {
            let dx: i32 = x.parse().unwrap();
            #[cfg(feature = "groups")]
            self.items.unwrap().move_to((dx, 0), 0.);
            #[cfg(not(feature = "groups"))]
            for (id, original) in &self.items {
                let mut next = original.clone();
                next.tile.x += dx;
                id.change(&next);
            }
        }
    }
}
