use horizon_mod_sdk::{
    Mod, Registration,
    input::{self, Event},
    render::{self, Corner, Minimap},
    storage,
    ui::{self, ButtonWidget, SliderWidget, WidgetV2 as Widget},
};

const FILE: &str = "pojarush_minimap.txt";
const KEY: &str = "toggle";

// Widget ids.
const B_SHOW: u32 = 1;
const B_CORNER: u32 = 2;
const B_ROTATE: u32 = 3;
const B_ROUND: u32 = 4;
const B_RESET: u32 = 5;
const S_SIZE: u32 = 20;
const S_SCALE: u32 = 21;

// Size: 16 to 256 GUI pixels in steps of 8 (positions 0 to 30).
const SIZE_MIN: u32 = 16;
const SIZE_STEP: u32 = 8;
const SIZE_STEPS: u32 = 30;
// Blocks per map pixel: 0.5 to 4.0 in steps of 0.5 (positions 0 to 7).
const SCALE_STEPS: u32 = 7;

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

struct MiniMap {
    shown: bool,
    corner: u32,
    size: u32,
    scale: u32,
    rotate: bool,
    round: bool,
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
    fn apply(&self) {
        horizon_mod_sdk::info(&format!(
            "minimap apply: shown={} corner={} size={}",
            self.shown, self.corner, self.size
        ));
        if self.shown {
            render::set_minimap(Some(Minimap {
                corner: CORNERS[self.corner as usize],
                size: (SIZE_MIN + self.size * SIZE_STEP) as f32,
                blocks_per_pixel: 0.5 + self.scale as f32 * 0.5,
                rotate: self.rotate,
                round: self.round,
            }));
        } else {
            render::set_minimap(None);
        }
    }

    fn save(&self) {
        let text = format!(
            "shown={}\ncorner={}\nsize={}\nscale={}\nrotate={}\nround={}\n",
            u32::from(self.shown),
            self.corner,
            self.size,
            self.scale,
            u32::from(self.rotate),
            u32::from(self.round),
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
            Self::button(B_RESET, t("Reset to defaults", "Restaurar padrões").into()),
        ]);
        ui::set_resets(&[B_SHOW, S_SIZE, S_SCALE, B_CORNER, B_ROTATE, B_ROUND]);
    }

    fn reset_one(&mut self, id: u32) -> bool {
        match id {
            B_SHOW => self.shown = D_SHOWN,
            S_SIZE => self.size = D_SIZE,
            S_SCALE => self.scale = D_SCALE,
            B_CORNER => self.corner = D_CORNER,
            B_ROTATE => self.rotate = D_ROTATE,
            B_ROUND => self.round = D_ROUND,
            _ => return false,
        }
        true
    }
}

impl Mod for MiniMap {
    fn init() -> Result<(Self, Registration), String> {
        horizon_mod_sdk::info("minimap init");
        input::register_key(KEY, "Minimap", "key.keyboard.n")?;
        let cfg = load();
        let map = MiniMap {
            shown: stored(&cfg, "shown", u32::from(D_SHOWN), 1) == 1,
            corner: stored(&cfg, "corner", D_CORNER, 3),
            size: stored(&cfg, "size", D_SIZE, SIZE_STEPS),
            scale: stored(&cfg, "scale", D_SCALE, SCALE_STEPS),
            rotate: stored(&cfg, "rotate", u32::from(D_ROTATE), 1) == 1,
            round: stored(&cfg, "round", u32::from(D_ROUND), 1) == 1,
        };
        map.apply();
        map.page();
        Ok((map, Registration::new().on_tick()))
    }

    fn tick(&mut self, _tick: u64) {
        for event in input::poll() {
            if let Event::KeyDown(k) = event {
                if k == KEY {
                    self.shown = !self.shown;
                    self.apply();
                    self.save();
                    self.page();
                }
            }
        }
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
            B_RESET => {
                for i in [B_SHOW, S_SIZE, S_SCALE, B_CORNER, B_ROTATE, B_ROUND] {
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
