mod status;

use framework::{Manifest, Module, ModuleDef};
use ui::edit::Selection;

pub(super) use self::status::Draft;
use self::status::{PasteGuard, Status, TypingStatus};
use super::outgoing::{draft, revise_whisper};
use crate::host::{Client, Ctx, Event};
use crate::modules::game_snowwar::SnowWarEvent;

#[derive(Default)]
pub struct ChatTyping {
    status: TypingStatus,
    paste: PasteGuard,
    last: String,
    resync: bool,
    room_draft: Option<(String, Selection)>,
}

impl ModuleDef<Client> for ChatTyping {
    const MANIFEST: Manifest =
        Manifest::new("game_chat_typing").describe("Typing status sent while writing in the room chat input").autoload(48);
}

impl ChatTyping {
    fn send(ctx: &mut Ctx, status: Option<Status>) {
        if ctx.state.room.is_none() || ctx.state.snow_war.is_in_arena() || ctx.state.chat_block.blocked() {
            return;
        }
        match status {
            Some(Status::Typing) => ctx.send("StartTyping", |_| {}),
            Some(Status::Stopped) => ctx.send("CancelTyping", |_| {}),
            None => {}
        }
    }
}

impl Module<Client> for ChatTyping {
    fn event(&mut self, ctx: &mut Ctx, event: &Event) {
        match event {
            Event::RoomLeft | Event::RoomSessionStarted { .. } => {
                self.status.release();
                self.resync = true;
                let line = std::mem::take(&mut ctx.state.input);
                let selection = std::mem::take(&mut ctx.state.input_selection);
                self.room_draft.get_or_insert((line, selection));
            }
            Event::RoomEntered { .. } => {
                self.status.release();
                self.resync = true;
                if let Some(draft) = self.room_draft.take() {
                    (ctx.state.input, ctx.state.input_selection) = draft;
                }
            }
            Event::Disconnected { .. } | Event::SnowWar(SnowWarEvent::ArenaLeft) => {
                *self = Self::default();
                ctx.state.input.clear();
                ctx.state.input_selection = Default::default();
            }
            Event::Text { line, .. } if !line.is_empty() => {
                let out = self.status.silence();
                Self::send(ctx, out);
                self.resync = true;
            }
            _ => {}
        }
    }

    fn update(&mut self, ctx: &mut Ctx, _dt: f32) {
        let now = ctx.time() * 1000.0;
        if !ctx.state.shows_chat_input() {
            let out = self.status.silence();
            Self::send(ctx, out);
            return;
        }
        if std::mem::take(&mut self.resync) {
            self.last.clone_from(&ctx.state.input);
        } else if ctx.state.input != self.last {
            if !ctx.state.input.is_empty() && !self.paste.accepts(self.last.chars().count(), ctx.state.input.chars().count(), now) {
                ctx.state.input.clear();
                ctx.state.input_selection = Default::default();
            }
            revise_whisper(ctx, &self.last);
            self.last.clone_from(&ctx.state.input);
            let out = self.status.input_changed(draft(ctx, &self.last), now);
            Self::send(ctx, out);
        }
        let out = self.status.tick(now);
        Self::send(ctx, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use crate::modules::game_room::RoomView;

    #[test]
    fn a_room_draft_waits_through_the_hotel_without_sending_or_restarting_typing() {
        let mut engine = Engine::new(Default::default(), |_| {});
        let mut ctx = Ctx { state: &mut engine.state, bus: &mut engine.modules.bus, module: "game_chat_typing" };
        let mut typing = ChatTyping::default();
        for line in ["  café ★  ", ":whisper Alma hi", ":chooser", "   "] {
            ctx.state.input = line.into();
            ctx.state.input_selection = Selection::range(3, 1);
            typing.status.input_changed(Draft::Spoken, 0.0);
            typing.event(&mut ctx, &Event::RoomLeft);
            assert!(ctx.state.input.is_empty());
            assert_eq!(typing.status.tick(1500.0), None);
            typing.event(&mut ctx, &Event::RoomSessionStarted { room_id: 2 });
            ctx.state.room = Some(RoomView::new(2, "model_a".into()));
            typing.event(&mut ctx, &Event::RoomEntered { room_id: 2 });
            typing.update(&mut ctx, 0.0);
            assert_eq!(ctx.state.input, line);
            assert_eq!(ctx.state.input_selection, Selection::range(3, 1));
            assert_eq!(typing.status.tick(3000.0), None);
        }
        ctx.bus.outbox.drain(|name, _| panic!("unexpected {name}"));
    }

    #[test]
    fn only_the_current_unsent_draft_follows_a_room_switch() {
        let mut engine = Engine::new(Default::default(), |_| {});
        let mut ctx = Ctx { state: &mut engine.state, bus: &mut engine.modules.bus, module: "game_chat_typing" };
        let mut typing = ChatTyping::default();
        let start = Event::RoomSessionStarted { room_id: 2 };
        let enter = Event::RoomEntered { room_id: 2 };
        ctx.state.input = "hello".into();
        ctx.state.input_selection = Selection::at(2);
        typing.event(&mut ctx, &start);
        typing.event(&mut ctx, &enter);
        assert_eq!(ctx.state.input_selection, Selection::at(2));
        let line = std::mem::take(&mut ctx.state.input);
        assert_eq!(line, "hello");
        typing.event(&mut ctx, &Event::Text { line, shift: false });
        typing.event(&mut ctx, &start);
        typing.event(&mut ctx, &enter);
        assert!(ctx.state.input.is_empty());
        ctx.state.input = "private".into();
        typing.event(&mut ctx, &Event::RoomLeft);
        typing.event(&mut ctx, &Event::Disconnected { reason: String::new() });
        typing.event(&mut ctx, &enter);
        assert!(ctx.state.input.is_empty());
    }
}
