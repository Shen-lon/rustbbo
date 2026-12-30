mod filter;
mod history;
mod inline;
mod popup;
mod tree;

use ahash::AHashMap;
use proto::messages::WiredVariable;
use ui::layout::Node;
use ui::skin::Rect;
use ui::window::{Context, Window};

use self::popup::Templates;
use super::shades::Palette;
use super::variables::{self as vars, TYPE_DYNAMIC, TYPE_INTERNAL};

pub use self::filter::PickFilter;
pub use self::history::History;

const ILLUMINA_STYLE: i32 = 105;
pub const INPUT: &str = "input_field";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    All,
    Recent,
    UserCreated,
    Dynamic,
    Internal,
    Search,
}

impl Tab {
    const ALL: [Tab; 6] = [Self::All, Self::Recent, Self::UserCreated, Self::Dynamic, Self::Internal, Self::Search];

    fn asset(self) -> &'static str {
        match self {
            Self::All => "var_picker_all",
            Self::Recent => "var_picker_recent",
            Self::UserCreated => "var_picker_usermade",
            Self::Dynamic => "var_picker_smart",
            Self::Internal => "var_picker_internal",
            Self::Search => "var_picker_search",
        }
    }

    fn tooltip(self) -> &'static str {
        match self {
            Self::All => "wiredfurni.variable_picker.tab.all",
            Self::Recent => "wiredfurni.variable_picker.tab.recent",
            Self::UserCreated => "wiredfurni.variable_picker.tab.user_created",
            Self::Dynamic => "wiredfurni.variable_picker.tab.dynamic",
            Self::Internal => "wiredfurni.variable_picker.tab.internal",
            Self::Search => "wiredfurni.variable_picker.tab.search",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerEvent {
    Changed(Option<WiredVariable>),
    Focus(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Listed {
    tab: Tab,
    text: String,
    hover: Vec<usize>,
    anchors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct VariablePicker {
    templates: Option<Templates>,
    illumina: bool,
    palette: Option<&'static Palette>,
    input_sized: bool,
    below: bool,
    header: Option<Node>,
    filter: PickFilter,
    all: Vec<WiredVariable>,
    filtered: Vec<WiredVariable>,
    target: i32,
    initial: String,
    selected: Option<WiredVariable>,
    selected_by_target: AHashMap<i32, Option<WiredVariable>>,
    text: String,
    query_changed: bool,
    width: i32,
    expanded: bool,
    tab: Tab,
    hovered_tab: Option<usize>,
    hover: Vec<usize>,
    listed: Option<Listed>,
    pub popup: Option<Window>,
    room: i32,
    recent: Vec<String>,
    anchor: Rect,
}

impl VariablePicker {
    pub fn new(template: &Node, width: i32) -> Self {
        Self {
            templates: Templates::new(template),
            illumina: false,
            palette: None,
            input_sized: false,
            below: false,
            header: None,
            filter: PickFilter::default(),
            all: Vec::new(),
            filtered: Vec::new(),
            target: 0,
            initial: String::new(),
            selected: None,
            selected_by_target: AHashMap::default(),
            text: String::new(),
            query_changed: false,
            width,
            expanded: false,
            tab: Tab::UserCreated,
            hovered_tab: None,
            hover: Vec::new(),
            listed: None,
            popup: None,
            room: 0,
            recent: Vec::new(),
            anchor: Rect::default(),
        }
    }

    pub fn with_illumina_style(mut self) -> Self {
        self.illumina = true;
        self
    }

    pub fn sized_like_input(mut self) -> Self {
        self.input_sized = true;
        self
    }

    pub fn is_input_sized(&self) -> bool {
        self.input_sized
    }

    pub fn set_filter(&mut self, filter: PickFilter) {
        self.filter = filter;
    }

    pub fn set_header(&mut self, header: Option<Node>) {
        self.header = header;
    }

    pub fn set_template(&mut self, template: &Node) {
        self.templates = Templates::new(template);
    }

    pub fn set_palette(&mut self, palette: Option<&'static Palette>) {
        self.palette = palette;
    }

    fn border_style(&self) -> Option<i32> {
        self.palette.map(Palette::input_style).or(self.illumina.then_some(ILLUMINA_STYLE))
    }

    pub fn eligible(&self) -> impl Iterator<Item = &WiredVariable> {
        self.filtered.iter().filter(|v| self.filter.accepts(v))
    }

    pub fn select_silently(&mut self, v: Option<WiredVariable>) {
        let _ = self.select(v);
    }

    pub fn init(&mut self, all: &[WiredVariable], filter: PickFilter, initial: &str, target: i32) {
        self.filter = filter;
        self.target = target;
        self.initial = initial.to_string();
        self.query_changed = false;
        self.selected_by_target.clear();
        self.all = all.to_vec();
        self.refilter();
        let initial = self.filtered.iter().find(|v| v.id == self.initial).cloned();
        self.select(initial);
        self.tab = self.initial_tab();
    }

    fn refilter(&mut self) {
        let (target, initial) = (self.target, &self.initial);
        self.filtered =
            self.all.iter().filter(|v| !v.name.is_empty() && v.target == target && (!v.invisible || v.id == *initial)).cloned().collect();
    }

    pub fn set_target(&mut self, target: i32) -> Option<PickerEvent> {
        if target == self.target {
            return None;
        }
        if !self.below {
            self.collapse();
        }
        let _ = self.update_selected();
        self.target = target;
        self.refilter();
        let remembered = self.selected_by_target.get(&target).cloned().flatten();
        let event = self.select(remembered);
        if self.expanded {
            self.hover.clear();
        }
        Some(event)
    }

    pub fn chosen(&self) -> Option<&WiredVariable> {
        self.selected.as_ref()
    }

    pub fn selected_id(&self) -> String {
        self.selected.as_ref().map_or_else(|| vars::NO_VARIABLE_ID.to_string(), |v| v.id.clone())
    }

    fn initial_tab(&self) -> Tab {
        match self.selected.as_ref().map(|v| v.variable_type) {
            Some(TYPE_DYNAMIC) => Tab::Dynamic,
            Some(TYPE_INTERNAL) => Tab::Internal,
            _ => Tab::UserCreated,
        }
    }

    pub fn set_history(&mut self, room: i32, history: &History) {
        self.room = room;
        self.recent = history.get(room, self.target).to_vec();
    }

    pub fn set_width(&mut self, width: i32) {
        self.width = width;
    }

    pub fn selected(&mut self) -> Option<WiredVariable> {
        self.update_selected();
        self.selected.clone()
    }

    pub fn finalize(&mut self, history: &mut History) {
        self.update_selected();
        if let Some(v) = self.selected.as_ref() {
            history.add(self.room, v);
        }
    }

    fn select(&mut self, v: Option<WiredVariable>) -> PickerEvent {
        if !self.below {
            self.collapse();
        }
        self.selected_by_target.insert(self.target, v.clone());
        self.text = v.as_ref().map(|v| v.name.clone()).unwrap_or_default();
        self.selected = v.clone();
        self.query_changed = false;
        PickerEvent::Changed(v)
    }

    fn by_display_name(&self, text: &str) -> Option<WiredVariable> {
        let lower = text.to_lowercase();
        self.filtered.iter().find(|v| self.filter.accepts(v) && v.name.to_lowercase() == lower).cloned()
    }

    fn update_selected(&mut self) -> Option<PickerEvent> {
        if !self.query_changed {
            if self.selected.as_ref().is_some_and(|s| s.name == self.text) {
                return None;
            }
            return (self.text.is_empty() && self.selected.is_some()).then(|| self.select(None));
        }
        let mut out = None;
        if let Some(v) = self.by_display_name(&self.text)
            && self.selected.as_ref() != Some(&v)
        {
            out = Some(self.select(Some(v)));
        }
        if self.text.is_empty() && self.selected.is_some() {
            out = Some(self.select(None));
        }
        out
    }

    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    fn collapse(&mut self) {
        self.expanded = false;
        self.popup = None;
        self.hover.clear();
        self.hovered_tab = None;
    }

    pub fn expand_below(&mut self, anchor: Rect, texts: &impl Fn(&str) -> String) -> PickerEvent {
        if !self.expanded {
            self.below = true;
            self.width = anchor.w;
            self.anchor = anchor;
            self.expanded = true;
            self.query_changed = false;
            let mut window = Window::new(Node::default()).in_context(Context::Popups);
            window.origin = (anchor.x, anchor.y + anchor.h);
            self.popup = Some(window);
            self.rebuild_popup(texts);
        }
        PickerEvent::Focus(self.text.clone())
    }

    pub fn expand(&mut self, anchor: Rect, texts: &impl Fn(&str) -> String) -> PickerEvent {
        if !self.expanded {
            self.below = false;
            self.anchor = anchor;
            self.expanded = true;
            self.query_changed = false;
            let mut window = Window::new(Node::default()).in_context(Context::Popups);
            window.origin = (anchor.x, anchor.y);
            self.popup = Some(window);
            self.rebuild_popup(texts);
            if let Some(p) = self.popup.as_mut() {
                let lift = p.root.find("search_wrapper_expanded").map_or(0, |n| n.rect.y);
                p.origin.1 -= lift;
            }
        }
        PickerEvent::Focus(self.text.clone())
    }

    pub fn typed(&mut self, text: &str) -> bool {
        if text == self.text {
            return false;
        }
        self.text = text.to_string();
        self.query_changed = true;
        if self.expanded {
            self.tab = Tab::Search;
            self.hover.clear();
        }
        true
    }

    pub fn enter(&mut self) -> Option<PickerEvent> {
        if let Some(v) = self.by_display_name(&self.text) {
            return Some(self.select(Some(v)));
        }
        if self.text.is_empty() {
            return Some(self.select(None));
        }
        if self.expanded && self.tab == Tab::Search {
            let nodes = self.tab_nodes(Tab::Search);
            return match nodes.children.first() {
                Some(first) if self.selectable(first) => Some(self.select(first.variable.clone())),
                Some(_) => None,
                None => Some(self.select(None)),
            };
        }
        None
    }

    pub fn escape(&mut self) {
        self.collapse();
    }

    pub fn deactivate(&mut self) -> Option<PickerEvent> {
        if !self.expanded {
            return None;
        }
        let mut out = None;
        if self.query_changed {
            let v = self.by_display_name(&self.text).or_else(|| self.selected.clone());
            out = Some(self.select(v));
            self.query_changed = false;
        }
        self.collapse();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::history::MAX_HISTORY;
    use super::*;

    pub(super) fn var(id: &str, name: &str, kind: i32) -> WiredVariable {
        WiredVariable { id: id.into(), name: name.into(), variable_type: kind, can_create_and_delete: true, ..Default::default() }
    }

    const TEMPLATE: &str = r#"<layout><window><container x="0" y="0" width="200" height="400" params="0" style="0" name="picker"><children>
        <container x="0" y="0" width="200" height="400" params="0" style="0" name="expanded_view_wrapper"><children>
        <container x="0" y="0" width="200" height="340" params="0" style="0" name="expanded_view"><children>
            <region x="0" y="0" width="20" height="20" params="0" style="0" name="button_template"/>
            <container x="0" y="0" width="200" height="306" params="0" style="0" name="variable_overview_template"><children>
                <container x="0" y="3" width="200" height="300" params="0" style="0" name="nodes_list"><children>
                    <itemlist_vertical x="0" y="0" width="191" height="300" params="0" style="0" name="rows" tags="_ITEMLIST"/>
                </children></container></children></container>
            <region x="0" y="0" width="200" height="20" params="1" style="0" name="node_template"/>
            <itemlist_vertical x="0" y="0" width="200" height="340" params="0" style="0" name="main_cont"><children>
                <container x="0" y="0" width="200" height="40" params="0" style="0" name="search"/>
                <container x="0" y="40" width="200" height="300" params="0" style="0" name="content_box"/>
            </children></itemlist_vertical>
        </children></container></children></container></children></container></window></layout>"#;

    #[test]
    fn submenus_follow_the_hovered_rows_below_a_header() {
        let all = [var("1", "teams.red.score", 0), var("2", "teams.green.score", 0)];
        let template = ui::layout::Layout::parse(TEMPLATE, |_| None).unwrap().root;
        let mut picker = VariablePicker::new(&template, 200);
        picker.init(&all, PickFilter::default(), "", 0);
        picker.set_header(Some(Node { rect: Rect::new(0, 0, 200, 75), ..Node::default() }));
        let texts = |key: &str| key.to_string();
        picker.expand_below(Rect::new(10, 30, 200, 20), &texts);
        let parent = picker.popup.as_ref().unwrap().rect_of("vp_node_0_0").unwrap();
        for (row, child) in [("vp_node_0_0", "vp_list_1"), ("vp_node_1_1", "vp_list_2")] {
            let row = picker.popup.as_ref().unwrap().rect_of(row).unwrap();
            assert!(picker.hover(row.x + 5, row.y + 10));
            picker.rebuild_popup(&texts);
            let submenu = picker.popup.as_ref().unwrap().rect_of(child).unwrap();
            assert_eq!((submenu.x, submenu.y, submenu.w), (row.x + row.w, row.y, row.w));
        }
        let window = picker.popup_window(200).unwrap();
        let teams = window.rect_of("vp_list_1").unwrap();
        let score = window.rect_of("vp_list_2").unwrap();
        assert_eq!(teams.y + teams.h, 200);
        assert_eq!(score.y + score.h, 200);
        assert_eq!(window.rect_of("vp_node_0_0").unwrap(), parent);
        let window = picker.popup_window(500).unwrap();
        assert_eq!(window.rect_of("vp_list_1").unwrap().y, window.rect_of("vp_node_0_0").unwrap().y);
        assert_eq!(window.rect_of("vp_list_2").unwrap().y, window.rect_of("vp_node_1_1").unwrap().y);
    }

    #[test]
    fn the_list_stays_where_the_wheel_left_it_while_the_pointer_goes_over_it() {
        let all: Vec<WiredVariable> = (0..40).map(|i| var(&i.to_string(), &format!("name{i:02}"), 0)).collect();
        let template = ui::layout::Layout::parse(TEMPLATE, |_| None).unwrap().root;
        let mut picker = VariablePicker::new(&template, 200);
        picker.init(&all, PickFilter::default(), "", 0);
        let texts = |key: &str| key.to_string();
        picker.expand_below(Rect::new(0, 0, 200, 0), &texts);
        let scroll = |picker: &VariablePicker| picker.popup.as_ref().unwrap().root.find("rows").unwrap().scroll;
        assert!(picker.popup.as_mut().unwrap().scroll_at(50, 100, 63));
        assert!(picker.hover(50, 100));
        picker.rebuild_popup(&texts);
        assert_eq!((scroll(&picker), picker.hover.as_slice()), (63, &[6][..]), "the row is the one that is seen there");
        assert!(picker.typed("name"));
        picker.rebuild_popup(&texts);
        assert_eq!(scroll(&picker), 0, "it is another list");
    }

    #[test]
    fn typing_a_known_name_selects_it_and_history_keeps_twenty() {
        let all = vec![var("1", "points", 0), var("2", "@x", 1)];
        let mut p = VariablePicker::new(&Node::default(), 158);
        p.init(&all, PickFilter::default(), "", 0);
        assert!(p.typed("POINTS"));
        assert_eq!(p.selected().map(|v| v.id), Some("1".to_string()));
        let mut h = History::default();
        for i in 0..25 {
            h.add(5, &var(&i.to_string(), "v", 0));
        }
        assert_eq!(h.get(5, 0).len(), MAX_HISTORY);
        assert_eq!(h.get(5, 0)[0], "24");
    }
}
