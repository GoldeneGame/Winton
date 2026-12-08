//! Étendards des jeux : une bannière de tissu pendue à une hampe, aux couleurs du jeu, frappée de son emblème.
//! Le tissu est un maillage : ses plis sont ombrés, il ondule au survol, claque quand on clique
//! ou quand l'installation se termine, et se teint de haut en bas pendant le téléchargement.

use crate::theme::{self, heading_font, title_font, GOLD, GOLD_BRIGHT, GOLD_DIM, TEXT};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Mesh, Pos2, Rect, Shape, Stroke, TextureHandle, Ui};
use std::f32::consts::TAU;

/// Taille d'un étendard, hampe comprise.
pub const SIZE: egui::Vec2 = egui::vec2(214.0, 340.0);

/// Couleurs héraldiques pour les jeux sans couleur dans jeux.json (choisie d'après le nom).
const TINCTURES: [Color32; 6] = [
    Color32::from_rgb(0x7A, 0x1C, 0x18), // gueules
    Color32::from_rgb(0x1E, 0x35, 0x60), // azur
    Color32::from_rgb(0x1F, 0x4A, 0x2C), // sinople
    Color32::from_rgb(0x4A, 0x1E, 0x4E), // pourpre
    Color32::from_rgb(0x26, 0x20, 0x1E), // sable
    Color32::from_rgb(0x7E, 0x44, 0x16), // tenné
];

/// Couleur du tissu : « #RRGGBB » de jeux.json, sinon une teinte héraldique tirée du nom.
pub fn cloth_color(hex: &str, name: &str) -> Color32 {
    let hex = hex.trim().trim_start_matches('#');
    if hex.len() == 6 {
        if let Ok(v) = u32::from_str_radix(hex, 16) {
            return Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        }
    }
    let h = name.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    TINCTURES[h as usize % TINCTURES.len()]
}

pub struct Look<'a> {
    pub cloth: Color32,
    pub icon: Option<&'a TextureHandle>,
    pub initial: &'a str,
    pub name: &'a str,
    /// Survol et sélection, animés de 0 à 1.
    pub hover: f32,
    pub selected: f32,
    /// Secondes depuis le dernier « claquement » (clic, fin d'installation).
    pub snap_age: Option<f32>,
    pub time: f32,
    /// Téléchargement en cours : part déjà téléchargée (0..1).
    pub progress: Option<f32>,
    /// Jeu pas encore installé : tissu plus terne.
    pub faded: bool,
    /// Sceau « Jouer » sur l'emblème (survol de l'emblème).
    pub seal: Option<bool>,
}

/// Durée du claquement du tissu après un clic ou une installation.
pub const SNAP_SECS: f32 = 1.8;

/// Le dessin bouge-t-il encore (pour redemander une image) ?
pub fn animating(look: &Look) -> bool {
    look.hover > 0.01 || look.snap_age.is_some_and(|a| a < SNAP_SECS)
}

struct Geo {
    left: f32,
    right: f32,
    top: f32,
    /// Bas des bords droits, puis pointe.
    shoulder: f32,
    tip: f32,
}

impl Geo {
    fn new(rect: Rect) -> Self {
        Geo {
            left: rect.left() + 16.0,
            right: rect.right() - 16.0,
            top: rect.top() + 18.0,
            shoulder: rect.bottom() - 46.0,
            tip: rect.bottom() - 6.0,
        }
    }
    fn width(&self) -> f32 {
        self.right - self.left
    }
    fn cx(&self) -> f32 {
        (self.left + self.right) / 2.0
    }
    /// Bas du tissu à la colonne u (0..1) : bords droits puis pointe au centre.
    fn bottom(&self, u: f32) -> f32 {
        self.shoulder + (self.tip - self.shoulder) * (1.0 - (2.0 * u - 1.0).abs())
    }
}

/// Décalage horizontal du tissu à la hauteur v (0 en haut, 1 à la pointe) : le bas bouge plus que le haut.
fn sway(look: &Look, v: f32) -> f32 {
    let reach = v.powf(1.4);
    let flutter = look.hover * 2.6 * (look.time * 2.3 + v * 3.2).sin();
    let snap = look.snap_age.filter(|a| *a < SNAP_SECS).map_or(0.0, |a| {
        7.0 * (-a * 2.4).exp() * (a * 11.0 - v * 4.5).sin()
    });
    reach * (flutter + snap)
}

fn shade(c: Color32, k: f32) -> Color32 {
    let k = k.max(0.0);
    let f = |x: u8| (x as f32 * k).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Teinte grisée et sombre (tissu pas encore teint, ou jeu pas installé).
fn dull(c: Color32, amount: f32) -> Color32 {
    let grey = ((c.r() as u32 * 3 + c.g() as u32 * 6 + c.b() as u32) / 10) as u8;
    shade(mix(c, Color32::from_rgb(grey, grey, grey), amount), 1.0 - amount * 0.35)
}

pub fn paint(ui: &Ui, rect: Rect, look: &Look) {
    let lift = vec2(0.0, -4.0 * look.hover);
    let rect = rect.translate(lift);
    let g = Geo::new(rect);
    let p = ui.painter();
    let height = g.tip - g.top;
    let at = |u: f32, y: f32| -> Pos2 {
        let v = ((y - g.top) / height).clamp(0.0, 1.0);
        pos2(g.left + u * g.width() + sway(look, v), y)
    };

    // Ombre portée sur la pierre (et lueur dorée au survol ou à la sélection).
    let outline = |grow: f32, dy: f32| {
        vec![
            pos2(g.left - grow, g.top + dy),
            pos2(g.right + grow, g.top + dy),
            pos2(g.right + grow, g.shoulder + dy),
            pos2(g.cx(), g.tip + grow * 1.4 + dy),
            pos2(g.left - grow, g.shoulder + dy),
        ]
    };
    p.add(Shape::convex_polygon(
        outline(0.0, 8.0 - lift.y).iter().map(|q| *q + vec2(3.0, 0.0)).collect(),
        Color32::from_black_alpha(110),
        Stroke::NONE,
    ));
    let glow = (look.hover * 0.8).max(look.selected * 0.55);
    if glow > 0.01 {
        for (grow, alpha) in [(9.0, 10.0), (5.0, 18.0), (2.5, 28.0)] {
            let a = (alpha * glow) as u8;
            p.add(Shape::convex_polygon(outline(grow, 0.0), Color32::from_rgba_unmultiplied(0xF2, 0xC8, 0x6A, a), Stroke::NONE));
        }
    }

    // Tissu : maillage ombré (plis verticaux, ourlet sombre en haut, bas plus sombre).
    let base = if look.faded { dull(look.cloth, 0.35) } else { look.cloth };
    let (cols, rows) = (28usize, 18usize);
    let mut mesh = Mesh::default();
    for i in 0..=cols {
        let u = i as f32 / cols as f32;
        let bottom = g.bottom(u);
        for j in 0..=rows {
            let y = g.top + (bottom - g.top) * j as f32 / rows as f32;
            let v = (y - g.top) / height;
            let fold_phase = sway(look, v) * 0.35;
            let folds = 0.88 + 0.12 * (u * TAU * 3.0 + fold_phase).cos();
            let edges = 1.0 - 0.22 * (2.0 * u - 1.0).abs().powi(4);
            let hem = if y - g.top < 9.0 { 0.72 } else { 1.0 };
            let depth = 1.05 - 0.25 * v;
            let mut c = shade(base, folds * edges * hem * depth);
            if let Some(done) = look.progress {
                if v > done {
                    c = dull(c, 0.75);
                }
            }
            mesh.colored_vertex(at(u, y), c);
        }
    }
    let stride = (rows + 1) as u32;
    for i in 0..cols as u32 {
        for j in 0..rows as u32 {
            let a = i * stride + j;
            let b = a + stride;
            mesh.add_triangle(a, b, a + 1);
            mesh.add_triangle(b, b + 1, a + 1);
        }
    }
    p.add(Shape::mesh(mesh));

    // Bord du tissu, puis galon doré intérieur.
    let border = |inset: f32| -> Vec<Pos2> {
        let (u0, u1) = (inset / g.width(), 1.0 - inset / g.width());
        let top = g.top + if inset > 0.0 { 12.0 } else { 0.0 };
        let mut pts = Vec::new();
        let steps = 10;
        for k in 0..=steps {
            pts.push(at(u0, top + (g.bottom(u0) - inset - top) * k as f32 / steps as f32));
        }
        for k in 1..steps {
            let u = u0 + (u1 - u0) * k as f32 / steps as f32;
            pts.push(at(u, g.bottom(u) - inset * 1.25));
        }
        for k in (0..=steps).rev() {
            pts.push(at(u1, top + (g.bottom(u1) - inset - top) * k as f32 / steps as f32));
        }
        pts
    };
    p.add(Shape::closed_line(border(0.0), Stroke::new(1.0_f32, Color32::from_black_alpha(170))));
    let gold = mix(GOLD_DIM, GOLD_BRIGHT, (look.hover * 0.6 + look.selected).min(1.0));
    let gold = if look.faded { mix(gold, GOLD_DIM, 0.5) } else { gold };
    p.add(Shape::closed_line(border(7.0), Stroke::new(2.0_f32, gold)));
    p.add(Shape::closed_line(border(11.0), Stroke::new(1.0_f32, gold.gamma_multiply(0.45))));

    // Hampe : barre de bois aux pommeaux dorés, anneaux qui tiennent le tissu.
    let pole_y = rect.top() + 11.0;
    let pole = Rect::from_min_max(pos2(rect.left() + 5.0, pole_y - 3.5), pos2(rect.right() - 5.0, pole_y + 3.5));
    theme::vertical_gradient(p, pole, Color32::from_rgb(0x8A, 0x5E, 0x30), Color32::from_rgb(0x3A, 0x22, 0x10));
    p.rect_stroke(pole, 1.5, Stroke::new(1.0_f32, Color32::from_black_alpha(160)));
    for x in [pole.left(), pole.right()] {
        let c = pos2(x, pole_y);
        p.circle_filled(c + vec2(0.0, 1.5), 6.0, Color32::from_black_alpha(120));
        p.circle_filled(c, 6.0, GOLD);
        p.circle_filled(c - vec2(1.5, 1.5), 2.2, GOLD_BRIGHT);
        p.circle_stroke(c, 6.0, Stroke::new(1.0_f32, Color32::from_rgb(0x5E, 0x44, 0x1C)));
    }
    for k in 0..5 {
        let x = g.left + 10.0 + (g.width() - 20.0) * k as f32 / 4.0;
        p.circle_stroke(pos2(x, pole_y + 3.0), 3.5, Stroke::new(1.5_f32, GOLD_DIM));
    }

    // Emblème du jeu dans un médaillon.
    let ey = g.top + height * 0.36;
    let center = at(0.5, ey);
    let r = 44.0;
    p.circle_filled(center + vec2(0.0, 2.0), r + 2.0, Color32::from_black_alpha(90));
    p.circle_filled(center, r, shade(base, 0.55));
    p.circle_stroke(center, r, Stroke::new(2.0_f32, gold));
    p.circle_stroke(center, r - 4.0, Stroke::new(1.0_f32, gold.gamma_multiply(0.45)));
    match look.icon {
        Some(t) => {
            let img = egui::Image::from_texture(egui::load::SizedTexture::from_handle(t));
            let tint = if look.faded { Color32::from_gray(185) } else { Color32::WHITE };
            img.tint(tint).paint_at(ui, Rect::from_center_size(center, vec2(r * 1.62, r * 1.62)));
        }
        None => {
            p.text(center, Align2::CENTER_CENTER, look.initial, title_font(r * 0.9), GOLD_BRIGHT);
        }
    }
    if let Some(hot) = look.seal {
        theme::wax_seal(p, center, 30.0, hot);
    }

    // Nom du jeu brodé sous l'emblème.
    let name_y = ey + r + 30.0;
    let line = at(0.5, name_y - 12.0);
    theme::paint_divider(p, line.x - 52.0, line.x + 52.0, line.y, gold.gamma_multiply(0.8), 3.5);
    let galley = theme::truncated(ui, look.name, heading_font(15.5), GOLD_BRIGHT, g.width() - 24.0);
    let pos = at(0.5, name_y) - vec2(galley.size().x / 2.0, 0.0);
    p.galley(pos + vec2(0.0, 1.5), galley.clone(), Color32::from_black_alpha(200));
    p.galley_with_override_text_color(pos, galley, if look.faded { mix(GOLD_BRIGHT, TEXT, 0.5) } else { GOLD_BRIGHT });
}

/// Point d'ancrage des étiquettes (« Installer », progression…) : sous le nom, sur le tissu.
pub fn badge_anchor(rect: Rect, hover: f32) -> Pos2 {
    let g = Geo::new(rect.translate(vec2(0.0, -4.0 * hover)));
    let height = g.tip - g.top;
    pos2(g.cx(), g.top + height * 0.36 + 44.0 + 84.0)
}

/// Centre de l'emblème (clic = jouer / installer).
pub fn emblem_center(rect: Rect, hover: f32) -> Pos2 {
    let g = Geo::new(rect.translate(vec2(0.0, -4.0 * hover)));
    pos2(g.cx(), g.top + (g.tip - g.top) * 0.36)
}
