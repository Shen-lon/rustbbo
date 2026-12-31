use proto::messages::{RoomUnit, UnitKind};
use ui::animation::Fading;

use super::blocked::DisplayName;
use super::{name, tag};
use crate::host::{Frame, State};
use crate::modules::game_avatar::Units;

#[derive(Default)]
pub struct FriendNames {
    tags: Vec<(String, name::NameTag)>,
}

fn player_index(units: &Units, tag: &name::NameTag) -> Option<i32> {
    if units.get(tag.index)?.user_id() == Some(tag.user_id) { Some(tag.index) } else { units.index_of_user(tag.user_id) }
}

impl FriendNames {
    pub fn arrived(&mut self, state: &mut State, units: &[RoomUnit], now_ms: f64) {
        for unit in units {
            if state.social.is_blocked(unit.web_id)
                || !state.friends.values().any(|f| f.name == unit.name)
                || self.tags.iter().any(|(n, _)| *n == unit.name)
            {
                continue;
            }
            let relationship = tag::relationship(state, UnitKind::User, unit.web_id);
            let shown =
                name::Shown { index: unit.index, user_id: unit.web_id, name: DisplayName::plain(&unit.name), kind: UnitKind::User, fading: Fading::Fades, relationship };
            if let Some(shown) = tag::build(state, shown, now_ms) {
                self.tags.push((unit.name.clone(), shown.friend()));
            }
        }
    }

    pub fn left(&mut self, index: i32) {
        if let Some(at) = self.tags.iter().position(|(_, t)| t.index == index) {
            self.tags.remove(at);
        }
    }

    pub fn menu_opened(&mut self, user_id: i32) {
        if let Some(at) = self.tags.iter().position(|(_, t)| t.user_id == user_id) {
            self.tags.remove(at);
        }
    }

    pub fn clear(&mut self) {
        self.tags.clear();
    }

    pub fn draw(&mut self, state: &mut State, frame: &mut Frame, now_ms: f64) {
        self.tags.retain_mut(|(_, t)| match player_index(&state.units, t) {
            Some(index) if !state.dressing.hides_friend_name(index) => tag::paint(index, t, state, frame, now_ms),
            _ => t.blend(now_ms) > 0.0,
        });
    }

    #[cfg(test)]
    fn names(&self) -> Vec<&str> {
        self.tags.iter().map(|(n, _)| n.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::game_avatar::tests::standing_unit;
    use ui::layout::Node;

    fn tag(index: i32, user_id: i32) -> name::NameTag {
        let shown = name::Shown { index, user_id, name: DisplayName::plain(""), kind: UnitKind::User, fading: Fading::Fades, relationship: 0 };
        name::NameTag::new(&Node::default(), shown, 0.0).friend()
    }

    fn names() -> FriendNames {
        FriendNames { tags: vec![("Ana".into(), tag(1, 10)), ("Leo".into(), tag(2, 20))] }
    }

    #[test]
    fn a_friend_tag_follows_the_player_id_even_when_a_bot_claimed_the_name() {
        let mut units = Units::default();
        let mut player = standing_unit();
        let index = player.info.index;
        let candidate = tag(index, player.info.web_id);
        for kind in [UnitKind::Pet, UnitKind::RentableBot, UnitKind::Bot] {
            let mut occupant = standing_unit();
            occupant.info.kind = kind;
            units.insert(index, occupant);
            assert_eq!(player_index(&units, &candidate), None);
        }
        player.info.kind = UnitKind::User;
        player.info.index = index + 1;
        units.insert(index + 1, player);
        assert_eq!(player_index(&units, &candidate), Some(index + 1));
        assert_eq!(player_index(&units, &tag(index + 1, candidate.user_id)), Some(index + 1));
        assert_eq!(player_index(&units, &tag(index, candidate.user_id + 1)), None);
    }

    #[test]
    fn a_friend_leaving_takes_its_name_away() {
        let mut names = names();
        names.left(1);
        assert_eq!(names.names(), ["Leo"]);
    }

    #[test]
    fn opening_a_friends_menu_replaces_its_name() {
        let mut names = names();
        names.menu_opened(20);
        assert_eq!(names.names(), ["Ana"]);
    }
}
