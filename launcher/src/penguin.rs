//! Petit manchot chevalier, furieux, qui accueille le joueur à l'ouverture de
//! Winton : il arrive en se dandinant, tape du pied, brandit son épée en
//! soufflant de la fumée par les narines, puis s'efface. Une seule fois par
//! lancement. Purement décoratif : il ne capte aucun clic.

use eframe::egui::{self, pos2, vec2, Color32, Mesh, Painter, Pos2, Shape, Stroke};
use std::f32::consts::PI;
use std::time::Instant;

/// Délai avant son entrée (s).
const DELAY: f32 = 0.4;
/// Durée totale de l'apparition (s).
const TOTAL: f32 = 3.2;
/// Taille (1.0 ≈ 240 px de haut).
const SCALE: f32 = 0.7;

const NAVY: Color32 = Color32::from_rgb(0x24, 0x3A, 0x6B);
const BELLY: Color32 = Color32::from_rgb(0xC9, 0xD6, 0xE6);
const ORANGE: Color32 = Color32::from_rgb(0xE0, 0x8A, 0x1E);
const BEAK: Color32 = Color32::from_rgb(0xF0, 0xA0, 0x20);
const BEAK_RIM: Color32 = Color32::from_rgb(0xB8, 0x6E, 0x10);
const MAIL: Color32 = Color32::from_rgb(0x8C, 0x8F, 0x96);
const IRON: Color32 = Color32::from_rgb(0x9A, 0xA0, 0xA8);
const IRON_DARK: Color32 = Color32::from_rgb(0x5D, 0x60, 0x67);
const IRON_MID: Color32 = Color32::from_rgb(0x7D, 0x83, 0x8B);
const STEEL: Color32 = Color32::from_rgb(0xD8, 0xDD, 0xE3);
const LEATHER: Color32 = Color32::from_rgb(0x5A, 0x3A, 0x1C);
const GOLD: Color32 = Color32::from_rgb(0xD4, 0xA8, 0x3A);
const RED: Color32 = Color32::from_rgb(0x7A, 0x2A, 0x1E);
const PLUME: Color32 = Color32::from_rgb(0xB8, 0x32, 0x1F);
const INK: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
const SMOKE: Color32 = Color32::from_rgb(0xCF, 0xCF, 0xCF);

type V = (f32, f32);

pub struct Penguin {
    start: Instant,
}

impl Penguin {
    pub fn new() -> Self {
        Penguin { start: Instant::now() }
    }

    /// Dessine le manchot pendant son apparition. `hidden` : une fenêtre est ouverte, il ne se montre pas.
    pub fn show(&self, ctx: &egui::Context, hidden: bool) {
        let t = self.start.elapsed().as_secs_f32() - DELAY;
        if t > TOTAL {
            return;
        }
        ctx.request_repaint();
        if t < 0.0 || hidden {
            return;
        }

        let screen = ctx.screen_rect();
        let k = t / TOTAL;
        let center = screen.center().x;
        let start_x = screen.left() - 160.0;

        // Entrée (0 → 30 %) en se dandinant, pause, puis sortie en rétrécissant (70 → 100 %).
        let (x, hop, scale, alpha, sink) = if k < 0.3 {
            let e = ease(k / 0.3);
            let waddle = ((k / 0.3) * PI * 6.0).sin().abs() * 6.0;
            (start_x + (center - start_x) * e, -waddle, 1.0, 1.0, 0.0)
        } else if k < 0.7 {
            // Tape du pied : 4 petits bonds de 0,25 s à partir de 1,1 s.
            let hop = if (1.1..2.1).contains(&t) { -10.0 * (((t - 1.1) / 0.25) * PI).sin().abs() } else { 0.0 };
            (center, hop, 1.0, 1.0, 0.0)
        } else {
            let e = (k - 0.7) / 0.3;
            (center, 0.0, 1.0 - 0.4 * e, 1.0 - e, 40.0 * e)
        };

        // Bras : brandit l'épée entre 1,1 et 2,0 s.
        let arm = {
            let a = ((t - 1.1) / 0.9).clamp(0.0, 1.0);
            let w = if a < 0.4 { ease(a / 0.4) } else if a < 0.7 { 1.0 } else { 1.0 - ease((a - 0.7) / 0.3) };
            -55f32.to_radians() * w
        };
        // Fumée des narines entre 1,2 et 2,4 s.
        let smoke = {
            let a = (t - 1.2) / 1.2;
            if (0.0..1.0).contains(&a) {
                let op = if a < 0.3 { a / 0.3 * 0.9 } else { 0.9 * (1.0 - (a - 0.3) / 0.7) };
                Some((op, -40.0 * a))
            } else {
                None
            }
        };

        let s = SCALE * scale;
        let feet = pos2(x, screen.center().y + 120.0 + sink);
        let f = F { o: feet + vec2(0.0, hop * SCALE), s, alpha };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("manchot")));
        draw(&painter, f, arm, smoke);
    }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Repère du dessin : coordonnées 200 × 240, (100, 240) posé sur `o` (entre les pieds).
#[derive(Clone, Copy)]
struct F {
    o: Pos2,
    s: f32,
    alpha: f32,
}

impl F {
    fn p(&self, (x, y): V) -> Pos2 {
        self.o + vec2((x - 100.0) * self.s, (y - 240.0) * self.s)
    }
    fn c(&self, c: Color32) -> Color32 {
        c.gamma_multiply(self.alpha)
    }
}

fn rot((x, y): V, (cx, cy): V, a: f32) -> V {
    let (sn, cs) = a.sin_cos();
    let (dx, dy) = (x - cx, y - cy);
    (cx + dx * cs - dy * sn, cy + dx * sn + dy * cs)
}

fn ellipse(c: V, rx: f32, ry: f32, tilt: f32) -> Vec<V> {
    (0..40)
        .map(|i| {
            let a = i as f32 / 40.0 * 2.0 * PI;
            rot((c.0 + rx * a.cos(), c.1 + ry * a.sin()), c, tilt)
        })
        .collect()
}

/// Bézier quadratique échantillonnée (extrémités comprises).
fn qb(a: V, c: V, b: V, n: usize) -> Vec<V> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            (u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1)
        })
        .collect()
}

/// Forme pleine en éventail depuis son centre (convexe ou en étoile).
fn fill(p: &Painter, f: F, pts: &[V], color: Color32) {
    let n = pts.len() as f32;
    let c = pts.iter().fold((0.0, 0.0), |a, b| (a.0 + b.0 / n, a.1 + b.1 / n));
    let col = f.c(color);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(f.p(c), col);
    for &q in pts {
        mesh.colored_vertex(f.p(q), col);
    }
    let m = pts.len() as u32;
    for i in 0..m {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % m);
    }
    p.add(Shape::mesh(mesh));
}

/// Bande pleine entre deux courbes de même longueur.
fn strip(p: &Painter, f: F, a: &[V], b: &[V], color: Color32) {
    let col = f.c(color);
    let mut mesh = Mesh::default();
    for (&u, &v) in a.iter().zip(b) {
        mesh.colored_vertex(f.p(u), col);
        mesh.colored_vertex(f.p(v), col);
    }
    for i in 0..a.len().min(b.len()).saturating_sub(1) as u32 {
        let j = i * 2;
        mesh.add_triangle(j, j + 1, j + 2);
        mesh.add_triangle(j + 1, j + 3, j + 2);
    }
    p.add(Shape::mesh(mesh));
}

fn rect(p: &Painter, f: F, (x, y): V, w: f32, h: f32, color: Color32) {
    fill(p, f, &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], color);
}

fn line(p: &Painter, f: F, pts: &[V], width: f32, color: Color32) {
    let pts: Vec<Pos2> = pts.iter().map(|&q| f.p(q)).collect();
    p.add(Shape::line(pts, Stroke::new(width * f.s, f.c(color))));
}

fn dot(p: &Painter, f: F, c: V, r: f32, color: Color32) {
    p.circle_filled(f.p(c), r * f.s, f.c(color));
}

fn draw(p: &Painter, f: F, arm: f32, smoke: Option<(f32, f32)>) {
    // Pieds.
    fill(p, f, &ellipse((78.0, 226.0), 20.0, 8.0, 0.0), ORANGE);
    fill(p, f, &ellipse((122.0, 226.0), 20.0, 8.0, 0.0), ORANGE);
    // Corps et ventre.
    fill(p, f, &ellipse((100.0, 160.0), 62.0, 68.0, 0.0), NAVY);
    fill(p, f, &ellipse((100.0, 170.0), 42.0, 52.0, 0.0), BELLY);
    // Cotte de mailles.
    let top = qb((58.0, 175.0), (100.0, 200.0), (142.0, 175.0), 20);
    let bottom = qb((60.0, 205.0), (100.0, 228.0), (140.0, 205.0), 20);
    strip(p, f, &top, &bottom, MAIL);
    for (a, c, b) in [((62.0, 185.0), (100.0, 207.0), (138.0, 185.0)), ((63.0, 196.0), (100.0, 217.0), (137.0, 196.0))] {
        let pts: Vec<Pos2> = qb(a, c, b, 20).iter().map(|&q| f.p(q)).collect();
        p.extend(Shape::dashed_line(&pts, Stroke::new(2.0 * f.s, f.c(IRON_DARK)), 3.0 * f.s, 3.0 * f.s));
    }
    // Ceinture et boucle.
    rect(p, f, (60.0, 170.0), 80.0, 9.0, LEATHER);
    rect(p, f, (94.0, 168.0), 12.0, 13.0, GOLD);
    // Bouclier frappé d'un W.
    let mut shield = vec![(30.0, 150.0), (70.0, 150.0), (70.0, 174.0)];
    shield.extend(qb((70.0, 174.0), (50.0, 200.0), (30.0, 174.0), 12).into_iter().skip(1));
    fill(p, f, &shield, RED);
    let outline: Vec<Pos2> = shield.iter().map(|&q| f.p(q)).collect();
    p.add(Shape::closed_line(outline, Stroke::new(3.0 * f.s, f.c(GOLD))));
    line(p, f, &[(38.0, 160.0), (44.0, 178.0), (50.0, 166.0), (56.0, 178.0), (62.0, 160.0)], 3.0, GOLD);

    // Tête et visage.
    dot(p, f, (100.0, 82.0), 50.0, NAVY);
    fill(p, f, &ellipse((100.0, 96.0), 34.0, 26.0, 0.0), BELLY);
    // Heaume (calotte), nasal, rivets, cabosse.
    let arc = |rx: f32, ry: f32| -> Vec<V> {
        (0..=24).map(|i| {
            let a = PI + i as f32 / 24.0 * PI;
            (100.0 + rx * a.cos(), 82.0 + ry * a.sin())
        }).collect()
    };
    strip(p, f, &arc(50.0, 54.0), &arc(38.0, 34.0), IRON);
    line(p, f, &arc(50.0, 54.0), 2.0, IRON_DARK);
    rect(p, f, (96.0, 28.0), 8.0, 54.0, IRON_MID);
    dot(p, f, (58.0, 78.0), 3.0, IRON_DARK);
    dot(p, f, (142.0, 78.0), 3.0, IRON_DARK);
    line(p, f, &[(70.0, 42.0), (76.0, 46.0)], 2.0, IRON_DARK);
    // Plumet.
    strip(p, f, &qb((100.0, 30.0), (90.0, 0.0), (120.0, 2.0), 14), &qb((112.0, 30.0), (104.0, 12.0), (120.0, 2.0), 14), PLUME);
    // Yeux en colère.
    fill(p, f, &ellipse((82.0, 90.0), 8.0, 9.0, 0.0), Color32::WHITE);
    fill(p, f, &ellipse((118.0, 90.0), 8.0, 9.0, 0.0), Color32::WHITE);
    dot(p, f, (84.0, 92.0), 4.5, INK);
    dot(p, f, (116.0, 92.0), 4.5, INK);
    for (a, b) in [((70.0, 76.0), (94.0, 86.0)), ((130.0, 76.0), (106.0, 86.0))] {
        line(p, f, &[a, b], 6.0, INK);
        dot(p, f, a, 3.0, INK);
        dot(p, f, b, 3.0, INK);
    }
    // Bec.
    let mut beak = qb((88.0, 102.0), (100.0, 96.0), (112.0, 102.0), 10);
    beak.extend(qb((112.0, 102.0), (100.0, 118.0), (88.0, 102.0), 10).into_iter().skip(1));
    beak.pop();
    fill(p, f, &beak, BEAK);
    let rim: Vec<Pos2> = beak.iter().map(|&q| f.p(q)).collect();
    p.add(Shape::closed_line(rim, Stroke::new(1.5 * f.s, f.c(BEAK_RIM))));
    // Fumée des narines.
    if let Some((op, dy)) = smoke {
        let col = SMOKE.gamma_multiply(op);
        for (c, r) in [((86.0, 96.0), 5.0), ((80.0, 88.0), 7.0), ((114.0, 96.0), 5.0), ((120.0, 88.0), 7.0)] {
            dot(p, f, (c.0, c.1 + dy), r, col);
        }
    }

    // Bras droit et épée, tournés autour de l'épaule.
    let pivot = (150.0, 150.0);
    let r = |pts: Vec<V>| -> Vec<V> { pts.into_iter().map(|q| rot(q, pivot, arm)).collect() };
    let box_ = |x: f32, y: f32, w: f32, h: f32| vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    fill(p, f, &r(ellipse((156.0, 158.0), 12.0, 24.0, -20f32.to_radians())), NAVY);
    let blade = r(box_(160.0, 88.0, 7.0, 62.0));
    fill(p, f, &blade, STEEL);
    let edge: Vec<Pos2> = blade.iter().map(|&q| f.p(q)).collect();
    p.add(Shape::closed_line(edge, Stroke::new(1.0 * f.s, f.c(IRON_MID))));
    fill(p, f, &r(vec![(160.0, 88.0), (163.5, 76.0), (167.0, 88.0)]), STEEL);
    fill(p, f, &r(box_(152.0, 148.0, 23.0, 6.0)), GOLD);
    fill(p, f, &r(box_(160.0, 154.0, 7.0, 14.0)), LEATHER);
}
