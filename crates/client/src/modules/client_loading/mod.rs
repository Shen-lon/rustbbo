mod motion;
pub mod skeleton;

use framework::{Manifest, Module, ModuleDef};
use render::{DrawList, Quad, TexRect};

use self::motion::Motion;
use crate::engine::assets::Decoded;
use crate::engine::text::{FontFace, Style};
use crate::host::{Client, Ctx, Event, Frame};
use crate::windows::shapes;

const LOGO: &[u8] = include_bytes!("../../../branding/logo.png");
const LOGO_KEY: &str = "loading_logo";
const LOGO_SIZE: f32 = 256.0;
const FRAME_SIZE: u16 = 128;
const FRAME_COLUMNS: u16 = 15;
const FRAME_COUNT: u32 = 160;
const FRAMES_PER_SECOND: f32 = 50.0;
const BACKGROUND_TOP: u32 = 0x131E29;
const BACKGROUND_BOTTOM: u32 = 0x0A1017;
const TEXT_STYLE: Style = Style::new(FontFace::UbuntuBold, 18, 0xE6EDF3);
const PERCENT_STYLE: Style = Style::new(FontFace::UbuntuBold, 13, 0x7D8B99);
const BAR_WIDTH: f32 = 360.0;
const BAR_HEIGHT: f32 = 12.0;
const BAR_RADIUS: u16 = 3;
const TRACK: u32 = 0x24313D;
const FILL: u32 = 0x3FA9F5;
const GLOSS: u32 = 0xA6DCFF;
const GLOSS_ALPHA: u8 = 110;
const SHINE: u32 = 0xFFFFFF;
const SHINE_ALPHA: f32 = 90.0;
const SHINE_SLICES: usize = 36;
const SHINE_SLICE: f32 = 2.0;
const LOGO_GAP: f32 = 48.0;
const TEXT_GAP: f32 = 16.0;
const PERCENT_GAP: f32 = 12.0;

#[derive(Default)]
pub struct LoadingScreen {
    motion: Motion,
    bands: Vec<(f32, f32, u32)>,
    height: u32,
}

impl ModuleDef<Client> for LoadingScreen {
    const MANIFEST: Manifest = Manifest::new("client_loading").describe("Loading screen until the hotel is ready").autoload(1).layer(250);
}

fn logo_frame(sheet: TexRect, elapsed: f32) -> Option<TexRect> {
    let frame = ((elapsed * FRAMES_PER_SECOND) as u32 % FRAME_COUNT) as u16;
    sheet.sub(frame % FRAME_COLUMNS * FRAME_SIZE, frame / FRAME_COLUMNS * FRAME_SIZE, FRAME_SIZE, FRAME_SIZE)
}

fn shine(out: &mut DrawList, white: TexRect, (x, y, fill): (f32, f32, f32), phase: f32, alpha: f32) {
    let sweep = SHINE_SLICE * SHINE_SLICES as f32;
    let start = x - sweep + (fill + sweep) * phase;
    for slice in 0..SHINE_SLICES {
        let left = (start + slice as f32 * SHINE_SLICE).max(x);
        let right = (start + (slice + 1) as f32 * SHINE_SLICE).min(x + fill);
        let middle = (slice as f32 + 0.5) / SHINE_SLICES as f32;
        let strength = 1.0 - (middle * 2.0 - 1.0).abs();
        let a = (SHINE_ALPHA * strength * alpha).round() as u8;
        shapes::rect(out, white, (left, y + 1.0, right - left, BAR_HEIGHT - 2.0), SHINE, a);
    }
}

fn bar(out: &mut DrawList, white: TexRect, (x, y): (f32, f32), progress: f32, phase: f32, alpha: f32) {
    let a = |v: u8| (f32::from(v) * alpha).round() as u8;
    shapes::rounded(out, white, (x, y, BAR_WIDTH, BAR_HEIGHT), BAR_RADIUS, TRACK, a(255));
    let fill = (BAR_WIDTH * progress).round();
    if fill < 1.0 {
        return;
    }
    shapes::rounded(out, white, (x, y, fill, BAR_HEIGHT), BAR_RADIUS, FILL, a(255));
    let r = f32::from(BAR_RADIUS);
    shapes::rect(out, white, (x + r, y + 1.0, fill - r * 2.0, 1.0), GLOSS, a(GLOSS_ALPHA));
    shine(out, white, (x, y, fill), phase, alpha);
}

impl Module<Client> for LoadingScreen {
    fn update(&mut self, ctx: &mut Ctx, dt: f32) {
        let loading = &ctx.state.loading;
        let was_active = self.motion.active();
        self.motion.advance(loading.visible, loading.progress(), dt);
        if self.motion.active() && !was_active {
            match assets::image::decode_png_premultiplied(LOGO) {
                Ok(image) => ctx.state.assets.adopt(LOGO_KEY, Decoded::Image(image)),
                Err(e) => log::warn!("loading logo: {e}"),
            }
        } else if !self.motion.active() && was_active {
            ctx.state.assets.release(LOGO_KEY);
        }
    }

    fn event(&mut self, ctx: &mut Ctx, event: &Event) {
        match event {
            Event::HotelViewReady | Event::RoomEntered { .. } | Event::Disconnected { .. } | Event::ServerDisconnect { .. } => {
                ctx.state.loading.finish();
            }
            _ => {}
        }
    }

    fn draw(&mut self, ctx: &mut Ctx, frame: &mut Frame) {
        let alpha = self.motion.alpha();
        if alpha <= 0.0 {
            return;
        }
        let state = &mut *ctx.state;
        let (w, h) = (state.screen.width as f32, state.screen.height as f32);
        if self.height != state.screen.height {
            self.height = state.screen.height;
            self.bands = shapes::bands(self.height, BACKGROUND_TOP, BACKGROUND_BOTTOM);
        }
        let white = state.screen.white;
        let out = &mut frame.overlay;
        let a = |v: u8| (f32::from(v) * alpha).round() as u8;
        for &(y, band, colour) in &self.bands {
            shapes::rect(out, white, (0.0, y, w, band), colour, a(255));
        }
        let alpha = self.motion.content_alpha();
        let a = |v: u8| (f32::from(v) * alpha).round() as u8;
        let logo = state.assets.peek_image(LOGO_KEY).and_then(|sheet| logo_frame(sheet, self.motion.elapsed()));
        let text_style = Style { alpha: a(255), ..TEXT_STYLE };
        let percent_style = Style { alpha: a(255), ..PERCENT_STYLE };
        let text = &state.loading.text;
        let percent = format!("{}%", (self.motion.shown() * 100.0).round() as i32);
        let (text_w, text_h) = (state.text.width(text_style, text), state.text.line_height(text_style));
        let (percent_w, percent_h) = (state.text.width(percent_style, &percent), state.text.line_height(percent_style));
        let total = LOGO_SIZE + LOGO_GAP + text_h + TEXT_GAP + BAR_HEIGHT + PERCENT_GAP + percent_h;
        let mut y = ((h - total) / 2.0).round() + self.motion.rise();
        if let Some(tex) = logo {
            let x = ((w - LOGO_SIZE) / 2.0).floor();
            out.push(Quad::sprite(tex, x, y, false).scaled(LOGO_SIZE, LOGO_SIZE).tint(0xFFFFFF, a(255)));
        }
        y += LOGO_SIZE + LOGO_GAP;
        state.text.draw(out, text_style, ((w - text_w) / 2.0).floor(), y, text);
        y += text_h + TEXT_GAP;
        bar(out, white, (((w - BAR_WIDTH) / 2.0).floor(), y), self.motion.shown(), self.motion.shine(), alpha);
        y += BAR_HEIGHT + PERCENT_GAP;
        state.text.draw(out, percent_style, ((w - percent_w) / 2.0).floor(), y, &percent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_plays_every_frame_and_loops_before_the_empty_cells() {
        let image = assets::image::decode_png(LOGO).unwrap();
        let sheet = TexRect { w: image.width as u16, h: image.height as u16, ..TexRect::default() };
        let first = logo_frame(sheet, 0.0).unwrap();
        assert_eq!((first.x, first.y, first.w, first.h), (0, 0, 128, 128));
        for i in 0..160 {
            let frame = logo_frame(sheet, (i as f32 + 0.5) * 0.02).unwrap();
            assert_eq!((frame.x, frame.y), (i % 15 * 128, i / 15 * 128));
        }
        assert_eq!(logo_frame(sheet, 3.2), Some(first));
    }
}
