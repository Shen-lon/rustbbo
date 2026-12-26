//! Cache dense runs of ghost sprites in local coordinates. Runs end whenever
//! a regular scene item must be drawn between two ghosts, even on a depth tie.
use std::ops::Range;

use ahash::AHashMap;
use render::{Blend, ComposeKind, Composite, Quad, Region, Renderer, TexRect};

use super::{Painter, UNDYED, far_first};
use crate::engine::compose::PENDING_PAGE;

// Small, fixed groups reduce re-composition when a character moves between
// layers. At the demo scale 1024 quads cover about 200 items.
const BLOCK: usize = 1024;
const MIN: usize = 96;
// A cache miss requires a render pass and an atlas copy. Never rebuild a
// whole stack in a single frame when the user reaches a new position.
const BUILDS_PER_FRAME: usize = 3;
const MAX_TEXELS: usize = 24 * 1024 * 1024;
const MAX_STAMPS: usize = 400_000;
const MAX_EDGE: usize = 1536;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Sprite {
    tex: TexRect,
    x: u16,
    y: u16,
    tint: [u8; 4],
    flip: bool,
}

struct Cached {
    image: Region,
    last: u64,
    sources: Vec<TexRect>,
}

#[derive(Default)]
struct Pages {
    map: AHashMap<Vec<Sprite>, Cached>,
    stamp: Vec<Sprite>,
    sources: Vec<Quad>,
    tick: u64,
    pixels: usize,
    stamps: usize,
    builds: usize,
}

fn intersects(a: TexRect, b: TexRect) -> bool {
    a.page == b.page
        && a.x < b.x.saturating_add(b.w)
        && b.x < a.x.saturating_add(a.w)
        && a.y < b.y.saturating_add(b.h)
        && b.y < a.y.saturating_add(a.h)
}

impl Pages {
    fn begin(&mut self, renderer: &mut Renderer) {
        self.tick += 1;
        self.builds = 0;
        if self.map.is_empty() {
            return;
        }
        let mut retired = Vec::new();
        let writes = renderer.atlas.recent_writes();
        for (key, entry) in &self.map {
            let stale = self.tick - entry.last > 90
                || writes.is_none_or(|areas| areas.iter().any(|a| entry.sources.iter().any(|b| intersects(*a, *b))));
            if stale {
                retired.push(key.clone());
            }
        }
        for key in retired {
            self.release(renderer, &key);
        }
    }

    fn release(&mut self, renderer: &mut Renderer, key: &[Sprite]) {
        if let Some(entry) = self.map.remove(key) {
            self.pixels -= usize::from(entry.image.rect.w) * usize::from(entry.image.rect.h);
            self.stamps -= key.len();
            renderer.free(entry.image);
        }
    }

    fn reset(&mut self, renderer: &mut Renderer) {
        for (_, entry) in self.map.drain() {
            renderer.free(entry.image);
        }
        self.pixels = 0;
        self.stamps = 0;
    }

    // Only the normal, untiled ghost sprites created by Painter::layers and
    // GlowScratch reach this code. Pending glow textures stay on the ordinary path.
    fn image(&mut self, renderer: &mut Renderer, items: &[(f64, Quad)], order: &[(u64, u32)]) -> Option<Quad> {
        let q = |index: u32| &items[index as usize].1;
        let [x, y] = q(order[0].1).origin;
        let (mut left, mut top, mut right, mut bottom) = (x, y, x, y);
        let mut area = 0usize;
        for &(_, i) in order {
            let s = q(i);
            let [u, v] = s.origin;
            if s.blend != Blend::Normal
                || s.tex.page >= PENDING_PAGE
                || s.filter.is_some()
                || s.opacity != 1.0
                || s.greyscale
                || s.add != [0; 3]
                || s.clip != render::Clip::None
                || s.axis_x != [f32::from(s.tex.w), 0.]
                || s.axis_y != [0., f32::from(s.tex.h)]
                || s.offset != [0.; 2]
                || s.repeat[0].abs() != 1.
                || s.repeat[1] != 1.
                || (u - x).fract() != 0.
                || (v - y).fract() != 0.
            {
                return None;
            }
            left = left.min(u);
            top = top.min(v);
            right = right.max(u + s.axis_x[0]);
            bottom = bottom.max(v + s.axis_y[1]);
            area = area.saturating_add(usize::from(s.tex.w) * usize::from(s.tex.h));
        }
        let (w, h) = ((right - left) as usize, (bottom - top) as usize);
        if w == 0 || h == 0 || w > MAX_EDGE || h > MAX_EDGE || area < w * h * 4 {
            return None;
        }
        self.stamp.clear();
        self.stamp.extend(order.iter().map(|&(_, i)| {
            let s = q(i);
            Sprite { tex: s.tex, x: (s.origin[0] - left) as u16, y: (s.origin[1] - top) as u16, tint: s.color, flip: s.repeat[0] < 0. }
        }));
        if let Some(hit) = self.map.get_mut(self.stamp.as_slice()) {
            hit.last = self.tick;
            return Some(Quad::sprite(hit.image.rect, left, top, false));
        }
        // Cache hits still work when the budget is spent. The caller emits
        // all original quads for any block we can't build on this frame.
        if self.builds >= BUILDS_PER_FRAME {
            return None;
        }
        // Never evict a texture referenced by a quad in this frame.
        while self.pixels + w * h > MAX_TEXELS || self.stamps + order.len() > MAX_STAMPS {
            let oldest = self.map.iter().filter(|(_, e)| e.last < self.tick).min_by_key(|(_, e)| e.last)?.0.clone();
            self.release(renderer, &oldest);
        }
        self.sources.clear();
        self.sources.extend(order.iter().map(|&(_, i)| {
            let mut s = *q(i);
            s.origin[0] -= left;
            s.origin[1] -= top;
            s
        }));
        self.builds += 1;
        let image = renderer.compose(&Composite { width: w as u32, height: h as u32, quads: &self.sources, kind: ComposeKind::Image })?;
        let quad = Quad::sprite(image.rect, left, top, false);
        let mut sources: Vec<_> = self.stamp.iter().map(|s| s.tex).collect();
        sources.sort_unstable_by_key(|r| (r.page, r.x, r.y, r.w, r.h));
        sources.dedup();
        self.map.insert(self.stamp.clone(), Cached { image, last: self.tick, sources });
        self.pixels += w * h;
        self.stamps += order.len();
        Some(quad)
    }
}

#[derive(Default)]
pub(super) struct GhostLayers {
    pub(super) span: Range<usize>,
    keys: Vec<(u64, u32)>,
    cuts: Vec<usize>,
    out: Vec<(f64, Quad)>,
    pages: Pages,
}

fn sorted_keys(items: &[(f64, Quad)], keys: &mut Vec<(u64, u32)>) {
    if keys.len() != items.len() {
        keys.clear();
        keys.extend(items.iter().enumerate().map(|(i, (d, _))| (far_first(*d), i as u32)));
        keys.sort_unstable();
    } else {
        for (depth, i) in keys.iter_mut() {
            *depth = far_first(items[*i as usize].0);
        }
        if !keys.is_sorted() {
            keys.sort_unstable();
        }
    }
}

fn split_at_room_items(keys: &[(u64, u32)], before: &[(f64, Quad)], after: &[(f64, Quad)], cuts: &mut Vec<usize>) {
    cuts.clear();
    // Fixed block boundaries allow unaffected blocks to survive avatar movement.
    cuts.extend((0..keys.len()).step_by(BLOCK));
    for (items, first) in [(before, true), (after, false)] {
        for (depth, _) in items {
            let d = far_first(*depth);
            let boundary = keys.partition_point(|&(v, _)| v < d || (!first && v == d));
            cuts.push(boundary);
        }
    }
    cuts.push(keys.len());
    cuts.sort_unstable();
    cuts.dedup();
}

impl Painter {
    pub(crate) fn mark_ghosts(&mut self, from: usize) {
        // Projecting equal depths on different tiles can give slightly
        // different last bits. Ignore noise far below a screen-X tie-breaker
        // so overlapping previews don't change order on every translation.
        for (d, _) in &mut self.items[from..] {
            *d = (*d * 1.0e10).round() / 1.0e10;
        }
        self.ghost_layers.span = from..self.items.len();
    }

    pub(crate) fn forget_ghosts(&mut self, renderer: &mut Renderer) {
        self.ghost_layers.pages.reset(renderer);
    }

    pub(crate) fn compact_ghosts(&mut self, renderer: &mut Renderer, native: bool) {
        let GhostLayers { span, keys, cuts, out, pages } = &mut self.ghost_layers;
        if !native || span.len() < MIN || self.owners.is_some() || self.scene.is_active() || self.colors.sprites != UNDYED {
            pages.reset(renderer);
            return;
        }
        pages.begin(renderer);
        let ghosts = &self.items[span.clone()];
        sorted_keys(ghosts, keys);
        split_at_room_items(keys, &self.items[..span.start], &self.items[span.end..], cuts);
        out.clear();
        for pair in cuts.windows(2) {
            let range = &keys[pair[0]..pair[1]];
            if range.len() >= MIN
                && let Some(q) = pages.image(renderer, ghosts, range)
            {
                out.push((ghosts[range[0].1 as usize].0, q));
            } else {
                out.extend(range.iter().map(|&(_, i)| ghosts[i as usize]));
            }
        }
        // Every ghost is unlit and casts no shadow. Remove only the redundant
        // slots from this span so later room objects keep their own lighting.
        let redundant = (span.start + out.len())..span.end;
        self.items.splice(span.clone(), out.drain(..));
        self.remove_ghost_slots(redundant);
    }

    fn remove_ghost_slots(&mut self, redundant: Range<usize>) {
        self.lights.drain(redundant.clone());
        self.surfaces.drain(redundant.clone());
        self.casts.drain(redundant);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(depth: f64) -> (f64, Quad) {
        (depth, Quad::sprite(TexRect { page: 1, x: 0, y: 0, w: 8, h: 8 }, 0., 0., false))
    }

    #[test]
    fn interleaved_room_items_and_equal_depths_are_never_flattened_together() {
        let mut keys = vec![];
        sorted_keys(&[item(8.), item(6.), item(8.), item(10.), item(4.)], &mut keys);
        assert_eq!(keys.iter().map(|k| k.1).collect::<Vec<_>>(), [3, 0, 2, 1, 4]);
        let mut cuts = vec![];
        split_at_room_items(&keys, &[item(8.)], &[item(8.), item(5.)], &mut cuts);
        assert_eq!(cuts, [0, 1, 3, 4, 5]);
        sorted_keys(&[item(1.), item(1.), item(1.), item(1.), item(1.)], &mut keys);
        assert_eq!(keys.iter().map(|k| k.1).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn identical_depths_stay_in_order_when_translated() {
        let mut painter = Painter::default();
        for shift in [-2.121, 0., 1.414] {
            painter.clear();
            painter.items.extend([item(shift), item(shift + 1e-14), item(shift + 12e-8)]);
            painter.mark_ghosts(0);
            let mut keys = vec![];
            sorted_keys(&painter.items, &mut keys);
            assert_eq!(keys.iter().map(|k| k.1).collect::<Vec<_>>(), [2, 0, 1]);
        }
    }

    #[test]
    fn compacted_ghosts_preserve_the_lighting_of_surrounding_objects() {
        let mut painter = Painter::default();
        let floor = render::Surface::floor([2., 3., 1.]);
        let wall = render::Surface::facing_x([4., 5., 6.]);
        let empty = render::Surface::UNLIT;
        painter.surfaces = vec![floor, empty, empty, empty, wall];
        painter.lights = vec![11, 0, 0, 0, 42];
        painter.casts = vec![2, 0, 0, 0, 7];
        painter.remove_ghost_slots(2..4);
        assert_eq!(painter.surfaces, [floor, empty, wall]);
        assert_eq!(painter.lights, [11, 0, 42]);
        assert_eq!(painter.casts, [2, 0, 7]);
    }

    #[test]
    fn replacing_an_atlas_subimage_invalidates_only_intersections() {
        let a = TexRect { page: 1, x: 20, y: 10, w: 7, h: 8 };
        assert!(intersects(a, TexRect { x: 26, ..a }));
        assert!(!intersects(a, TexRect { x: 27, ..a }));
        assert!(!intersects(a, TexRect { page: 2, ..a }));
    }
}
