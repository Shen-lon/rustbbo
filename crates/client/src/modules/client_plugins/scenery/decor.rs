use std::sync::atomic::{AtomicU64, Ordering};

use ahash::AHashMap;
use plugins::objects::Dance;
use plugins::room::{Atmosphere, Direction, Ghost, Guise, Light as Lamp, Paint, Things};

use crate::scene::dressing::{Light, Visibility};

const MOST_PAINTS: usize = 2000;
const MOST_GHOSTS: usize = 10_000;
const MOST_LAMPS: usize = 60;
const LONGEST_WORDS: usize = 500;

fn words_of(things: &Things) -> usize {
    match things {
        Things::Named(words) | Things::OwnedBy(words) | Things::Class(words) => words.len(),
        Things::Wearing(look) => look.figure.len(),
        _ => 0,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GhostFurni {
    pub id: u32,
    pub ghost: Ghost,
    // Local handles can overlap across plugins and reloads. Visual keys never do.
    pub key: u64,
    pub(super) group: Option<u32>,
}

fn stamp() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(super) struct Offset {
    pub dx: i32,
    pub dy: i32,
    pub dz: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Costume {
    pub paint: Paint,
    pub direction: Option<Direction>,
    pub dance: Option<Dance>,
    pub state: Option<i32>,
}

impl Costume {
    pub fn wearing(self, guise: Guise) -> Self {
        match guise {
            Guise::Direction(direction) => Self { direction: Some(direction), ..self },
            Guise::Dance(dance) => Self { dance: Some(dance), ..self },
            Guise::State(state) => Self { state: Some(state), ..self },
            _ => self,
        }
    }

    pub fn over(self, last: Self) -> Self {
        Self {
            paint: self.paint.over(last.paint),
            direction: last.direction.or(self.direction),
            dance: last.dance.or(self.dance),
            state: last.state.or(self.state),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub things: Things,
    pub costume: Costume,
    pub is_bare: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Decor {
    pub(super) paints: Vec<Layer>,
    pub(super) light: Option<Light>,
    pub(super) background: Option<u32>,
    pub(super) walls: Visibility,
    pub(super) ground: Visibility,
    pub(super) ghosts: Vec<GhostFurni>,
    last_ghost: u32,
    singles: AHashMap<u32, usize>,
    groups: AHashMap<u32, Offset>,
    pub(super) ghost_revision: u64,
    pub(super) lamps: Vec<(u32, Lamp)>,
    last_lamp: u32,
    pub(super) atmosphere: Atmosphere,
    pub(super) followed: Option<i32>,
    pub(super) has_own_size: bool,
    pub(super) turned_from: Option<bool>,
    pub(super) revision: u64,
}

impl Decor {
    fn change<T: PartialEq>(slot: &mut T, value: T, revision: &mut u64) {
        if *slot != value {
            *slot = value;
            *revision += 1;
        }
    }

    pub fn paint(&mut self, things: &Things, paint: Paint) {
        self.dress(things, Costume { paint, ..Costume::default() });
    }

    pub fn pretend(&mut self, things: &Things, guise: Guise) {
        self.dress(things, Costume::default().wearing(guise));
    }

    fn dress(&mut self, things: &Things, costume: Costume) {
        if words_of(things) > LONGEST_WORDS {
            return;
        }
        let before = self.paints.iter().find(|layer| layer.things == *things);
        let (under, is_bare) = before.map_or((Costume::default(), false), |layer| (layer.costume, layer.is_bare));
        self.cover(Layer { things: things.clone(), costume: under.over(costume), is_bare });
    }

    fn cover(&mut self, layer: Layer) {
        if self.paints.last() == Some(&layer) {
            return;
        }
        self.paints.retain(|before| before.things != layer.things);
        if self.paints.len() < MOST_PAINTS {
            self.paints.push(layer);
        }
        self.revision += 1;
    }

    pub fn clean(&mut self, things: &Things) {
        let is_alone = matches!(things, Things::One(_) | Things::OneFurni(_));
        if is_alone && self.paints.iter().any(|layer| layer.things != *things) {
            return self.cover(Layer { things: things.clone(), costume: Costume::default(), is_bare: true });
        }
        let count = self.paints.len();
        self.paints.retain(|layer| layer.things != *things);
        self.revision += u64::from(self.paints.len() != count);
    }

    pub fn weight(&self) -> usize {
        self.paints.len() + self.ghosts.len() + self.lamps.len()
    }

    pub fn clean_all(&mut self) {
        *self = Self {
            followed: self.followed,
            has_own_size: self.has_own_size,
            turned_from: self.turned_from,
            last_ghost: self.last_ghost,
            last_lamp: self.last_lamp,
            revision: self.revision + 1,
            ..Self::default()
        };
    }

    pub fn light(&mut self, light: Option<Light>) {
        Self::change(&mut self.light, light, &mut self.revision);
    }

    pub fn background(&mut self, color: Option<u32>) {
        Self::change(&mut self.background, color, &mut self.revision);
    }

    pub fn walls(&mut self, walls: Visibility) {
        Self::change(&mut self.walls, walls, &mut self.revision);
    }

    pub fn ground(&mut self, ground: Visibility) {
        Self::change(&mut self.ground, ground, &mut self.revision);
    }

    pub fn follow(&mut self, index: Option<i32>) {
        Self::change(&mut self.followed, index, &mut self.revision);
    }

    pub fn resize(&mut self) {
        Self::change(&mut self.has_own_size, true, &mut self.revision);
    }

    pub fn turn(&mut self, was_mirrored: bool) {
        let before = self.turned_from.unwrap_or(was_mirrored);
        Self::change(&mut self.turned_from, Some(before), &mut self.revision);
    }

    pub fn place_ghost(&mut self, ghost: Ghost) -> u32 {
        self.last_ghost = self.last_ghost.wrapping_add(1);
        let id = self.last_ghost;
        if self.ghosts.len() < MOST_GHOSTS && ghost.code.len() <= LONGEST_WORDS {
            self.singles.insert(id, self.ghosts.len());
            self.ghosts.push(GhostFurni { id, ghost, key: stamp(), group: None });
            self.ghost_revision = stamp();
        }
        id
    }

    pub fn change_ghost(&mut self, id: u32, ghost: Ghost) {
        if ghost.code.len() <= LONGEST_WORDS
            && let Some(&index) = self.singles.get(&id)
            && self.ghosts[index].ghost != ghost
        {
            let item = &mut self.ghosts[index];
            let old = &item.ghost;
            if old.code != ghost.code || old.direction != ghost.direction || old.state != ghost.state {
                item.key = stamp();
            }
            item.ghost = ghost;
            self.ghost_revision = stamp();
        }
    }

    pub fn place_group(&mut self, ghosts: &[Ghost]) -> Option<u32> {
        if ghosts.is_empty()
            || ghosts.len() > MOST_GHOSTS - self.ghosts.len()
            || ghosts.iter().any(|g| g.code.len() > LONGEST_WORDS || g.height.is_some_and(|h| !h.is_finite()))
        {
            return None;
        }
        self.last_ghost = self.last_ghost.wrapping_add(1);
        let id = self.last_ghost;
        self.groups.insert(id, Offset::default());
        self.ghosts.extend(ghosts.iter().cloned().map(|ghost| GhostFurni { id, ghost, key: stamp(), group: Some(id) }));
        self.ghost_revision = stamp();
        Some(id)
    }

    pub fn move_group(&mut self, id: u32, dx: i32, dy: i32, dz: f32) {
        let next = Offset { dx, dy, dz };
        if dz.is_finite()
            && let Some(offset) = self.groups.get_mut(&id)
            && *offset != next
        {
            *offset = next;
            self.ghost_revision = stamp();
        }
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = (&GhostFurni, Offset)> {
        self.ghosts.iter().map(|g| (g, g.group.map_or_else(Offset::default, |id| self.groups[&id])))
    }

    // Preserve insertion order (including for translucent sprites), repairing only shifted indices.
    fn discard(&mut self, id: u32, start: usize) {
        self.ghosts.retain(|g| g.id != id);
        for (i, g) in self.ghosts.iter().enumerate().skip(start) {
            if g.group.is_none() {
                self.singles.insert(g.id, i);
            }
        }
        self.ghost_revision = stamp();
    }

    pub fn remove_group(&mut self, id: u32) {
        if self.groups.remove(&id).is_some() {
            self.discard(id, 0);
        }
    }

    pub fn remove_ghost(&mut self, id: u32) {
        if let Some(start) = self.singles.remove(&id) {
            self.discard(id, start);
        }
    }

    pub fn remove_ghosts(&mut self) {
        self.ghosts.clear();
        self.singles.clear();
        self.groups.clear();
        self.ghost_revision = 0;
    }

    pub fn place_lamp(&mut self, lamp: Lamp) -> u32 {
        self.last_lamp = self.last_lamp.wrapping_add(1);
        if self.lamps.len() < MOST_LAMPS {
            self.lamps.push((self.last_lamp, lamp));
            self.revision += 1;
        }
        self.last_lamp
    }

    pub fn change_lamp(&mut self, id: u32, lamp: Lamp) {
        if let Some((_, before)) = self.lamps.iter_mut().find(|(known, _)| *known == id) {
            Self::change(before, lamp, &mut self.revision);
        }
    }

    pub fn remove_lamp(&mut self, id: u32) {
        let count = self.lamps.len();
        self.lamps.retain(|(known, _)| *known != id);
        self.revision += u64::from(self.lamps.len() != count);
    }

    pub fn remove_lamps(&mut self) {
        self.revision += u64::from(!self.lamps.is_empty());
        self.lamps.clear();
    }

    pub fn atmosphere(&mut self, atmosphere: Atmosphere) {
        Self::change(&mut self.atmosphere, atmosphere, &mut self.revision);
    }

    pub fn leave_room(&mut self) {
        self.paints.retain(|layer| !matches!(layer.things, Things::One(_) | Things::OneFurni(_)));
        self.remove_ghosts();
        self.lamps.clear();
        self.followed = None;
        self.turned_from = None;
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_motion_is_absolute_and_does_not_invalidate_room_paints() {
        let mut decor = Decor::default();
        let tile = Ghost::new("chair", (1, 2)).height(2.5);
        let id = decor.place_group(&[tile.clone(), tile.clone()]).unwrap();
        let second = decor.place_group(std::slice::from_ref(&tile)).unwrap();
        let keys = decor.entries().map(|(item, _)| item.key).collect::<Vec<_>>();
        assert_ne!(keys[0], keys[1]);
        decor.move_group(id, 1, 1, 0.1);
        decor.move_group(id, 3, -2, 1.5);
        let revision = decor.ghost_revision;
        decor.move_group(id, 3, -2, 1.5);
        decor.move_group(id, 4, 5, f32::NAN);
        assert_eq!(decor.ghost_revision, revision);
        let offset = Offset { dx: 3, dy: -2, dz: 1.5 };
        assert_eq!(decor.entries().map(|(_, delta)| delta).collect::<Vec<_>>(), [offset, offset, Offset::default()]);
        assert_eq!(decor.entries().map(|(item, _)| item.key).collect::<Vec<_>>(), keys);
        assert!(decor.entries().all(|(item, _)| item.ghost == tile));
        decor.remove_group(id);
        assert_eq!(decor.entries().next().unwrap().0.id, second);
        decor.remove_ghosts();
        decor.move_group(second, 1, 1, 0.);
        assert!(decor.groups.is_empty() && decor.ghosts.is_empty());
        assert_eq!(decor.revision, 0);
    }

    #[test]
    fn groups_share_the_budget_and_never_partly_appear() {
        let mut decor = Decor::default();
        let tile = Ghost::new("chair", (0, 0));
        assert_eq!(decor.place_group(&[]), None);
        assert_eq!(decor.place_group(&[tile.clone(), tile.clone().height(f32::NAN)]), None);
        assert_eq!(decor.place_group(&[Ghost::new("x".repeat(LONGEST_WORDS + 1), (0, 0))]), None);
        let first = decor.place_ghost(tile.clone());
        let all = vec![tile.clone(); MOST_GHOSTS];
        assert_eq!(decor.place_group(&all), None);
        assert_eq!(decor.weight(), 1);
        let group = decor.place_group(&all[1..]).unwrap();
        decor.place_ghost(tile);
        assert_eq!(decor.weight(), MOST_GHOSTS);
        decor.remove_ghost(group);
        decor.remove_group(first);
        assert_eq!(decor.weight(), MOST_GHOSTS);
        decor.leave_room();
        assert!(decor.singles.is_empty() && decor.groups.is_empty() && decor.ghosts.is_empty());
    }

    #[test]
    fn individual_handles_survive_removals_and_repaints() {
        let tile = Ghost::new("chair", (2, 1));
        let mut decor = Decor::default();
        let a = decor.place_ghost(tile.clone());
        let group = decor.place_group(&[tile.clone(), tile.clone()]).unwrap();
        let b = decor.place_ghost(tile.clone());
        let key = decor.ghosts[3].key;
        decor.remove_ghost(a);
        decor.remove_group(group);
        decor.change_ghost(b, tile.clone().opacity(45));
        assert_eq!(decor.ghosts[0].key, key);
        assert_eq!(decor.ghosts[0].ghost, tile.clone().opacity(45));
        decor.change_ghost(b, tile.state(2));
        assert_ne!(decor.ghosts[0].key, key);
        assert_eq!(decor.revision, 0);
        decor.clean_all();
        assert!(decor.singles.is_empty() && decor.groups.is_empty());
    }
}
