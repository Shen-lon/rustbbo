//! Headless GPU-complete frames in the quiet demo room. See tools/ghost-bench.
#![forbid(unsafe_code)]
use std::path::PathBuf;
use std::time::{Duration, Instant};

use client::engine::Engine;
use client::engine::options::RoomLighting;
use client::host::{Event, Settings};
use client::modules;
use client::scene::dressing::Place;
use render::{Hardware, Redraw, Renderer};

const SIZE: (u32, u32) = (1920, 1080);
const PERIOD: Duration = Duration::from_millis(200);
const STEP: f32 = 1.0 / 60.0;

struct Stage {
    engine: Engine,
    renderer: Renderer,
    view: wgpu::TextureView,
}

struct Sample {
    client: f64,
    ready: f64,
    total: f64,
    quads: usize,
    draws: usize,
}

impl Stage {
    fn new(plugins: PathBuf) -> Self {
        let settings = Settings {
            client_assets: client::content::DEFAULT_CLIENT_ASSETS.into(),
            cache_dir: std::env::var_os("OC_CACHE").map(PathBuf::from).or_else(|| Some("cache".into())),
            demo: true,
            variables: vec!["demo.quiet=true".into()],
            plugins_dir: Some(plugins),
            writes_plugins: true,
            ..Default::default()
        };
        let mut renderer = render::headless_on(wgpu::Backends::VULKAN, Some(Hardware::Card)).expect("hardware GPU and Vulkan required");
        renderer.redraw_only(Redraw::Everything);
        let texture = renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ghost-bench"),
            size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: renderer.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let mut engine = Engine::new(settings, modules::register);
        engine.disable_ghost_cache = std::env::var_os("GHOST_RAW").is_some();
        engine.forget_options();
        // Benchmark the room after the one-time lighting setup dialog has closed.
        // forget_options above keeps this setting local to the test process.
        engine.state.options.lights_told = true;
        engine.start();
        engine.state.options.display.lighting = match std::env::var("GHOST_LIGHTING").as_deref() {
            Ok("off") => Some(RoomLighting::Off),
            Ok("soft") => Some(RoomLighting::Soft),
            Ok("night") => Some(RoomLighting::Night),
            Err(_) => None,
            _ => panic!("GHOST_LIGHTING must be off, soft or night"),
        };
        Self { engine, renderer, view }
    }

    fn frame(&mut self, command: Option<String>) -> Sample {
        let begin = Instant::now();
        if let Some(line) = command {
            self.engine.emit(Event::Text { line, shift: false });
        }
        self.engine.frame(&mut self.renderer, SIZE, STEP);
        let client = begin.elapsed().as_secs_f64() * 1000.;
        let draw = self.renderer.prepare(SIZE, self.engine.state.screen.zoom, &self.engine.list);
        let ready = begin.elapsed().as_secs_f64() * 1000.;
        if draw {
            self.renderer.draw(&self.view);
        }
        self.renderer.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let total = begin.elapsed().as_secs_f64() * 1000.;
        Sample { client, ready, total, quads: self.engine.list.quads.len(), draws: if draw { self.renderer.last_draw_calls() } else { 0 } }
    }

    fn verify(&self, count: usize, dx: i32) {
        let scene = &self.engine.list.scene;
        if let Some(mode) = self.engine.state.options.display.lighting {
            assert_eq!(scene.filter.lighting.is_some(), mode != RoomLighting::Off, "room lighting did not match test mode");
        }
        if scene.filter.lighting.is_some() {
            assert_eq!(scene.casts.len(), scene.quads.len());
            assert_eq!(scene.surfaces.len(), scene.quads.len());
        }
        let ghosts = &self.engine.state.dressing.ghosts;
        assert_eq!(ghosts.len(), count, "host refused or lost ghosts");
        for (i, g) in ghosts.iter().enumerate() {
            let Place::Floor(p) = g.place else { panic!("wall ghost") };
            assert_eq!(p.x, (2 + (i % 10) as i32 + dx) as f64, "ghost {i} did not move");
            assert_eq!(p.y, (2 + i / 10 % 10) as f64);
            assert_eq!(p.z, (i / 100) as f64 * 0.125);
            assert!(g.visual.as_ref().is_some_and(|v| !v.layers().is_empty()), "{} has no sprites", g.look.class);
            assert_eq!(g.dress.opacity, 0.78);
            assert_eq!(g.look.class, ["chair_norja", "table_norja_med", "plant_big_cactus", "bed_polyfon"][i % 4]);
            assert_eq!(g.dress.outline, Some(0x49e2f3));
        }
    }

    fn settle(&mut self, count: usize) {
        for _ in 0..count {
            self.frame(None);
        }
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,render::headless=info")).init();
    let mut args = std::env::args().skip(1);
    let mut stage = Stage::new(args.next().expect("path to dedicated benchmark plugins").into());
    let cycles: usize = args.next().expect("motion samples").parse().unwrap();
    let wait = Instant::now();
    while !stage.engine.state.room.as_ref().is_some_and(|r| r.is_ready()) {
        assert!(wait.elapsed() < Duration::from_secs(90), "demo failed to load");
        stage.frame(None);
        std::thread::sleep(Duration::from_millis(8));
    }
    stage.settle(160);
    println!("ghosts,mode,sample,client_ms,prepared_ms,total_ms,quads,draw_calls");
    for raw in args {
        let count: usize = raw.parse().unwrap();
        assert!((1..=10_000).contains(&count));
        let loaded = stage.frame(Some(format!(":ghostbench load {count}")));
        assert_eq!(stage.engine.state.dressing.ghosts.len(), count);
        let mut settling = 0.0_f64;
        for _ in 0..80 {
            let frame = stage.frame(None);
            settling = settling.max(frame.total);
        }
        eprintln!("load {count}: {:.3} ms, slowest settling frame {settling:.3} ms", loaded.total);
        stage.verify(count, 0);
        let report = |mode: &str, i: usize, s: Sample| {
            println!("{count},{mode},{i},{:.6},{:.6},{:.6},{},{}", s.client, s.ready, s.total, s.quads, s.draws);
        };
        for i in 0..cycles * 4 {
            let s = stage.frame(None);
            stage.verify(count, 0);
            report("still", i, s);
        }
        // Identical frames normally avoid GPU submission. Measure the same
        // stationary selection with a full scene redraw separately.
        for i in 0..cycles + 2 {
            stage.renderer.invalidate();
            let s = stage.frame(None);
            stage.verify(count, 0);
            assert!(s.draws > 0);
            if i >= 2 {
                report("redraw", i - 2, s);
            }
        }
        for i in 0..cycles + 2 {
            let at = Instant::now();
            let dx = 1 - (i % 2) as i32;
            let s = stage.frame(Some(format!(":ghostbench shift {dx}")));
            stage.verify(count, dx);
            assert!(s.draws > 0);
            if i >= 2 {
                report("move", i - 2, s);
            }
            // Model a preview nudge every 12 frames. Exclude pacing and
            // unchanged frames from the reported cost of a movement frame.
            stage.settle(11);
            std::thread::sleep(PERIOD.saturating_sub(at.elapsed()));
        }
        if std::env::var_os("GHOST_STRESS").is_some() {
            stage.frame(Some(":ghostbench shift 0".into()));
            stage.verify(count, 0);
            for i in 0..120 {
                let dx = [1, 2, 3, 4, 3, 2, 1, 0, -1, -2, -1, 0][i % 12];
                let s = stage.frame(Some(format!(":ghostbench shift {dx}")));
                stage.verify(count, dx);
                assert!(s.draws > 0);
                report("drag", i, s);
            }
            stage.frame(Some(":ghostbench shift 0".into()));
            stage.verify(count, 0);
        }
        eprintln!("verified {count} ghosts");
    }
    stage.engine.shutdown();
}
