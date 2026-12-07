//! Dragon sombre qui traverse la fenêtre de temps en temps, dans l'esprit de
//! Game of Thrones ou Skyrim : wyverne aux ailes membraneuses (les ailes sont
//! ses pattes avant), long cou, tête cornue, crête d'épines, queue en fouet,
//! battements d'ailes lents et un jet de flammes à mi-parcours.
//! Purement décoratif : il ne capte aucun clic.

use crate::theme::{GOLD, GOLD_BRIGHT, GOLD_DIM};
use eframe::egui::{self, pos2, vec2, Color32, Mesh, Painter, Pos2, Shape, Stroke};
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

/// Première apparition après le lancement (s).
const FIRST: f32 = 5.0;
/// Une traversée toutes les … (s).
const EVERY: f32 = 45.0;
/// Durée d'une traversée (s).
const FLIGHT: f32 = 10.0;
/// Taille (1.0 ≈ 170 px du museau au bout de la queue).
const SCALE: f32 = 0.9;
/// Marge hors écran au départ et à l'arrivée (px).
const MARGIN: f32 = 200.0;

/// Écailles du dos, du flanc, et pattes / aile lointaines.
const BACK: Color32 = Color32::from_rgb(0x3E, 0x0F, 0x0D);
const FLANK: Color32 = Color32::from_rgb(0x6E, 0x20, 0x17);
const SHADOW: Color32 = Color32::from_rgb(0x24, 0x09, 0x08);
const BELLY: Color32 = Color32::from_rgb(0x9A, 0x52, 0x26);
const BONE: Color32 = Color32::from_rgb(0xC8, 0xB2, 0x86);

type V = (f32, f32);

pub struct Dragon {
    start: Instant,
}

impl Dragon {
    pub fn new() -> Self {
        Dragon { start: Instant::now() }
    }

    /// Dessine le dragon s'il est en vol. `hidden` : une fenêtre est ouverte, il ne passe pas.
    pub fn show(&self, ctx: &egui::Context, hidden: bool) {
        let t = self.start.elapsed().as_secs_f32() - FIRST;
        if t < 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f32(-t));
            return;
        }
        let pass = (t / EVERY).floor() as usize;
        let local = t - pass as f32 * EVERY;
        if local > FLIGHT {
            ctx.request_repaint_after(Duration::from_secs_f32(EVERY - local));
            return;
        }
        ctx.request_repaint();
        if hidden {
            return;
        }

        // Alterne gauche→droite / droite→gauche, à une hauteur différente à chaque passage.
        let k = local / FLIGHT;
        let dir = if pass % 2 == 0 { 1.0 } else { -1.0 };
        let screen = ctx.screen_rect();
        let (x0, x1) = (screen.left() - MARGIN, screen.right() + MARGIN);
        let x = if dir > 0.0 { x0 + (x1 - x0) * k } else { x1 - (x1 - x0) * k };
        let lanes = [0.36, 0.58, 0.28, 0.48];
        let y = screen.top() + screen.height() * lanes[pass % lanes.len()] + (k * TAU * 1.2).sin() * 26.0;

        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("dragon")));
        draw(&painter, pos2(x, y), dir, local, k);
    }
}

/// Repère du dragon : x vers l'avant (le museau), y vers le bas ; retourné quand il vole vers la gauche.
#[derive(Clone, Copy)]
struct Frame {
    at: Pos2,
    dir: f32,
    s: f32,
}

impl Frame {
    fn p(&self, (x, y): V) -> Pos2 {
        self.at + vec2(x * self.dir * self.s, y * self.s)
    }
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn lerp(a: V, b: V, t: f32) -> V {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn lerp_color(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

/// Forme pleine en éventail depuis son centre (convexe ou en étoile).
fn fan(p: &Painter, f: Frame, pts: &[V], fill: Color32, rim: Stroke) {
    let n = pts.len() as f32;
    let c = pts.iter().fold((0.0, 0.0), |a, b| (a.0 + b.0 / n, a.1 + b.1 / n));
    let mut mesh = Mesh::default();
    mesh.colored_vertex(f.p(c), fill);
    for &q in pts {
        mesh.colored_vertex(f.p(q), fill);
    }
    let m = pts.len() as u32;
    for i in 0..m {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % m);
    }
    p.add(Shape::mesh(mesh));
    if rim.width > 0.0 {
        let mut v: Vec<Pos2> = pts.iter().map(|&q| f.p(q)).collect();
        v.push(v[0]);
        p.add(Shape::line(v, rim));
    }
}

/// Tangente et normale (vers le dos) en chaque point d'une colonne tracée de l'avant vers l'arrière.
fn normals(spine: &[V]) -> Vec<(V, V)> {
    let last = spine.len() - 1;
    (0..spine.len())
        .map(|i| {
            let (a, b) = (spine[i.saturating_sub(1)], spine[(i + 1).min(last)]);
            let (tx, ty) = (b.0 - a.0, b.1 - a.1);
            let l = (tx * tx + ty * ty).sqrt().max(1e-3);
            let t = (tx / l, ty / l);
            (t, (-t.1, t.0))
        })
        .collect()
}

/// Ruban d'épaisseur variable le long d'une colonne : dos sombre, flanc plus clair.
fn ribbon(p: &Painter, f: Frame, spine: &[V], width: &[f32], back: Color32, flank: Color32, rim: Stroke) {
    let nm = normals(spine);
    let mut mesh = Mesh::default();
    let (mut top, mut bot) = (Vec::new(), Vec::new());
    for (i, (&(x, y), &(_, n))) in spine.iter().zip(&nm).enumerate() {
        let h = width[i] * 0.5;
        let a = f.p((x + n.0 * h, y + n.1 * h));
        let b = f.p((x - n.0 * h, y - n.1 * h));
        mesh.colored_vertex(a, back);
        mesh.colored_vertex(b, flank);
        top.push(a);
        bot.push(b);
        if i > 0 {
            let k = (2 * i) as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
    }
    p.add(Shape::mesh(mesh));
    p.add(Shape::line(top, rim));
    p.add(Shape::line(bot, rim));
}

fn draw(p: &Painter, at: Pos2, dir: f32, time: f32, k: f32) {
    let s = SCALE;
    // Battements lents et puissants ; le corps se soulève à chaque abaissée.
    let phase = time * 4.0;
    let up = phase.sin() * 0.85 + 0.15;
    let f = Frame { at: at + vec2(0.0, phase.cos() * 3.0 * s), dir, s };
    let rim = Stroke::new(0.8_f32, rgba(0xC9, 0xA0, 0x4A, 150));

    // Jet de flammes vers le milieu de la traversée : la gueule s'ouvre, le feu jaillit.
    let breath = if (0.40..0.66).contains(&k) { ((k - 0.40) / 0.26 * PI).sin() } else { 0.0 };
    let open = breath * 0.4;
    let sway = (time * 1.7).sin();
    let hy = sway * 1.2;
    let h = |x: f32, y: f32| (x, y + hy);

    // Aile et patte lointaines, dans l'ombre.
    wing(p, f, (phase - 0.35).sin() * 0.85 + 0.15, (6.0, -3.0), true);
    leg(p, f, (5.0, -1.5), SHADOW, rim);

    // Colonne : cou en S, poitrail, puis queue en fouet qui ondule.
    let mut spine: Vec<V> = vec![
        (50.0, -15.5 + hy),
        (44.0, -13.0 + sway),
        (38.0, -8.5 + sway * 0.6),
        (32.0, -4.0 + sway * 0.3),
        (25.0, -1.0),
        (16.0, 1.0),
        (6.0, 2.0),
        (-4.0, 1.5),
        (-13.0, 0.5),
    ];
    let mut width = vec![5.0, 5.5, 6.5, 8.0, 10.5, 12.0, 12.0, 10.5, 8.5];
    let body_len = spine.len();
    let n = 18;
    for i in 1..=n {
        let fi = i as f32 / n as f32;
        spine.push((-13.0 - fi * 82.0, 0.5 + fi * 4.0 + (time * 2.4 - fi * 5.0).sin() * fi * 9.0));
        width.push(8.5 * (1.0 - fi).powf(1.3) + 0.8);
    }
    ribbon(p, f, &spine, &width, BACK, FLANK, rim);
    let nm = normals(&spine);

    // Plaques ventrales du cou et du ventre.
    let belly = Stroke::new(1.1 * s, BELLY);
    for i in 0..body_len + 3 {
        for j in 0..3 {
            let t = j as f32 / 3.0;
            let (c, wd) = (lerp(spine[i], spine[i + 1], t), width[i] + (width[i + 1] - width[i]) * t);
            let nn = lerp(nm[i].1, nm[i + 1].1, t);
            let a = (c.0 - nn.0 * wd * 0.12, c.1 - nn.1 * wd * 0.12);
            let b = (c.0 - nn.0 * wd * 0.46, c.1 - nn.1 * wd * 0.46);
            p.line_segment([f.p(a), f.p(b)], belly);
        }
    }

    // Crête d'épines du cou jusqu'au bout de la queue, couchées vers l'arrière.
    for i in 0..spine.len() - 2 {
        let ((x, y), (t, nn)) = (spine[i], nm[i]);
        let hw = width[i] * 0.5;
        let size = width[i] * 0.32 + 1.4;
        let base = (x + nn.0 * hw * 0.8, y + nn.1 * hw * 0.8);
        let tip = (base.0 + nn.0 * size + t.0 * size * 0.9, base.1 + nn.1 * size + t.1 * size * 0.9);
        let a = (base.0 - t.0 * size * 0.5, base.1 - t.1 * size * 0.5);
        let b = (base.0 + t.0 * size * 0.5, base.1 + t.1 * size * 0.5);
        fan(p, f, &[a, tip, b], SHADOW, Stroke::NONE);
    }

    // Pointe de queue en fer de lance.
    let (end, (t, nn)) = (*spine.last().unwrap(), *nm.last().unwrap());
    let at_ = |a: f32, b: f32| (end.0 + t.0 * a + nn.0 * b, end.1 + t.1 * a + nn.1 * b);
    fan(p, f, &[at_(-1.5, 0.0), at_(2.0, 3.5), at_(8.0, 0.0), at_(2.0, -3.5)], SHADOW, rim);

    // Patte arrière proche, repliée sous le ventre.
    leg(p, f, (0.0, 0.0), BACK, rim);

    // Tête : gueule (rougeoyante quand elle s'ouvre), mâchoire, crâne, cornes.
    let hinge = (52.0, -12.5);
    let (c, sn) = (open.cos(), open.sin());
    let jaw: Vec<V> = [(51.0, -13.0), (73.0, -13.0), (72.0, -11.0), (60.0, -9.8), (52.0, -10.2)]
        .iter()
        .map(|&(x, y)| {
            let (dx, dy) = (x - hinge.0, y - hinge.1);
            h(hinge.0 + dx * c - dy * sn, hinge.1 + dx * sn + dy * c)
        })
        .collect();
    if breath > 0.0 {
        let glow = rgba(255, 140, 40, (230.0 * breath) as u8);
        fan(p, f, &[h(hinge.0, hinge.1), h(75.0, -13.0), jaw[1], jaw[2]], glow, Stroke::NONE);
        for x in [61.0, 65.0, 69.0] {
            fan(p, f, &[h(x, -13.0), h(x + 1.3, -13.0), h(x + 0.6, -11.2)], BONE, Stroke::NONE);
        }
    }
    fan(p, f, &jaw, FLANK, rim);
    let skull: Vec<V> = [
        (47.0, -18.0),
        (53.0, -21.5),
        (61.0, -20.5),
        (70.0, -17.8),
        (76.0, -16.0),
        (77.5, -14.0),
        (74.0, -12.8),
        (58.0, -12.6),
        (49.0, -13.2),
    ]
    .iter()
    .map(|&(x, y)| h(x, y))
    .collect();
    fan(p, f, &skull, BACK, rim);
    let horn_rim = Stroke::new(0.7_f32, GOLD_DIM);
    for horn in [
        [(50.0, -19.5), (54.0, -21.0), (33.0, -30.0)],
        [(48.0, -17.0), (51.0, -18.5), (35.0, -22.0)],
        [(49.0, -13.8), (53.0, -13.2), (42.0, -8.5)],
        [(59.5, -20.6), (62.5, -20.1), (56.0, -24.0)],
        [(70.5, -17.6), (73.0, -16.8), (71.5, -20.2)],
    ] {
        fan(p, f, &horn.map(|(x, y)| h(x, y)), BONE, horn_rim);
    }
    p.line_segment([f.p(h(59.5, -19.6)), f.p(h(68.0, -18.2))], Stroke::new(1.4 * s, SHADOW));
    p.circle_filled(f.p(h(75.2, -15.0)), 0.7 * s, SHADOW);
    // Œil de braise, fente verticale ; il flamboie quand le dragon crache.
    if breath > 0.0 {
        p.circle_filled(f.p(h(64.5, -17.0)), 3.5 * s, rgba(255, 170, 60, (90.0 * breath) as u8));
    }
    p.circle_filled(f.p(h(64.5, -17.0)), 1.5 * s, GOLD_BRIGHT);
    p.line_segment([f.p(h(64.5, -18.2)), f.p(h(64.5, -15.8))], Stroke::new(0.6 * s, SHADOW));

    // Aile proche, par-dessus le dos.
    wing(p, f, up, (0.0, 0.0), false);

    if breath > 0.0 {
        fire(p, f, h(76.5, -12.6 + open * 3.0), time, breath);
    }
}

/// Aile de wyverne : bras (épaule → coude → poignet), quatre doigts osseux en éventail
/// et une membrane festonnée tendue jusqu'à la hanche. `up` : -1 aile basse, 1 aile haute.
fn wing(p: &Painter, f: Frame, up: f32, off: V, far: bool) {
    let o = |x: f32, y: f32| (x + off.0, y + off.1);
    let sh = o(26.0, -3.0);
    let el = (sh.0 - 7.0, sh.1 - 16.0 * up - 2.0);
    let wr = (el.0 + 13.0, el.1 - 17.0 * up - 3.0);
    let tips = [
        (wr.0 - 24.0, wr.1 - 36.0 * up - 6.0),
        (wr.0 - 46.0, wr.1 - 28.0 * up - 4.0),
        (wr.0 - 60.0, wr.1 - 16.0 * up - 1.0),
        (wr.0 - 63.0, wr.1 - 4.0 * up + 3.0),
    ];
    let root = o(-14.0, 0.0);

    // Bord de fuite festonné : chaque creux est tiré vers le poignet.
    let mut edge = Vec::new();
    for i in 0..tips.len() {
        let next = if i + 1 < tips.len() { tips[i + 1] } else { root };
        edge.push(tips[i]);
        edge.push(lerp(lerp(tips[i], next, 0.5), wr, if i + 1 < tips.len() { 0.2 } else { 0.24 }));
    }
    edge.push(root);

    let (inner, outer, bone) = if far {
        (rgba(0x22, 0x07, 0x07, 250), rgba(0x52, 0x16, 0x10, 235), SHADOW)
    } else {
        (rgba(0x40, 0x0E, 0x0C, 245), rgba(0x94, 0x2A, 0x1C, 215), Color32::from_rgb(0x2E, 0x0B, 0x0A))
    };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(f.p(wr), inner);
    for &q in &edge {
        mesh.colored_vertex(f.p(q), outer);
    }
    for i in 1..edge.len() as u32 {
        mesh.add_triangle(0, i, i + 1);
    }
    // Membrane entre le bras et le flanc, et devant le bras.
    let base = mesh.vertices.len() as u32;
    for q in [wr, root, el, sh] {
        mesh.colored_vertex(f.p(q), inner);
    }
    mesh.add_triangle(base, base + 1, base + 2);
    mesh.add_triangle(base + 2, base + 1, base + 3);
    mesh.add_triangle(base + 3, base + 2, base);
    p.add(Shape::mesh(mesh));

    let edge_rim = Stroke::new(0.8_f32, if far { rgba(0x7A, 0x5E, 0x2E, 120) } else { rgba(0xC9, 0xA0, 0x4A, 170) });
    p.add(Shape::line(edge.iter().map(|&q| f.p(q)).collect(), edge_rim));

    // Os : bras épais, doigts plus fins ; bord d'attaque doré sur l'aile proche.
    let s = f.s;
    for (i, &t) in tips.iter().enumerate() {
        p.line_segment([f.p(wr), f.p(t)], Stroke::new((1.6 - i as f32 * 0.2) * s, bone));
    }
    p.line_segment([f.p(sh), f.p(el)], Stroke::new(3.4 * s, bone));
    p.line_segment([f.p(el), f.p(wr)], Stroke::new(2.8 * s, bone));
    if !far {
        let lead = Stroke::new(0.9_f32, GOLD);
        p.add(Shape::line(vec![f.p(sh), f.p(wr), f.p(tips[0])], lead));
    }
    // Griffe du pouce au poignet.
    fan(p, f, &[(wr.0, wr.1 - 1.0), (wr.0 + 1.0, wr.1 + 1.2), (wr.0 + 5.0, wr.1 - 1.8)], BONE, Stroke::NONE);
}

/// Patte arrière repliée vers l'arrière pendant le vol, griffes claires.
fn leg(p: &Painter, f: Frame, off: V, col: Color32, rim: Stroke) {
    let o = |x: f32, y: f32| (x + off.0, y + off.1);
    let pts = [o(-2.0, 3.0), o(2.0, 9.0), o(-6.0, 13.0), o(-13.0, 14.0)];
    ribbon(p, f, &pts, &[8.0, 5.0, 3.2, 2.0], col, col, rim);
    let foot = pts[3];
    for (dx, dy) in [(-4.0, 1.5), (-5.0, -0.2), (-3.5, -1.8)] {
        p.line_segment([f.p(foot), f.p((foot.0 + dx, foot.1 + dy))], Stroke::new(1.1 * f.s, BONE));
    }
}

/// Flammes en cône depuis la gueule : cœur blanc-jaune, puis orange, puis rouge qui s'éteint.
fn fire(p: &Painter, f: Frame, mouth: V, time: f32, breath: f32) {
    let n = 28;
    let mut parts: Vec<(f32, usize)> = (0..n).map(|j| (((time * 2.6) + j as f32 / n as f32).fract(), j)).collect();
    parts.sort_by(|a, b| b.0.total_cmp(&a.0));
    let reach = 95.0 * breath.sqrt();
    let (core, mid, ember) = ((255.0, 245.0, 190.0), (255.0, 165.0, 40.0), (150.0, 30.0, 10.0));
    for (u, j) in parts {
        let d = u * reach;
        let wob = (time * 17.0 + j as f32 * 1.7).sin() * u * 5.5;
        let c = (mouth.0 + d, mouth.1 + d * 0.15 + wob);
        let (r, g, b) = if u < 0.35 { lerp_color(core, mid, u / 0.35) } else { lerp_color(mid, ember, (u - 0.35) / 0.65) };
        let alpha = ((1.0 - u).powf(0.8) * 235.0 * breath) as u8;
        p.circle_filled(f.p(c), (1.2 + u * 8.5) * f.s, rgba(r as u8, g as u8, b as u8, alpha));
    }
    p.circle_filled(f.p(mouth), 6.0 * f.s, rgba(255, 180, 60, (70.0 * breath) as u8));
}
