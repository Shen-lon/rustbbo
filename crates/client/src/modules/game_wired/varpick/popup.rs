use proto::messages::WiredVariable;
use ui::layout::{Node, TOOL_TIP_CAPTION};
use ui::skin::Rect;
use ui::tag;
use ui::window::{Context, Window};

use super::super::shades::{Palette, ink, opaque, restyle_scrollbar};
use super::super::variables::{TYPE_CUSTOM, TYPE_DYNAMIC, TYPE_INTERNAL};
use super::tree::{TreeNode, tree};
use super::{INPUT, Listed, PickerEvent, Tab, VariablePicker};
use crate::windows::path::has;

const TYPE_REFERENCE: i32 = 2;
const MAX_LIST_HEIGHT: i32 = 300;
const SCROLLBAR_WIDTH: i32 = 9;
const HOVER_BG: u32 = 4292927712;
const MODE1_BG: u32 = 4293914607;
const MODE2_BG: u32 = 4294638330;
const TAB_SELECTED: (u32, u32) = (14737632, 4289374890);
const TAB_HOVER: (u32, u32) = (15724527, 4291611852);
const TAB_NONE: (u32, u32) = (16448250, 4292730333);
const DISABLED_BLEND: f32 = 0.55;
const SHADED_TAB_BLEND: f32 = 0.72;
const TAB_PREFIX: &str = "vp_tab_";
const NODE_PREFIX: &str = "vp_node_";
const LIST_PREFIX: &str = "vp_list_";

struct TabLook {
    fill: u32,
    shadow: u32,
    blend: f32,
}

impl TabLook {
    fn of(palette: Option<&Palette>, active: bool, hovered: bool) -> Self {
        if let Some(palette) = palette {
            let fill = if active {
                palette.choice
            } else if hovered {
                palette.over
            } else {
                palette.inactive
            };
            let shadow = if active { palette.glow } else { palette.shadow };
            return Self { fill, shadow, blend: if active || hovered { 1.0 } else { SHADED_TAB_BLEND } };
        }
        let ((fill, shadow), blend) = if active {
            (TAB_SELECTED, 0.6)
        } else if hovered {
            (TAB_HOVER, 0.5)
        } else {
            (TAB_NONE, 0.4)
        };
        Self { fill, shadow, blend }
    }
}

fn row_color(palette: Option<&Palette>, index: usize, hovered: bool) -> u32 {
    let is_even = index.is_multiple_of(2);
    match palette {
        Some(palette) if hovered => palette.choice,
        Some(palette) if is_even => palette.stripe,
        Some(palette) => palette.alternate,
        None if hovered => HOVER_BG,
        None if is_even => MODE1_BG,
        None => MODE2_BG,
    }
}

fn list_name(level: usize) -> String {
    format!("{LIST_PREFIX}{level}")
}

fn node_name(level: usize, index: usize) -> String {
    format!("{NODE_PREFIX}{level}_{index}")
}

fn place_lists(window: &mut Window, anchors: &[String], bottom: i32) {
    for (level, anchor) in anchors.iter().enumerate() {
        let Some(row) = window.root.rect_at(&[anchor]) else { break };
        let list = &window.root.children[level + 1];
        let y = row.y.min(bottom - list.rect.h).max(0);
        if list.rect.y != y {
            window.root.children[level + 1].rect.y = y;
        }
    }
    let (w, h) = window.root.children.iter().fold((0, 0), |(w, h), c| (w.max(c.rect.x + c.rect.w), h.max(c.rect.y + c.rect.h)));
    let bounds = Rect::new(0, 0, w, h);
    if window.root.rect != bounds {
        window.root.rect = bounds;
    }
}

#[derive(Debug, Clone)]
pub(super) struct Templates {
    pub(super) inline: Node,
    expanded: Node,
    tab: Node,
    overview: Node,
    node: Node,
}

impl Templates {
    fn scrollbar_width(&self, count: usize) -> i32 {
        if count as i32 * self.node.rect.h > MAX_LIST_HEIGHT { SCROLLBAR_WIDTH } else { 0 }
    }

    pub(super) fn new(template: &Node) -> Option<Self> {
        let mut inline = template.clone();
        let mut wrapper = inline.take("expanded_view_wrapper")?;
        let mut expanded = wrapper.take("expanded_view")?;
        let tab = expanded.take("button_template")?;
        let overview = expanded.take("variable_overview_template")?;
        let node = expanded.take("node_template")?;
        Some(Self { inline, expanded, tab, overview, node })
    }
}

fn shade(expanded: &mut Node, palette: &Palette) {
    expanded.color = Some(palette.field);
    if let Some(tabs) = expanded.find_mut("tab_background") {
        tabs.color = Some(palette.inactive);
        tabs.visible = true;
    }
    if let Some(splitter) = expanded.find_mut("splitter") {
        splitter.color = Some(palette.line);
    }
    if let Some(label) = expanded.find_mut("empty_label") {
        ink(label, palette.ink);
    }
    if let Some(cancel) = expanded.find_mut("cancel_search_icon") {
        cancel.set_image(format!("{}var_picker_cancel_search", palette.prefix));
    }
}

impl VariablePicker {
    fn pick(&self, pred: impl Fn(&WiredVariable) -> bool) -> Vec<&WiredVariable> {
        self.filtered.iter().filter(|v| pred(v)).collect()
    }

    pub(super) fn tab_nodes(&self, tab: Tab) -> TreeNode {
        match tab {
            Tab::All => tree(&self.pick(|_| true), false),
            Tab::Recent => {
                let list: Vec<&WiredVariable> = self.recent.iter().filter_map(|id| self.filtered.iter().find(|v| v.id == *id)).collect();
                tree(&list, true)
            }
            Tab::UserCreated => tree(&self.pick(|v| v.variable_type == TYPE_CUSTOM || v.variable_type == TYPE_REFERENCE), false),
            Tab::Dynamic => tree(&self.pick(|v| v.variable_type == TYPE_DYNAMIC), false),
            Tab::Internal => tree(&self.pick(|v| v.variable_type == TYPE_INTERNAL), false),
            Tab::Search => {
                if self.text.is_empty() {
                    return TreeNode::default();
                }
                let words: Vec<String> = self.text.split(' ').map(str::to_lowercase).collect();
                tree(&self.pick(|v| words.iter().all(|w| v.name.to_lowercase().contains(w.as_str()))), true)
            }
        }
    }

    pub(super) fn selectable(&self, n: &TreeNode) -> bool {
        n.variable.as_ref().is_some_and(|v| self.filter.accepts(v))
    }

    fn disabled(&self, n: &TreeNode) -> bool {
        !self.selectable(n) && n.children.iter().all(|c| self.disabled(c))
    }

    fn kept_scroll(&self, level: usize) -> i32 {
        let is_same = self
            .listed
            .as_ref()
            .is_some_and(|last| last.tab == self.tab && last.text == self.text && last.hover.get(..level) == self.hover.get(..level));
        let before = self.popup.as_ref().filter(|_| is_same).and_then(|popup| popup.root.find(&list_name(level)));
        before.and_then(|list| list.find_tag(tag::ITEMLIST)).map_or(0, |list| list.scroll)
    }

    fn list_node(&self, t: &Templates, nodes: &[TreeNode], level: usize, width: i32, root: bool, texts: &impl Fn(&str) -> String) -> Node {
        let mut list = t.overview.clone();
        list.name = list_name(level).into();
        if !root {
            list.style = self.palette.map_or(12, Palette::input_style);
        }
        if let Some(palette) = self.palette {
            list.color = Some(palette.field);
            restyle_scrollbar(&mut list, palette);
        }
        let height = (nodes.len() as i32 * t.node.rect.h).min(MAX_LIST_HEIGHT);
        let scrollbar = t.scrollbar_width(nodes.len());
        let row_w = (width - scrollbar - if root { 0 } else { 3 }).max(0);
        let rows: Vec<Node> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let mut row = t.node.clone();
                row.name = node_name(level, i).into();
                let hovered = self.hover.get(level) == Some(&i);
                row.color = Some(row_color(self.palette, i, hovered));
                let disabled = self.disabled(n);
                let tip = if disabled {
                    texts("wiredfurni.variable_picker.tooltip_disabled")
                } else if self.selectable(n) {
                    String::new()
                } else {
                    texts("wiredfurni.variable_picker.tooltip_not_selectable")
                };
                if !tip.is_empty() {
                    row.vars.insert(TOOL_TIP_CAPTION.into(), tip.into());
                }
                if let Some(icon) = row.find_mut("right_triangle_icon") {
                    icon.visible = !n.children.is_empty();
                    if let Some(palette) = self.palette {
                        icon.color = Some(palette.arrow);
                    }
                    icon.blend = if disabled { DISABLED_BLEND } else { 1.0 };
                }
                if let Some(name) = row.find_mut("node_name") {
                    name.caption = n.name.clone();
                    if let Some(palette) = self.palette {
                        ink(name, if hovered { palette.ink } else { palette.entry });
                    }
                    name.blend = if disabled { DISABLED_BLEND } else { 1.0 };
                }
                let h = row.rect.h;
                row.resize(row_w, h);
                if !root {
                    row.rect.x = 1;
                }
                row
            })
            .collect();
        let h = list.rect.h - list.find("nodes_list").map_or(0, |n| n.rect.h) + if nodes.is_empty() { 10 } else { height };
        list.resize(width, h);
        if let Some(items) = list.find_mut("nodes_list") {
            let w = items.rect.w;
            items.resize(w, if nodes.is_empty() { 10 } else { height });
            if scrollbar == 0 {
                if let Some(bar) = items.children.iter_mut().find(|c| ui::scrollbar::is_scrollbar(c)) {
                    bar.visible = false;
                }
                if let Some(inner) = items.find_tag_mut(tag::ITEMLIST) {
                    let h = inner.rect.h;
                    inner.resize(w - inner.rect.x, h);
                }
            }
            match items.find_tag_mut(tag::ITEMLIST) {
                Some(inner) => {
                    inner.children = rows;
                    inner.scroll = self.kept_scroll(level);
                }
                None => items.children = rows,
            }
        }
        list
    }

    pub fn rebuild_popup(&mut self, texts: &impl Fn(&str) -> String) {
        let (Some(t), true) = (self.templates.as_ref(), self.expanded) else { return };
        let mut expanded = t.expanded.clone();
        if let Some(style) = self.border_style() {
            expanded.style = style;
        }
        if let Some(palette) = self.palette {
            shade(&mut expanded, palette);
        }
        let h = expanded.rect.h;
        expanded.resize(self.width, h);
        let count = Tab::ALL.len() as i32;
        let base = (expanded.rect.w - 3) / count;
        let mut extra = (expanded.rect.w - 3) % count;
        let tabs: Vec<Node> = Tab::ALL
            .iter()
            .enumerate()
            .map(|(i, tab)| {
                let mut b = t.tab.clone();
                b.name = format!("{TAB_PREFIX}{i}").into();
                let w = base + if extra > 0 { 1 } else { 0 };
                extra -= 1;
                let h = b.rect.h;
                b.resize(w, h);
                b.vars.insert(TOOL_TIP_CAPTION.into(), texts(tab.tooltip()).into());
                let active = *tab == self.tab;
                let hovered = self.hovered_tab == Some(i);
                let look = TabLook::of(self.palette, active, hovered);
                if let Some(n) = b.find_mut("button_border") {
                    n.color = Some(look.fill);
                }
                if let Some(n) = b.find_mut("button_shadow") {
                    n.color = Some(look.shadow);
                }
                if let Some(n) = b.find_mut("button_img") {
                    n.set_image(format!("{}{}", self.palette.map_or("", |palette| palette.prefix), tab.asset()));
                    n.blend = look.blend;
                }
                b
            })
            .collect();
        if let Some(list) = expanded.find_mut("button_list") {
            list.children = tabs;
        }
        if let (Some(header), Some(main)) = (self.header.clone(), expanded.find_mut("main_cont")) {
            let mut header = header;
            if let Some(palette) = self.palette {
                header.background = true;
                header.color = Some(opaque(palette.body));
            }
            main.children.insert(0, header);
        }
        if let Some(wrapper) = expanded.find_mut("search_wrapper_expanded")
            && let Some(region) = t.inline.find("input_field_region")
        {
            let mut region = region.clone();
            let (w, h) = (wrapper.rect.w, wrapper.rect.h);
            region.resize(w, h);
            self.fill_input(&mut region, true);
            wrapper.children = vec![region];
        }
        if let Some(cancel) = expanded.find_mut("cancel_search") {
            cancel.visible = !self.text.is_empty();
        }
        let nodes = self.tab_nodes(self.tab);
        let content_w = expanded.find("content_box").map_or(0, |c| c.rect.w);
        if let Some(content) = expanded.find_mut("content_box") {
            let empty = nodes.children.is_empty();
            if let Some(e) = content.find_mut("empty_container") {
                e.visible = empty;
            }
            let height = if empty {
                content.find("empty_container").map_or(content.rect.h, |e| e.rect.h)
            } else {
                let list = self.list_node(t, &nodes.children, 0, content_w, true, texts);
                let h = list.rect.h;
                content.children.retain(|c| &*c.name == "empty_container");
                content.children.push(list);
                h
            };
            content.rect.h = height;
        }
        let mut level_nodes = &nodes.children;
        let mut x = expanded.find("content_box").map_or(0, |c| c.rect.x);
        let mut children = vec![expanded];
        let mut anchors = Vec::new();
        for (level, &i) in self.hover.iter().enumerate() {
            let Some(n) = level_nodes.get(i) else { break };
            if n.children.is_empty() {
                break;
            }
            let anchor = node_name(level, i);
            let Some(row) = children[level].find(&anchor) else { break };
            x += row.rect.x + row.rect.w + t.scrollbar_width(level_nodes.len());
            let mut list = self.list_node(t, &n.children, level + 1, row.rect.w, false, texts);
            list.rect.x = x;
            anchors.push(anchor);
            children.push(list);
            level_nodes = &n.children;
        }
        let mut window = self.popup.take().unwrap_or_else(|| Window::new(Node::default()).in_context(Context::Popups));
        window.root = Node { children, ..Node::default() }.into();
        window.arrange();
        place_lists(&mut window, &anchors, i32::MAX);
        self.listed = Some(Listed { tab: self.tab, text: self.text.clone(), hover: self.hover.clone(), anchors });
        self.popup = Some(window);
    }

    pub fn popup_window(&mut self, desktop_height: i32) -> Option<&mut Window> {
        let window = self.popup.as_mut()?;
        if let Some(listed) = &self.listed
            && !listed.anchors.is_empty()
        {
            place_lists(window, &listed.anchors, desktop_height - window.origin.1);
        }
        Some(window)
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.popup.as_ref().is_some_and(|p| p.contains(x, y))
    }

    fn node_at<'a>(&self, nodes: &'a TreeNode, level: usize, index: usize) -> Option<&'a TreeNode> {
        let mut list = &nodes.children;
        for &i in self.hover.iter().take(level) {
            list = &list.get(i)?.children;
        }
        list.get(index)
    }

    fn parse(name: &str, prefix: &str) -> Option<(usize, usize)> {
        let rest = name.strip_prefix(prefix)?;
        let (a, b) = rest.split_once('_')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    }

    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let Some(path) = self.popup.as_ref().and_then(|p| p.hit(x, y)) else { return false };
        let mut changed = false;
        let tab = path.iter().find_map(|p| p.strip_prefix(TAB_PREFIX)?.parse::<usize>().ok());
        if tab != self.hovered_tab {
            self.hovered_tab = tab;
            changed = true;
        }
        if let Some((level, index)) = path.iter().find_map(|p| Self::parse(p, NODE_PREFIX))
            && self.hover.get(level) != Some(&index)
        {
            self.hover.truncate(level);
            self.hover.push(index);
            changed = true;
        }
        changed
    }

    pub fn click_popup(&mut self, x: i32, y: i32, texts: &impl Fn(&str) -> String) -> Vec<PickerEvent> {
        let Some(path) = self.popup.as_ref().and_then(|p| p.hit(x, y)) else { return Vec::new() };
        if let Some(i) = path.iter().find_map(|p| p.strip_prefix(TAB_PREFIX)?.parse::<usize>().ok()) {
            self.tab = Tab::ALL[i.min(Tab::ALL.len() - 1)];
            self.hover.clear();
            self.rebuild_popup(texts);
            return vec![PickerEvent::Focus(self.text.clone())];
        }
        if has(&path, "cancel_search") {
            self.text.clear();
            let changed = self.select(None);
            let focus = if self.below { self.expand_below(self.anchor, texts) } else { self.expand(self.anchor, texts) };
            return vec![changed, focus];
        }
        if let Some((level, index)) = path.iter().find_map(|p| Self::parse(p, NODE_PREFIX)) {
            let nodes = self.tab_nodes(self.tab);
            let picked = self.node_at(&nodes, level, index).filter(|n| self.selectable(n)).map(|n| n.variable.clone());
            if let Some(v) = picked {
                return vec![self.select(v)];
            }
        }
        if path.iter().any(|p| p == INPUT || p == "input_field_region") {
            return vec![PickerEvent::Focus(self.text.clone())];
        }
        Vec::new()
    }
}
