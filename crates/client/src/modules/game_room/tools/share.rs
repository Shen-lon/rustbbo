use assets::gamedata::{Gamedata, Variables};
use ui::layout::Node;
use ui::window::{Caret, Window};

use crate::content::localization::fill;
use crate::host::{Ctx, Focus};
use crate::windows::path::has;

const EMBED_SRC: &str = "navigator.embed.src";
pub(super) const EMBED_DIRECT: &str = "embed_src_direct_txt";
const DIRECT_TEMPLATE: &str = "${url.prefix}/room/%roomId%";
const URL_PREFIX: &str = "url.prefix";
const USER_HASH: &str = "user.hash";
const PRIVATE: &str = "private";
const AMAZON_THUMBNAILS: &str = "new.navigator.official.room.thumbnails.in.amazon";
const THUMBNAIL_BASE: &str = "navigator.thumbnail.url_base";
const IMAGE_LIBRARY: &str = "image.library.url";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnteredRoom {
    pub flat_id: i32,
    pub official_pic: Option<String>,
}

pub fn embed_data(texts: &Variables, variables: &Variables, room: Option<&EnteredRoom>, key: &str, template: &str) -> String {
    let (room_type, room_id) = room.map_or((String::new(), String::new()), |r| (PRIVATE.to_string(), r.flat_id.to_string()));
    let variable = |name: &str| variables.get(name).unwrap_or_default();
    match texts.get(key) {
        Some(text) => {
            let text = fill(&variables.expand(&text), "roomType", &room_type);
            let text = fill(&text, "embedCode", &variable(USER_HASH));
            fill(&text, "roomId", &room_id)
        }
        None if !template.is_empty() => template.replacen("${url.prefix}", &variable(URL_PREFIX), 1).replacen("%roomId%", &room_id, 1),
        None => template.to_string(),
    }
}

pub fn thumbnail_url(variables: &Variables, room: &EnteredRoom) -> String {
    let variable = |name: &str| variables.get(name).unwrap_or_default();
    match &room.official_pic {
        Some(_) if variable(AMAZON_THUMBNAILS) == "true" => format!("{}{}.png", variable(THUMBNAIL_BASE), room.flat_id),
        Some(pic) => format!("{}{pic}", variable(IMAGE_LIBRARY)),
        None => format!("{}{}.png", variable(THUMBNAIL_BASE), room.flat_id),
    }
}

pub struct ShareWindow {
    pub window: Window,
}

impl ShareWindow {
    pub fn new(template: &Node, gamedata: &Gamedata, room: Option<&EnteredRoom>, screen: (i32, i32)) -> Self {
        let mut window = Window::new(template.clone());
        let (texts, variables) = (&gamedata.texts, &gamedata.variables);
        window.caption("embed_src_txt", embed_data(texts, variables, room, EMBED_SRC, ""));
        window.caption(EMBED_DIRECT, embed_data(texts, variables, room, EMBED_DIRECT, DIRECT_TEMPLATE));
        if let (Some(room), Some(image)) = (room, window.node_mut("thumbnail_image")) {
            image.set_image(thumbnail_url(variables, room));
        }
        window.arrange();
        window.center(screen);
        Self { window }
    }

    pub fn press(&self, ctx: &mut Ctx, x: i32, y: i32) {
        if self.window.accepts(&ctx.state.ui, x, y)
            && self.window.hit(x, y).is_some_and(|path| has(&path, EMBED_DIRECT))
            && !ctx.state.focus.as_ref().is_some_and(|focus| focus.is(ctx.module, EMBED_DIRECT))
            && let Some(input) = self.window.root.find(EMBED_DIRECT)
        {
            ctx.state.focus = Some(Focus::new(ctx.module, EMBED_DIRECT, input.caption.clone()));
        }
    }

    pub fn sync(&mut self, focus: Option<&Focus>) {
        if let Some(focus) = focus {
            self.window.write(&[EMBED_DIRECT], &focus.text, Caret::Shown);
        } else {
            self.window.amend(&[EMBED_DIRECT], |input| input.set_caret(Caret::Hidden));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::RoomTools;
    use super::*;
    use crate::engine::Engine;
    use crate::host::Event;
    use crate::modules::game_room::RoomView;
    use framework::{Module, ModuleDef};
    use ui::edit::Key;

    #[test]
    fn only_the_boxed_room_link_can_be_copied_and_temporarily_edited() {
        let mut engine = Engine::new(Default::default(), |_| {});
        let mut ctx = Ctx { state: &mut engine.state, bus: &mut engine.modules.bus, module: RoomTools::MANIFEST.name };
        ctx.state.room = Some(RoomView::new(42, "model_a".into()));
        let template = crate::views::fixture(include_str!("views/share_room.html"));
        let data = Gamedata {
            variables: Variables::parse("url.prefix=https://example.test"),
            texts: Variables::parse("navigator.embed.src=upper link"),
            furnidata: Default::default(),
            resources: Default::default(),
            pets: Default::default(),
        };
        let room = EnteredRoom { flat_id: 42, official_pic: None };
        let open = || ShareWindow::new(&template, &data, Some(&room), (1100, 720));
        let share = open();
        let press = |name| {
            let rect = share.window.rect_of(name).unwrap();
            Event::Press { x: (rect.x + 5) as f32, y: (rect.y + 8) as f32 }
        };
        let (upper, direct) = (press("embed_src_txt"), press(EMBED_DIRECT));
        let mut tools = RoomTools { share: Some(share), ..Default::default() };
        tools.event(&mut ctx, &upper);
        assert!(ctx.state.focus.is_none());
        tools.event(&mut ctx, &direct);
        assert!(ctx.state.focus.as_ref().unwrap().selection.is_empty());
        ctx.state.edit(Key::SelectAll, Default::default());
        tools.event(&mut ctx, &direct);
        assert_eq!(ctx.state.edit(Key::Copy, Default::default()).clipboard.as_deref(), Some("https://example.test/room/42"));
        assert!(ctx.state.type_text("temporary"));
        assert!(ctx.state.input.is_empty());
        let share = tools.share.as_mut().unwrap();
        share.sync(ctx.state.focus.as_ref());
        ctx.state.focus = None;
        share.sync(None);
        assert_eq!(share.window.root.find("embed_src_txt").unwrap().caption, "upper link");
        tools.event(&mut ctx, &direct);
        assert_eq!(ctx.state.focus.as_ref().unwrap().text, "temporary");
        tools.event(&mut ctx, &Event::RoomLeft);
        assert!(ctx.state.focus.is_none() && tools.share.is_none());
        tools.share = Some(open());
        tools.event(&mut ctx, &direct);
        assert_eq!(ctx.state.focus.as_ref().unwrap().text, "https://example.test/room/42");
    }

    #[test]
    fn embed_data_fills_the_localization_or_the_template() {
        let room = EnteredRoom { flat_id: 42, official_pic: None };
        let texts = Variables::parse("navigator.embed.src=<a href=\"${url.prefix}/%roomType%/%roomId%?%embedCode%\">");
        let variables = Variables::parse("url.prefix=https://example.test\nuser.hash=abc");
        assert_eq!(embed_data(&texts, &variables, Some(&room), EMBED_SRC, ""), "<a href=\"https://example.test/private/42?abc\">");
        assert_eq!(embed_data(&texts, &variables, Some(&room), EMBED_DIRECT, DIRECT_TEMPLATE), "https://example.test/room/42");
        assert_eq!(embed_data(&texts, &variables, None, EMBED_DIRECT, DIRECT_TEMPLATE), "https://example.test/room/");
        assert_eq!(embed_data(&Variables::default(), &variables, Some(&room), EMBED_SRC, ""), "");
    }

    #[test]
    fn thumbnails_follow_the_official_picture_rules() {
        let v = Variables::parse("navigator.thumbnail.url_base=https://thumbs.test/\nimage.library.url=https://images.test/");
        let private = EnteredRoom { flat_id: 5, official_pic: None };
        let official = EnteredRoom { flat_id: 6, official_pic: Some("officialrooms/pic.png".into()) };
        assert_eq!(thumbnail_url(&v, &private), "https://thumbs.test/5.png");
        assert_eq!(thumbnail_url(&v, &official), "https://images.test/officialrooms/pic.png");
        let amazon =
            Variables::parse("navigator.thumbnail.url_base=https://thumbs.test/\nnew.navigator.official.room.thumbnails.in.amazon=true");
        assert_eq!(thumbnail_url(&amazon, &official), "https://thumbs.test/6.png");
    }
}
