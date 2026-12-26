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

#[cfg(not(feature = "interactive"))]
#[actions]
impl Bench {
    /// Load test ghosts or shift their original positions.
    #[command("ghostbench")]
    fn change(&mut self, words: String) {
        let words = words.trim();
        if let Some(size) = words.strip_prefix("load ") {
            Scenery.remove_ghosts();
            let count = size.parse::<usize>().unwrap().min(10_000);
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

// The interactive demo has friendly defaults and local feedback. Timed runs
// use the separate action above, without any UI or additional plugin calls.
#[cfg(feature = "interactive")]
#[actions]
impl Bench {
    /// Show 500 ghosts, choose a count from 1 to 10000, shift by X tiles, or clear.
    #[command("ghostbench")]
    fn change(&mut self, words: Option<String>) {
        let input = words.as_deref().unwrap_or("").trim();
        let input = if input == "10k" { "10000" } else { input };
        if input == "clear" {
            Scenery.remove_ghosts();
            self.items = None;
            Chat.notice("Ghost preview cleared.");
            return;
        }
        if let Some(text) = input.strip_prefix("shift ") {
            let Ok(x) = text.trim().parse::<i32>() else {
                Chat.notice("Use :ghostbench shift 1 to move right or :ghostbench shift 0 to reset.");
                return;
            };
            if let Some(group) = self.items {
                group.move_to((x, 0), 0.0);
            } else {
                Chat.notice("Type :ghostbench to load ghosts first.");
            }
            return;
        }
        let count = match input {
            "" => 500,
            _ => input.strip_prefix("load ").unwrap_or(input).trim().parse::<usize>().unwrap_or_default(),
        };
        if !(1..=10_000).contains(&count) {
            Chat.notice("Try :ghostbench 500, :ghostbench shift 1 or :ghostbench clear.");
            return;
        }
        Scenery.remove_ghosts();
        self.items = GhostGroup::show(&(0..count).map(item).collect::<Vec<_>>());
        if self.items.is_some() {
            Chat.notice(&format!("{count} ghosts. Type :ghostbench shift 1 to move or :ghostbench clear to remove."));
        } else {
            Chat.notice("Could not load this group. Try a smaller number.");
        }
    }
}
