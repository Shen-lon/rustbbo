use ahash::AHashSet;
use proto::messages::UnitKind;
use ui::animation::Fading;

use super::blocked::DisplayName;
use super::subject::flag;
use super::{AvatarMenu, name};
use crate::engine::pick::Target;
use crate::host::{Ctx, Frame, State};
use crate::modules::game_avatar::own_unit;
use crate::scene::selection::select;
use crate::widgets::context_menu::locate;
use crate::windows::WindowPainter;

const SELECTS_FROM_THE_TOOLBAR: &str = "simple.memenu.enabled";

pub(super) fn build(state: &mut State, shown: name::Shown, now_ms: f64) -> Option<name::NameTag> {
    let boot = state.boot.as_ref()?;
    let mut tag = name::NameTag::new(&boot.content.ui.avatar_info.root, shown, now_ms);
    crate::windows::autosize(&mut tag.window, &boot.content.ui, &mut state.text);
    tag.window.arrange();
    Some(tag)
}

pub(super) fn relationship(state: &State, kind: UnitKind, user_id: i32) -> i32 {
    match kind {
        UnitKind::User => state.friends.get(&user_id).map_or(0, |f| i32::from(f.relationship_status)),
        _ => 0,
    }
}

pub(super) fn paint(index: i32, tag: &mut name::NameTag, state: &mut State, frame: &mut Frame, now_ms: f64) -> bool {
    let blend = tag.blend(now_ms);
    let Some(boot) = state.boot.as_ref() else { return false };
    let Some((rect, location)) = locate::unit(state, index).filter(|_| blend > 0.0) else { return false };
    let b = tag.window.root.rect;
    let (x, y) = tag.anchor.place(rect, location, (b.w, b.h), tag.clearance);
    tag.window.origin = (x - b.x, y - b.y);
    let start = frame.overlay.quads.len();
    WindowPainter::new(&boot.content.ui, &mut state.assets, &mut state.text, &mut frame.overlay).passive(&tag.window, &mut state.ui);
    for q in &mut frame.overlay.quads[start..] {
        q.opacity *= blend as f32;
    }
    true
}

impl AvatarMenu {
    fn hovered_unit(&mut self, state: &State, x: f32, y: f32) -> Option<i32> {
        let Some(masks) = state.assets.masks.as_ref().filter(|_| !state.over_ui(x, y) && !state.is_decorating()) else {
            self.hover_targets.clear();
            return None;
        };
        let (px, py) = state.screen.unzoom(x, y);
        let mut current = AHashSet::new();
        let mut picked = self.hovered;
        for hit in state.hits.from_nearest(|h| masks.test(h, px, py) && state.clickable(h.target)) {
            if !current.insert(hit.target) || self.hover_targets.contains(&hit.target) {
                continue;
            }
            picked = match hit.target {
                Target::Unit(index) => Some(index),
                Target::Furni(id) | Target::WallItem(id) => picked.filter(|&index| index == id),
            };
        }
        for &target in self.hover_targets.difference(&current) {
            let (Target::Unit(id) | Target::Furni(id) | Target::WallItem(id)) = target;
            if picked == Some(id) {
                picked = None;
                break;
            }
        }
        self.hover_targets = current;
        picked
    }

    pub(super) fn hover_unit(&mut self, ctx: &mut Ctx, x: f32, y: f32) {
        let picked = self.hovered_unit(ctx.state, x, y);
        if picked == self.hovered {
            return;
        }
        if self.window.is_none() && self.name_tag.as_ref().is_some_and(|t| Some(t.index) == self.hovered) {
            self.name_tag = None;
        }
        self.hovered = picked;
        if let Some(index) = picked.filter(|_| self.window.is_none()) {
            self.show_name(ctx, index);
        }
    }

    pub(super) fn show_name(&mut self, ctx: &mut Ctx, index: i32) {
        if !ctx.state.is_playing_game() && self.name_tag.as_ref().is_none_or(|t| t.index != index) {
            self.tag_unit(ctx, index, Fading::Fades);
        }
    }

    pub(super) fn show_bot_name(&mut self, ctx: &mut Ctx, index: i32) {
        self.window = None;
        self.unit = None;
        let waited = ctx.state.wired_environment.has_click_user_wired;
        self.tag_unit(ctx, index, if waited { Fading::Stays } else { Fading::Fades });
    }

    fn tag_unit(&mut self, ctx: &mut Ctx, index: i32, fading: Fading) {
        self.name_tag = None;
        let now = ctx.time() * 1000.0;
        let state = &mut *ctx.state;
        let Some(unit) = state.units.get(index) else { return };
        let (user_id, kind) = (unit.info.web_id, unit.info.kind);
        let own = kind == UnitKind::User && state.me.as_ref().is_some_and(|m| m.id == user_id);
        let info = unit.info.clone();
        let name = DisplayName::of(state, &info);
        let fading = if own { Fading::Stays } else { fading };
        let shown = name::Shown { index, user_id, name, kind, fading, relationship: relationship(state, kind, user_id) };
        self.name_tag = build(state, shown, now);
    }

    pub(super) fn me_icon_clicked(&mut self, ctx: &mut Ctx) {
        let Some(index) = own_unit(ctx.state) else { return };
        if flag(ctx, SELECTS_FROM_THE_TOOLBAR) {
            select(ctx, Target::Unit(index));
        } else if self.is_user_menu_of(index) {
            self.dismiss();
        } else if !ctx.state.is_playing_game() && !ctx.state.is_decorating() {
            self.dismiss();
            self.tag_unit(ctx, index, Fading::Stays);
        }
    }

    pub(super) fn draw_name(&mut self, ctx: &mut Ctx, frame: &mut Frame) {
        let now = ctx.time() * 1000.0;
        let menu_open = self.window.is_some();
        let Some(tag) = self.name_tag.as_mut() else { return };
        if !menu_open && ctx.state.dressing.hides_hover_name(tag.index) {
            return;
        }
        if menu_open || !paint(tag.index, tag, ctx.state, frame, now) {
            self.name_tag = None;
        }
    }
}
