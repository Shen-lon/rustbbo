use super::Window;
use crate::layout::Node;
use crate::property::{ALWAYS_SHOW_SELECTION, CARET, Caret};

impl Node {
    pub fn write_caption(&mut self, text: &str) {
        if self.caption != text {
            text.clone_into(&mut self.caption);
            self.clamp_highlight();
        }
    }

    pub(crate) fn clamp_highlight(&mut self) {
        if let Some(range) = self.highlight.as_mut() {
            range.selection = range.selection.clamp(self.caption.chars().count());
            if range.selection.is_empty() {
                self.highlight = None;
            }
        }
    }

    pub(super) fn take_highlights(&mut self, previous: &mut Node) {
        if self.name != previous.name || self.kind != previous.kind {
            return;
        }
        if previous.highlight.is_some() && self.caption == previous.caption && self.var(ALWAYS_SHOW_SELECTION) == Some("true") {
            self.highlight = previous.highlight.take();
        }
        for (child, old) in self.children.iter_mut().zip(&mut previous.children) {
            child.take_highlights(old);
        }
    }
}

impl Window {
    pub fn write(&mut self, path: &[&str], text: &str, caret: Caret) {
        let shown = |input: &Node| input.caption == text && input.var(CARET) == Some(caret.value());
        if self.root.node_at(path).is_none_or(shown) {
            return;
        }
        if let Some(input) = self.root.node_at_mut(path) {
            input.write_caption(text);
            input.set_caret(caret);
        }
    }

    pub fn set_var(&mut self, path: &[&str], key: &str, value: &str) {
        if self.root.node_at(path).is_none_or(|node| node.var(key) == Some(value)) {
            return;
        }
        if let Some(node) = self.root.node_at_mut(path) {
            node.write_var(key, value);
        }
    }

    pub fn set_loading(&mut self, name: &str, loading: bool) {
        if self.root.find(name).is_some_and(|node| node.is_loading() != loading)
            && let Some(node) = self.root.find_mut(name)
        {
            node.set_loading(loading);
        }
    }

    pub fn show_at(&mut self, path: &[&str], visible: bool) {
        if self.root.node_at(path).is_some_and(|node| node.visible != visible)
            && let Some(node) = self.root.node_at_mut(path)
        {
            node.visible = visible;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refreshing_the_same_form_keeps_only_matching_fields_highlighted() {
        use crate::edit::{FieldLayout, Selection};

        let mut input = Node { kind: "input".into(), name: "field".into(), caption: "Garden".into(), ..Node::default() };
        input.write_var(ALWAYS_SHOW_SELECTION, "true");
        let form = Node { children: vec![input.clone(), input], ..Node::default() };
        let mut window = Window::new(form.clone());
        window.root.children[1].set_caret(Caret::Shown);
        window.root.remember_selection(Selection::range(0, 6), &FieldLayout::default());
        let window = Window::rebuilt(Some(window), form.clone());
        assert!(window.root.children[0].highlight.is_none());
        assert_eq!(window.root.children[1].highlight.as_ref().unwrap().selection, Selection::range(0, 6));
        let mut changed = form.clone();
        changed.children[1].caption = "Island".into();
        let window = Window::rebuilt(Some(window), changed);
        assert!(window.root.children[1].highlight.is_none());
        assert!(Window::rebuilt(None, form).root.children[1].highlight.is_none());
    }

    #[test]
    fn writing_the_same_text_leaves_the_window_untouched() {
        let field = Node { name: "field".into(), kind: "text".into(), ..Node::default() };
        let mut window = Window::new(Node { children: vec![field], ..Node::default() });
        window.write(&["field"], "chair", Caret::Shown);
        let print = window.root.print();
        assert!(print.caret);
        window.write(&["field"], "chair", Caret::Shown);
        assert_eq!(window.root.print(), print);
        window.write(&["field"], "chair", Caret::Hidden);
        assert!(!window.root.print().caret);
        assert_eq!(window.root.find("field").map(|field| field.caption.as_str()), Some("chair"));
    }
}
