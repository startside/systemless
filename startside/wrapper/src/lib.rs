//! Startside's browser wrapper over Systemless's embedding entry point (`MacintoshSession`): one classic Mac
//! application, no System, no Finder. Load its file, advance by instructions, read the screen as RGBA, pass the mouse
//! and keys, drain the sound (8-bit mono, 22,050 Hz). The page paces it (requestAnimationFrame) and draws it.
//! GPL-3.0-or-later, as Systemless: it runs in a page of its own, framed, spoken to by messages.

use systemless::api::InstructionBudget;
use systemless::systems::macintosh::machine_profile::set_reference_screen;
use systemless::systems::macintosh::runner::VfsFileSnapshot;
use systemless::systems::macintosh::session::{MacintoshInput, MacintoshSession};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

mod macbinary;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console)]
    fn error(message: &str);
}

/// A panic said in the console (the page shows "unreachable" otherwise).
#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| error(&format!("Systemless panicked: {info}"))));
}

#[wasm_bindgen]
pub struct Mac {
    session: MacintoshSession,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    /// The mouse as last given (v, h): where the Mac's cursor is drawn.
    mouse: (i16, i16),
    /// A System file's resource fork, opened beneath an application whose disk has none.
    system: Option<Vec<u8>>,
    /// The samples asked of the last frame: `audio` gives at least as many, silence where nothing played. A stream
    /// with holes (nothing between a game's sounds, a gap between two of its Sound Driver writes) ran the page's
    /// player dry and fooled its measure of the rate (pitch down by up to a tenth after a pause).
    owed: usize,
    /// The last frame's work, for checks: instructions run, the menu grace's, whether a menu or drag was tracked.
    last: (usize, usize, bool),
    /// Files kept from an earlier run, laid on the disk at `load` (None: a file removed since).
    imports: Vec<(String, Option<VfsFileSnapshot>)>,
    /// The disk as the application's file brought it (path: both forks' hashes, type, creator): what `changed_files`
    /// compares with.
    baseline: HashMap<String, (u64, u64, u32, u32)>,
}

#[wasm_bindgen]
impl Mac {
    /// A Macintosh Classic / SE / SE/30: its 512 x 342 screen, 1 bit (black and white), and `ram_mb` of memory. Only the
    /// first machine of a page sets the screen (the core resolves it once): one per page.
    #[wasm_bindgen(constructor)]
    pub fn new(width: u16, height: u16, depth: u16, ram_mb: u32) -> Mac {
        set_reference_screen(width, height, ram_mb * 1024 * 1024);
        // 24-bit addressing, as an SE/30 under System 6: 1984 code keeps flags in addresses' top byte.
        Mac { session: MacintoshSession::new(false, Some(depth)), width: 0, height: 0, pixels: Vec::new(), mouse: (0, 0), system: None, owed: 0, last: (0, 0, false), imports: Vec::new(), baseline: HashMap::new() }
    }

    /// Runs until the guest's clock reaches `deadline_tick` (the page's real time, in 60ths of a second) or `max_steps`
    /// instructions; false once the application has quit or stopped.
    pub fn run_until(&mut self, deadline_tick: u32, max_steps: usize) -> bool {
        let (_, running) = self.session.runner_mut().run_gui_cpu_slice(max_steps, deadline_tick);
        running
    }

    /// The application's file (StuffIt, BinHex, MacBinary, a disk image, zip): loaded and started. `mac_seconds`, the
    /// time now in the Mac's count (seconds since 1904): plain WebAssembly has no clock, the core would panic asking.
    /// On a disk with several applications, the one to run ("Paint/MacPaint"): its volume and name. Before `load`.
    pub fn set_application(&mut self, path: &str) {
        self.session.runner_mut().set_preferred_executable_path(Some(path));
    }

    /// A System file's resource fork (its fonts: Chicago, Geneva, Monaco...), for applications that come without
    /// one: the fonts, the Font menu and the menu bar of the real machine rather than Systemless's stand-ins. Before
    /// `load`.
    pub fn set_system(&mut self, resource_fork: &[u8]) {
        self.system = Some(resource_fork.to_vec());
    }

    pub fn load(&mut self, bytes: &[u8], mac_seconds: u32) -> Result<(), JsValue> {
        self.session.runner_mut().set_app_start_time(mac_seconds);
        let app = self.session.load_bytes(bytes).map_err(|e| JsValue::from_str(&e))?;
        // Ours in its own volume, only when the disk brings none (the MacPaint floppy's own System wins).
        if let Some(fork) = self.system.take() {
            let runner = self.session.runner_mut();
            let has_system = !runner
                .vfs_file_summaries_where(|path| {
                    let path = path.to_ascii_lowercase();
                    path.ends_with("/system folder/system") || (path.matches('/').count() == 1 && path.ends_with("/system"))
                })
                .is_empty();
            if !has_system {
                runner.import_vfs_file(&VfsFileSnapshot {
                    path: "Startside/System Folder/System".into(),
                    data_fork: Vec::new(),
                    resource_fork: fork,
                    file_type: u32::from_be_bytes(*b"ZSYS"),
                    creator: u32::from_be_bytes(*b"MACS"),
                    finder_flags: 0,
                    created_date: 0,
                    modified_date: 0,
                });
            }
        }
        // The disk as the pack brought it, then what earlier runs saved on it.
        self.baseline = self
            .session
            .runner_mut()
            .vfs_file_summaries_where(|_| true)
            .into_iter()
            .map(|f| (f.path, (f.data_hash, f.resource_hash, f.file_type, f.creator)))
            .collect();
        for (path, file) in std::mem::take(&mut self.imports) {
            match file {
                Some(file) => self.session.runner_mut().import_vfs_file(&file),
                None => {
                    self.session.runner_mut().remove_vfs_file(&path);
                }
            }
        }
        self.session.initialize(&app);
        // A disk's own System file opened beneath the application (its printer, its resources).
        self.session.runner_mut().start_system_extensions();
        // The menu bar as the real machine had it: drawn when the game asks, covered when it draws over it (a match of
        // Shufflepuck), not redrawn by the emulator every frame (a bar seen and unusable).
        self.session.runner_mut().dispatcher_mut().menu_bar_redrawn_each_frame = false;
        // An application alone, as Startside runs it: no desk accessories in the Apple menu (a floppy's own, its
        // System file opened beneath, ran half-working and broke MacPaint's tools).
        self.session.runner_mut().dispatcher_mut().desk_accessories_hidden = true;
        // Windows over the menu bar's rows, as the 1984-86 ROMs drew them: Tetris (1988) opens its window over the whole
        // screen and draws from the top, no bar.
        self.session.runner_mut().dispatcher_mut().menu_bar_clips_windows = false;
        Ok(())
    }

    /// Runs at most `instructions`; false once the application has quit or stopped.
    pub fn advance(&mut self, instructions: usize) -> bool {
        self.session.advance(InstructionBudget(instructions)).running
    }

    /// The processor's speed: instructions per tick for `mhz` (Systemless's measure, as its website's: an instruction a
    /// cycle). Without it the core keeps a much smaller default budget.
    pub fn set_cpu_mhz(&mut self, mhz: f64) {
        let per_tick = (mhz * 1_000_000.0 / 60.15).round().max(1.0) as u32;
        self.session.runner_mut().set_instructions_per_tick(per_tick);
    }

    /// One frame's work, in Systemless's website's rhythm (www/src/emulator.rs, run_frame): the processor in batches of
    /// 4,096 instructions up to `deadline_tick` (or `max_steps`), a 128-sample chunk of sound mixed after each, the game's
    /// sound callbacks run between chunks (up to 25,000 instructions each), then the rest of `audio_samples` the same
    /// way. A game refilling its sound from an interrupt (a Sound Manager double buffer) can run dry when
    /// a frame's sound is mixed all at once. False once the application has quit or stopped.
    /// `elapsed_ms`: the real time since the last frame, for menu feedback (a chosen item's blink), which runs on it
    /// while the guest's clock stands still during a menu: without it the blink never ended, the menu never let go.
    pub fn run_frame(&mut self, deadline_tick: u32, audio_samples: usize, max_steps: usize, elapsed_ms: f64) -> bool {
        self.owed += audio_samples;
        // 4,096 instructions a batch (a quarter of a millisecond at 16 MHz): 64, as the website, cost MacPaint its
        // real time (some 4,000 calls a frame, 14 frames a second); sound still mixed between batches.
        const BATCH: usize = 4096;
        const CHUNK: usize = 128;
        const SOUND_WORK: usize = 25_000;
        let r = self.session.runner_mut();
        r.advance_menu_presentation_clock(std::time::Duration::from_secs_f64(elapsed_ms.max(0.0) / 1000.0));
        let service = |r: &mut systemless::systems::macintosh::runner::FixtureRunner| {
            if r.has_pending_sound_work() && !r.is_halted() {
                r.run_gui_pending_sound_work(SOUND_WORK);
            }
        };
        let (mut steps_total, mut mixed) = (0usize, 0usize);
        let mut running = !r.is_halted();
        // Not while a menu is held open: the guest's clock stands still then, the deadline never comes (the page froze,
        // the whole budget spent each frame); the grace below runs it, bounded.
        while running && r.guest_tick() < deadline_tick && steps_total < max_steps && !r.is_ui_tracking_active() {
            let (steps, still) = r.run_gui_cpu_slice(BATCH, deadline_tick);
            steps_total += steps;
            running = still;
            let chunk = (audio_samples - mixed).min(CHUNK);
            if chunk > 0 {
                r.mix_gui_audio_slice(chunk);
                mixed += chunk;
                service(r);
                running = !r.is_halted();
            }
            if steps == 0 {
                break;
            }
        }
        // A menu held open (MenuSelect keeps control until the button comes up, the guest's clock standing still): one
        // batch a frame, enough to follow the mouse. 100,000 instructions (the website's presentation grace) took 85 ms
        // a frame in MacPaint, the menus at 11 frames a second: the tracking loop's host work makes each batch costly.
        // Systemless's website runs no grace while tracking either (upstream f20f9dba, "skip drawing grace during ui
        // tracking").
        let mut grace = 0usize;
        while running && r.is_ui_tracking_active() && grace < BATCH {
            let (steps, still) = r.run_gui_cpu_slice(BATCH, deadline_tick.saturating_add(1));
            grace += steps;
            running = still;
            if steps == 0 {
                break;
            }
        }
        let tracking = r.is_ui_tracking_active();
        service(r);
        self.last = (steps_total, grace, tracking);
        let r = self.session.runner_mut();
        while mixed < audio_samples && running {
            let chunk = (audio_samples - mixed).min(CHUNK);
            r.mix_gui_audio_slice(chunk);
            mixed += chunk;
            service(r);
            running = !r.is_halted();
        }
        running
    }

    /// The last frame's work: "steps grace tracking" (for checks).
    pub fn frame_stats(&self) -> String {
        format!("{} {} {}", self.last.0, self.last.1, self.last.2)
    }

    /// Mixes `samples` of sound (22,050 a second) for the time just run; `audio` then drains them.
    pub fn mix_audio(&mut self, samples: usize) {
        self.session.runner_mut().mix_gui_audio_slice(samples);
    }

    /// The guest's clock, in 60ths of a second.
    pub fn tick(&self) -> u32 {
        self.session.status().guest_tick
    }

    /// Composites the screen; true if there is one. Then `width`, `height` and `pixels` (RGBA).
    pub fn frame(&mut self) -> bool {
        match self.session.video_frame() {
            Some(f) => {
                self.width = f.width;
                self.height = f.height;
                self.pixels = f.pixels;
                self.draw_cursor();
                true
            }
            None => false,
        }
    }

    /// The Mac's cursor over the picture, as the hardware showed it: a 16 x 16 image and mask, its hot spot at the mouse.
    /// Image and mask black; mask alone white; image alone inverts what's under it; neither leaves it (IM I-146).
    fn draw_cursor(&mut self) {
        let dispatcher = self.session.runner().dispatcher();
        if !dispatcher.cursor_visible() {
            return;
        }
        let Some((data, mask, hot_v, hot_h)) = dispatcher.cursor_data() else { return };
        // Where the Mac thinks the mouse is (it may move it itself).
        let mouse = dispatcher.mouse_position();
        let (w, h) = (self.width as i32, self.height as i32);
        for row in 0..16i32 {
            let bits = u16::from_be_bytes([data[row as usize * 2], data[row as usize * 2 + 1]]);
            let mbits = u16::from_be_bytes([mask[row as usize * 2], mask[row as usize * 2 + 1]]);
            let y = i32::from(mouse.0) - i32::from(hot_v) + row;
            if y < 0 || y >= h {
                continue;
            }
            for col in 0..16i32 {
                let x = i32::from(mouse.1) - i32::from(hot_h) + col;
                if x < 0 || x >= w {
                    continue;
                }
                let (d, m) = (bits & (0x8000 >> col) != 0, mbits & (0x8000 >> col) != 0);
                let at = ((y * w + x) * 4) as usize;
                let px = &mut self.pixels[at..at + 3];
                match (d, m) {
                    (true, true) => px.fill(0),
                    (false, true) => px.fill(255),
                    (true, false) => px.iter_mut().for_each(|c| *c = 255 - *c),
                    (false, false) => {}
                }
            }
        }
    }

    /// The cursor's state, for checks: "visible level v,h hasImage".
    pub fn cursor_state(&self) -> String {
        let d = self.session.runner().dispatcher();
        let (v, h) = d.mouse_position();
        let image = d.cursor_data().map(|(data, mask, hv, hh)| {
            format!("data {} mask {} hot {hv},{hh}", data.iter().filter(|b| **b != 0).count(), mask.iter().filter(|b| **b != 0).count())
        });
        format!("{} {} {},{} {:?}", d.cursor_visible(), d.cursor_level(), v, h, image)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixels(&self) -> Vec<u8> {
        self.pixels.clone()
    }

    pub fn mouse_move(&mut self, v: i16, h: i16) {
        self.mouse = (v, h);
        self.session.deliver_input(MacintoshInput::MouseMove { vertical: v, horizontal: h });
    }

    pub fn mouse_down(&mut self, v: i16, h: i16) {
        self.mouse = (v, h);
        self.session.deliver_input(MacintoshInput::MouseDown { vertical: v, horizontal: h });
    }

    pub fn mouse_up(&mut self, v: i16, h: i16) {
        self.mouse = (v, h);
        self.session.deliver_input(MacintoshInput::MouseUp { vertical: v, horizontal: h });
    }

    pub fn key_down(&mut self, mac_key: u8, character: u8) {
        self.session.deliver_input(MacintoshInput::KeyDown { mac_key, character });
    }

    pub fn key_up(&mut self, mac_key: u8, character: u8) {
        self.session.deliver_input(MacintoshInput::KeyUp { mac_key, character });
    }

    /// A file kept from an earlier run (MacBinary II, as `file_macbinary` gives it), laid at `path` on the disk at
    /// `load`, before the application starts (it finds its documents, its settings). Before `load`; false when the
    /// bytes aren't MacBinary.
    pub fn import_file(&mut self, path: &str, macbinary: &[u8]) -> bool {
        match macbinary::decode(macbinary, path) {
            Some(file) => {
                self.imports.push((path.to_string(), Some(file)));
                true
            }
            None => false,
        }
    }

    /// A file of the pack removed by an earlier run: removed again at `load`. Before `load`.
    pub fn import_removal(&mut self, path: &str) {
        self.imports.push((path.to_string(), None));
    }

    /// A file added while the application runs (MacBinary II, as `file_macbinary` gives it), laid on its disk at once:
    /// a document the person brings in, listed the next time a Standard File dialog opens (it reads the folder each
    /// time). After `load`; false when the bytes aren't MacBinary. Not in the pack, it then shows in `changed_files`.
    pub fn add_file(&mut self, path: &str, macbinary: &[u8]) -> bool {
        match macbinary::decode(macbinary, path) {
            Some(file) => {
                self.session.runner_mut().import_vfs_file(&file);
                true
            }
            None => false,
        }
    }

    /// The disk's write counter: changes whenever the application writes a file's data or resources, or removes
    /// one. Cheap: poll it, call `changed_files` only when it moved.
    pub fn write_generation(&mut self) -> f64 {
        self.session.runner_mut().vfs_write_generation() as f64
    }

    /// The files that differ from the pack (created, written, or brought back by `import_file`), one a line:
    /// `path<TAB>type<TAB>creator<TAB>data bytes<TAB>resource bytes<TAB>state`, state `kept` (consistent: closed),
    /// `open` (its data fork still open, maybe half written: keep the earlier copy) or `removed` (in the pack, gone).
    /// The resource fork is published when the application flushes it (UpdateResFile, CloseResFile), so it is
    /// always a consistent state.
    pub fn changed_files(&mut self) -> String {
        let runner = self.session.runner_mut();
        let open: Vec<String> = runner.open_vfs_paths();
        let now = runner.vfs_file_summaries_where(|_| true);
        let mut out = String::new();
        let four = |code: u32| String::from_utf8_lossy(&code.to_be_bytes()).into_owned();
        for f in &now {
            let key = (f.data_hash, f.resource_hash, f.file_type, f.creator);
            if self.baseline.get(&f.path) == Some(&key) {
                continue;
            }
            let state = if open.iter().any(|p| p == &f.path) { "open" } else { "kept" };
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\n",
                f.path,
                four(f.file_type),
                four(f.creator),
                f.data_len,
                f.resource_len,
                state
            ));
        }
        for path in self.baseline.keys() {
            if !now.iter().any(|f| &f.path == path) {
                out.push_str(&format!("{path}\t\t\t0\t0\tremoved\n"));
            }
        }
        out
    }

    /// Every file on the disk, as `changed_files` lines (state `pack` when unchanged): for a list of documents.
    pub fn all_files(&mut self) -> String {
        let changed = self.changed_files();
        let runner = self.session.runner_mut();
        let mut out = changed.clone();
        let four = |code: u32| String::from_utf8_lossy(&code.to_be_bytes()).into_owned();
        for f in runner.vfs_file_summaries_where(|_| true) {
            if !changed.lines().any(|line| line.split('\t').next() == Some(f.path.as_str())) {
                out.push_str(&format!(
                    "{}\t{}\t{}\t{}\t{}\tpack\n",
                    f.path,
                    four(f.file_type),
                    four(f.creator),
                    f.data_len,
                    f.resource_len
                ));
            }
        }
        out
    }

    /// One file of the disk as MacBinary II (named after its last path component): to keep, or to download as a
    /// `.bin`. Empty when there is no such file.
    pub fn file_macbinary(&mut self, path: &str) -> Vec<u8> {
        let Some(file) = self.session.runner_mut().vfs_file_snapshot(path) else {
            return Vec::new();
        };
        let name: Vec<u8> = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .chars()
            .map(|c| if (c as u32) < 128 { c as u8 } else { b'?' })
            .collect();
        macbinary::encode(&file, &name)
    }

    /// One file's data fork alone (a MacPaint picture's bytes, to draw as a PNG). Empty when there is none.
    pub fn file_data(&mut self, path: &str) -> Vec<u8> {
        self.session.runner_mut().vfs_file_snapshot(path).map(|f| f.data_fork).unwrap_or_default()
    }

    /// The sound since the last call: unsigned 8-bit mono at 22,050 Hz (silence 0x80).
    pub fn audio(&mut self) -> Vec<u8> {
        let mut samples = self.session.drain_audio().samples;
        if samples.len() < self.owed {
            samples.resize(self.owed, 0x80);
        }
        self.owed = 0;
        samples
    }
}
