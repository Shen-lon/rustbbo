use ui::layout::Node;
use ui::skin::Rect;
use ui::window::Window;

use super::pet;
use super::pet_menu::PetMenu;
use super::{AvatarMenu, Kind};
use crate::engine::Engine;
use crate::engine::pick::Target;
use crate::host::{Ctx, Event, Me, Settings, ToolbarIcon};
use crate::modules::game_avatar::tests::standing_unit;
use framework::Module;
use proto::messages::UnitKind;

#[test]
fn the_menu_of_a_user_closes_when_the_room_is_left() {
    for event in [Event::RoomLeft, Event::RoomEntered { room_id: 4 }] {
        let mut engine = Engine::new(Settings::default(), |_| {});
        engine.state.selected = Some(Target::Unit(7));
        let mut menu = AvatarMenu { window: Some(Window::new(Node::default())), unit: Some(7), hovered: Some(7), ..AvatarMenu::default() };
        menu.event(&mut Ctx { state: &mut engine.state, bus: &mut engine.modules.bus, module: "game_avatar_menu" }, &event);
        assert!(menu.window.is_none() && menu.unit.is_none() && menu.hovered.is_none());
        assert_eq!(engine.state.selected, None);
    }
}

#[test]
fn a_second_click_on_a_user_closes_the_menu_and_keeps_the_user_selected() {
    for (kind, is_closed) in [(Kind::Own, true), (Kind::User, true), (Kind::RentableBot, false), (Kind::Pet, false)] {
        let mut engine = Engine::new(Settings::default(), |_| {});
        engine.state.selected = Some(Target::Unit(7));
        let mut menu = AvatarMenu { window: Some(Window::new(Node::default())), unit: Some(7), kind, ..AvatarMenu::default() };
        let mut ctx = Ctx { state: &mut engine.state, bus: &mut engine.modules.bus, module: "game_avatar_menu" };
        menu.event(&mut ctx, &Event::Selected(Some(Target::Unit(8))));
        assert!(menu.window.is_some(), "another one was clicked: {kind:?}");
        menu.event(&mut ctx, &Event::Selected(Some(Target::Unit(7))));
        assert_eq!((menu.window.is_none(), menu.unit.is_none()), (is_closed, is_closed), "{kind:?}");
        assert_eq!(ctx.state.selected, Some(Target::Unit(7)));
    }
}

#[test]
fn menu_actions_leave_the_unit_selected_until_the_room_is_clicked() {
    for (kind, item) in [
        (Kind::User, "whisper"),
        (Kind::User, "profile_link"),
        (Kind::User, "addition_0"),
        (Kind::Own, "wave"),
        (Kind::Own, "profile_link"),
        (Kind::RentableBot, "dance"),
        (Kind::OwnPet, "train"),
        (Kind::Pet, "respect"),
        (Kind::OwnPet, "profile_link"),
        (Kind::Pet, "profile_link"),
    ] {
        let mut engine = Engine::new(Settings::default(), |_| {});
        let mut unit = standing_unit();
        let index = unit.info.index;
        let is_pet = matches!(kind, Kind::Pet | Kind::OwnPet);
        unit.info.kind = match kind {
            Kind::RentableBot => UnitKind::RentableBot,
            Kind::Pet | Kind::OwnPet => UnitKind::Pet,
            _ => UnitKind::User,
        };
        engine.state.units.map.insert(index, unit);
        let selected = Some(Target::Unit(index));
        engine.state.selected = selected;
        let rect = Rect::new(0, 0, 20, 20);
        let button = Node { kind: "button".into(), name: "button".into(), rect, ..Node::default() };
        let row = Node { name: item.into(), rect, children: vec![button], ..Node::default() };
        let mut menu = AvatarMenu {
            window: Some(Window::new(row)),
            unit: Some(index),
            kind,
            pet: is_pet.then(|| PetMenu { info: Default::default(), pet_type: pet::DOG, mode: pet::Mode::Normal, respect_left: 1 }),
            ..AvatarMenu::default()
        };
        let mut ctx = Ctx { state: &mut engine.state, bus: &mut engine.modules.bus, module: "game_avatar_menu" };
        menu.click(&mut ctx, 10, 10);
        assert_eq!(ctx.state.selected, selected, "{kind:?} {item}");
        assert_eq!(menu.window.is_some(), is_pet && item == "profile_link", "{kind:?} {item}");
    }
}

#[test]
fn the_face_of_the_toolbar_closes_the_own_menu_and_the_other_icons_leave_it() {
    let mut engine = Engine::new(Settings::default(), |_| {});
    let mut me = standing_unit();
    me.info.kind = UnitKind::User;
    engine.state.me = Some(Me { id: me.info.web_id, ..Me::default() });
    engine.state.units.map.insert(7, me);
    let mut menu = AvatarMenu { window: Some(Window::new(Node::default())), unit: Some(7), kind: Kind::Own, ..AvatarMenu::default() };
    let mut ctx = Ctx { state: &mut engine.state, bus: &mut engine.modules.bus, module: "game_avatar_menu" };
    menu.event(&mut ctx, &Event::Toolbar(ToolbarIcon::Navigator));
    assert!(menu.window.is_some());
    menu.event(&mut ctx, &Event::Toolbar(ToolbarIcon::MeMenu));
    assert!(menu.window.is_none());
}
