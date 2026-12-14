use horizon_mod_sdk::{
    Mod, Registration,
    game,
    input::{self, Event},
    render::{self, Corner, Minimap},
    storage,
    ui::{self, ButtonWidget, SliderWidget, WidgetV2 as Widget},
};
use std::cell::Cell;

const FILE: &str = "pojarush_minimap.txt";
const KEY_SHOW: &str = "toggle";
const KEY_EXPAND: &str = "expand";

// Widget ids.
const B_SHOW: u32 = 1;
const B_CORNER: u32 = 2;
const B_ROTATE: u32 = 3;
const B_ROUND: u32 = 4;
const B_RESET: u32 = 5;
const B_INFO: u32 = 6;
const S_SIZE: u32 = 20;
const S_SCALE: u32 = 21;

// Size: 16 to 256 GUI pixels in steps of 8 (positions 0 to 30).
const SIZE_MIN: u32 = 16;
const SIZE_STEP: u32 = 8;
const SIZE_STEPS: u32 = 30;
// Blocks per map pixel: 0.5 to 4.0 in steps of 0.5 (positions 0 to 7).
const SCALE_STEPS: u32 = 7;

// Gap between the map and the screen edge, in GUI pixels.
const MARGIN: f32 = 2.0;

const CORNERS: [Corner; 4] = [
    Corner::TopLeft,
    Corner::TopRight,
    Corner::BottomLeft,
    Corner::BottomRight,
];

// Defaults.
const D_SHOWN: bool = true;
const D_CORNER: u32 = 1; // top right
const D_SIZE: u32 = 10; // 96 px
const D_SCALE: u32 = 1; // 1.0 block per pixel
const D_ROTATE: bool = false;
const D_ROUND: bool = false;
const D_INFO: bool = true;

// Info panel look.
const PANEL_BG: u32 = 0xB0101418; // 0xAARRGGBB
const ACCENT_BAR: u32 = 0xFF5CD6A9; // 0xAARRGGBB
const ACCENT: u32 = 0x5CD6A9; // 0xRRGGBB
const DIM_COLOR: u32 = 0x9AA7B8;
const WHITE: u32 = 0xFFFFFF;

fn t(en: &'static str, pt: &'static str) -> &'static str {
    if ui::language().starts_with("pt") { pt } else { en }
}

fn on_off(on: bool) -> &'static str {
    if on { t("On", "Ligado") } else { t("Off", "Desligado") }
}

fn corner_name(i: u32) -> &'static str {
    match i {
        0 => t("Top left", "Superior esquerdo"),
        1 => t("Top right", "Superior direito"),
        2 => t("Bottom left", "Inferior esquerdo"),
        _ => t("Bottom right", "Inferior direito"),
    }
}

fn fill(x: f32, y: f32, w: f32, h: f32, color: u32) -> render::Shape {
    render::Shape::Fill(render::FillShape {
        rect: render::Rect { x, y, w, h },
        color,
    })
}

fn text(s: &str, x: f32, y: f32, color: u32, centered: bool) -> render::Shape {
    render::Shape::Text(render::TextShape {
        text: s.to_owned(),
        at: render::Point { x, y },
        color,
        centered,
        shadow: true,
    })
}

fn letter(s: &str, x: f32, y: f32, color: u32) -> render::Shape {
    text(s, x, y - 4.0, color, true)
}

fn dimension_name(id: &str) -> String {
    match id {
        "minecraft:overworld" => "Overworld".to_owned(),
        "minecraft:the_nether" => "Nether".to_owned(),
        "minecraft:the_end" => "End".to_owned(),
        other => other.rsplit(':').next().unwrap_or(other).replace('_', " "),
    }
}

/// Eight directions from the yaw (180 is north, 270 east, 0 south, 90 west).
fn direction(yaw: f32) -> &'static str {
    let n = (yaw + 180.0).rem_euclid(360.0);
    match ((n + 22.5) / 45.0) as usize % 8 {
        0 => "N",
        1 => "NE",
        2 => t("E", "L"),
        3 => "SE",
        4 => "S",
        5 => t("SW", "SO"),
        6 => t("W", "O"),
        _ => t("NW", "NO"),
    }
}

/// 24000 ticks a day; tick 0 is 6:00.
fn clock_text(day_time: u64) -> String {
    let d = day_time % 24000;
    let hours = (d / 1000 + 6) % 24;
    let minutes = (d % 1000) * 60 / 1000;
    format!("{:02}:{:02}", hours, minutes)
}

struct MiniMap {
    shown: bool,
    corner: u32,
    size: u32,
    scale: u32,
    rotate: bool,
    round: bool,
    info: bool,
    // Expanded view: not saved, closes when any screen opens.
    expanded: bool,
    // What is drawn over the map (compass letters, info panel).
    dirty: Cell<bool>,
    drawn: bool,
    last: [f32; 3],
    last_lines: Vec<String>,
}

fn load() -> Vec<(String, String)> {
    storage::get(FILE)
        .and_then(|v| String::from_utf8(v).ok())
        .map(|text| {
            text.lines()
                .filter_map(|l| {
                    let (k, v) = l.trim().split_once('=')?;
                    Some((k.trim().to_owned(), v.trim().to_owned()))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn stored(cfg: &[(String, String)], key: &str, default: u32, max: u32) -> u32 {
    cfg.iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .map_or(default, |v| v.min(max))
}

impl MiniMap {
    fn visible(&self) -> bool {
        self.shown || self.expanded
    }

    /// The map's side in GUI pixels: the screen's height when expanded.
    fn side(&self) -> f32 {
        if self.expanded {
            let (_, h) = render::gui_size();
            (h - 2.0 * MARGIN).clamp(16.0, 256.0)
        } else {
            (SIZE_MIN + self.size * SIZE_STEP) as f32
        }
    }

    fn blocks_per_pixel(&self) -> f32 {
        if self.expanded { 4.0 } else { 0.5 + self.scale as f32 * 0.5 }
    }

    fn apply(&self) {
        horizon_mod_sdk::info(&format!(
            "minimap apply: shown={} expanded={} corner={} size={}",
            self.shown, self.expanded, self.corner, self.size
        ));
        self.dirty.set(true);
        if self.visible() {
            render::set_minimap(Some(Minimap {
                corner: CORNERS[self.corner as usize],
                size: self.side(),
                blocks_per_pixel: self.blocks_per_pixel(),
                rotate: self.rotate,
                round: self.round,
            }));
        } else {
            render::set_minimap(None);
        }
    }

    /// Dimension, coordinates, direction and time, in that order.
    fn info_lines(&self, p: &game::Player) -> Vec<String> {
        let time = game::get_clock()
            .map_or_else(|| "--:--".to_owned(), |c| clock_text(c.day_time));
        vec![
            dimension_name(&p.dimension),
            format!(
                "X {}  Y {}  Z {}",
                p.x.floor() as i64,
                p.y.floor() as i64,
                p.z.floor() as i64
            ),
            direction(p.yaw).to_owned(),
            time,
        ]
    }

    /// Compass letters on the map's rim and the info panel beside it.
    fn overlay(&mut self) {
        if !self.visible() {
            if self.drawn {
                render::set_hud(&[]);
                self.drawn = false;
                self.last_lines.clear();
            }
            return;
        }
        let Some(player) = game::get_player() else {
            return;
        };
        let yaw = player.yaw;
        let (w, h) = render::gui_size();
        let lines = if self.info { self.info_lines(&player) } else { Vec::new() };
        if !self.dirty.get()
            && self.drawn
            && (yaw - self.last[0]).abs() < 0.25
            && w == self.last[1]
            && h == self.last[2]
            && lines == self.last_lines
        {
            return;
        }

        let s = self.side();
        let (x0, y0) = match self.corner {
            0 => (MARGIN, MARGIN),
            1 => (w - MARGIN - s, MARGIN),
            2 => (MARGIN, h - MARGIN - s),
            _ => (w - MARGIN - s, h - MARGIN - s),
        };
        let (cx, cy) = (x0 + s / 2.0, y0 + s / 2.0);
        let r = s * 0.44;
        // The direction that points up on the map, as a yaw: the player's
        // when the map turns, north (180) when it stays fixed.
        let facing = if self.rotate { yaw } else { 180.0 };

        let mut shapes = Vec::new();

        let dirs: [(&str, f32, u32); 4] = [
            ("N", 180.0, 0xFF5555),
            ("E", 270.0, WHITE),
            ("S", 0.0, WHITE),
            ("W", 90.0, WHITE),
        ];
        for (name, d, color) in dirs {
            // The game draws its own N on a map that turns.
            if self.rotate && name == "N" {
                continue;
            }
            let a = (d - facing).to_radians();
            shapes.push(letter(name, cx + r * a.sin(), cy - r * a.cos(), color));
        }

        if self.info {
            let pad = 4.0;
            let line_h = 10.0;
            let panel_h = 2.0 + pad * 2.0 + line_h * 3.0 - 2.0;
            let w1 = render::text_width(&lines[0]);
            let w2 = render::text_width(&lines[1]);
            let w3 = render::text_width(&lines[2]) + 12.0 + render::text_width(&lines[3]);
            let panel_w = s.max(w1.max(w2).max(w3) + pad * 2.0);
            let right = self.corner == 1 || self.corner == 3;
            let (px, py) = if self.expanded {
                // Beside the big map.
                let px = if right { x0 - 2.0 - panel_w } else { x0 + s + 2.0 };
                (px.max(0.0), y0)
            } else {
                // Under the map at the top, over it at the bottom.
                let px = if right { x0 + s - panel_w } else { x0 };
                let py = if self.corner < 2 { y0 + s + 2.0 } else { y0 - 2.0 - panel_h };
                (px, py)
            };
            let ty = py + 2.0 + pad;
            shapes.push(fill(px, py, panel_w, panel_h, PANEL_BG));
            shapes.push(fill(px, py, panel_w, 2.0, ACCENT_BAR));
            shapes.push(text(&lines[0], px + pad, ty, DIM_COLOR, false));
            shapes.push(text(&lines[1], px + pad, ty + line_h, WHITE, false));
            shapes.push(text(&lines[2], px + pad, ty + 2.0 * line_h, ACCENT, false));
            let tx = px + panel_w - pad - render::text_width(&lines[3]);
            shapes.push(text(&lines[3], tx, ty + 2.0 * line_h, WHITE, false));
        }

        render::set_hud(&shapes);

        self.last = [yaw, w, h];
        self.last_lines = lines;
        self.dirty.set(false);
        self.drawn = true;
    }

    fn save(&self) {
        let text = format!(
            "shown={}\ncorner={}\nsize={}\nscale={}\nrotate={}\nround={}\ninfo={}\n",
            u32::from(self.shown),
            self.corner,
            self.size,
            self.scale,
            u32::from(self.rotate),
            u32::from(self.round),
            u32::from(self.info),
        );
        let _ = storage::set(FILE, text.as_bytes());
    }

    fn slider_label(&self, id: u32) -> (String, u32, u32) {
        if id == S_SIZE {
            (
                format!("{}: {}px", t("Size", "Tamanho"), SIZE_MIN + self.size * SIZE_STEP),
                SIZE_STEPS,
                self.size,
            )
        } else {
            (
                format!(
                    "{}: {:.1}",
                    t("Blocks per pixel", "Blocos por pixel"),
                    0.5 + self.scale as f32 * 0.5
                ),
                SCALE_STEPS,
                self.scale,
            )
        }
    }

    fn slider(&self, id: u32) -> Widget {
        let (label, steps, position) = self.slider_label(id);
        Widget::Slider(SliderWidget { id, label, steps, position })
    }

    fn button(id: u32, label: String) -> Widget {
        Widget::Button(ButtonWidget { id, label })
    }

    fn page(&self) {
        ui::set_settings_v2(&[
            Self::button(
                B_SHOW,
                format!("{}: {}", t("Minimap", "Minimapa"), on_off(self.shown)),
            ),
            self.slider(S_SIZE),
            self.slider(S_SCALE),
            Self::button(
                B_CORNER,
                format!("{}: {}", t("Corner", "Canto"), corner_name(self.corner)),
            ),
            Self::button(
                B_ROTATE,
                format!("{}: {}", t("Rotate with player", "Girar com o jogador"), on_off(self.rotate)),
            ),
            Self::button(
                B_ROUND,
                format!("{}: {}", t("Round map", "Mapa redondo"), on_off(self.round)),
            ),
            Self::button(
                B_INFO,
                format!("{}: {}", t("Info panel", "Painel de informações"), on_off(self.info)),
            ),
            Self::button(B_RESET, t("Reset to defaults", "Restaurar padrões").into()),
        ]);
        ui::set_resets(&[B_SHOW, S_SIZE, S_SCALE, B_CORNER, B_ROTATE, B_ROUND, B_INFO]);
    }

    fn reset_one(&mut self, id: u32) -> bool {
        match id {
            B_SHOW => self.shown = D_SHOWN,
            S_SIZE => self.size = D_SIZE,
            S_SCALE => self.scale = D_SCALE,
            B_CORNER => self.corner = D_CORNER,
            B_ROTATE => self.rotate = D_ROTATE,
            B_ROUND => self.round = D_ROUND,
            B_INFO => self.info = D_INFO,
            _ => return false,
        }
        true
    }
}

impl Mod for MiniMap {
    fn init() -> Result<(Self, Registration), String> {
        horizon_mod_sdk::info("minimap init");
        input::register_key(KEY_EXPAND, "Minimap expanded", "key.keyboard.n")?;
        input::register_key(KEY_SHOW, "Minimap on/off", "key.keyboard.b")?;
        let cfg = load();
        let map = MiniMap {
            shown: stored(&cfg, "shown", u32::from(D_SHOWN), 1) == 1,
            corner: stored(&cfg, "corner", D_CORNER, 3),
            size: stored(&cfg, "size", D_SIZE, SIZE_STEPS),
            scale: stored(&cfg, "scale", D_SCALE, SCALE_STEPS),
            rotate: stored(&cfg, "rotate", u32::from(D_ROTATE), 1) == 1,
            round: stored(&cfg, "round", u32::from(D_ROUND), 1) == 1,
            info: stored(&cfg, "info", u32::from(D_INFO), 1) == 1,
            expanded: false,
            dirty: Cell::new(true),
            drawn: false,
            last: [f32::NAN; 3],
            last_lines: Vec::new(),
        };
        map.apply();
        map.page();
        Ok((map, Registration::new().on_tick().on_frame()))
    }

    fn tick(&mut self, _tick: u64) {
        for event in input::poll() {
            if let Event::KeyDown(k) = event {
                if k == KEY_SHOW {
                    self.shown = !self.shown;
                    self.apply();
                    self.save();
                    self.page();
                } else if k == KEY_EXPAND {
                    self.expanded = !self.expanded;
                    self.apply();
                }
            }
        }
        // Any screen (pause menu, inventory, chat...) closes the expanded map.
        if self.expanded && !matches!(input::current_screen(), input::ScreenKind::Playing) {
            self.expanded = false;
            self.apply();
        }
    }

    fn frame(&mut self, _seconds: f32) {
        self.overlay();
    }

    fn ui_select(&mut self, id: u32, row: u32) {
        // Shift + click: that setting back at its default.
        if row == u32::MAX {
            if self.reset_one(id) {
                self.apply();
                self.save();
                self.page();
            }
            return;
        }
        // Sliders: `row` is the position.
        if id == S_SIZE || id == S_SCALE {
            if id == S_SIZE {
                self.size = row.min(SIZE_STEPS);
            } else {
                self.scale = row.min(SCALE_STEPS);
            }
            let (label, _, position) = self.slider_label(id);
            ui::set_slider(id, position, &label);
            self.apply();
            self.save();
            return;
        }
        match id {
            B_SHOW => self.shown = !self.shown,
            B_CORNER => self.corner = (self.corner + 1) % 4,
            B_ROTATE => self.rotate = !self.rotate,
            B_ROUND => self.round = !self.round,
            B_INFO => self.info = !self.info,
            B_RESET => {
                for i in [B_SHOW, S_SIZE, S_SCALE, B_CORNER, B_ROTATE, B_ROUND, B_INFO] {
                    self.reset_one(i);
                }
            }
            _ => return,
        }
        self.apply();
        self.save();
        self.page();
    }

    fn ui_settings_opened(&mut self) {
        self.page();
    }
}

horizon_mod_sdk::export_mod!(MiniMap);
