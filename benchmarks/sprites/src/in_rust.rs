//! The painter in Rust, from the way that most people would write it to one that is built around the work. painter.cpp
//! has the same in C++.
use crate::{Draw, GROUPS, IMAGES, Instance, LAYERS, Painter, Sprite, View};

#[derive(Default)]
pub struct Picture {
    instances: Vec<Instance>,
    draws: Vec<Draw>,
}
/// One way to fill a picture.
pub trait Way {
    fn load(&mut self, _sprites: &[Sprite]) {}
    /// Nothing comes back if somebody who is seen has an image that is not there. Everybody looks for that first, so the
    /// picture before is still there then, as in Juke.
    fn paint(&mut self, sprites: &[Sprite], view: &View, to: &mut Picture) -> Option<()>;
}
#[derive(Default)]
pub struct InRust<W> {
    way: W,
    picture: Picture,
}
impl<W: Way> Painter for InRust<W> {
    fn load(&mut self, sprites: &[Sprite]) {
        self.way.load(sprites)
    }
    fn draw(&mut self, sprites: &[Sprite], view: &View) -> bool {
        self.way.paint(sprites, view, &mut self.picture).is_some()
    }
    fn pack(&self, to: &mut [Instance]) -> usize {
        to[..self.picture.instances.len()].copy_from_slice(&self.picture.instances);
        self.picture.instances.len()
    }
    fn draws(&self) -> Vec<Draw> {
        self.picture.draws.clone()
    }
}

/// The way most people would write it: pick, sort, and write down.
pub fn plain(sprites: &[Sprite], view: &View) -> Option<(Vec<Instance>, Vec<Draw>)> {
    let mut seen: Vec<&Sprite> = sprites.iter().filter(|s| view.sees(s)).collect();
    if !seen.iter().all(|s| s.has_image()) {
        return None;
    }
    seen.sort_by_key(|s| (s.layer, s.image));
    let mut draws: Vec<Draw> = vec![];
    for (i, s) in seen.iter().enumerate() {
        match draws.last_mut() {
            Some(d) if (d.layer, d.image) == (s.layer, s.image) => d.count += 1,
            _ => draws.push(Draw { layer: s.layer, image: s.image, first: i as u32, count: 1 }),
        }
    }
    Some((seen.iter().map(|s| s.instance()).collect(), draws))
}
#[derive(Default)]
pub struct Plain;
impl Way for Plain {
    fn paint(&mut self, sprites: &[Sprite], view: &View, to: &mut Picture) -> Option<()> {
        (to.instances, to.draws) = plain(sprites, view)?;
        Some(())
    }
}

/// Turns how many there are of each group into where each group begins, and says what has to be drawn.
fn orders(starts: &mut [u32], draws: &mut Vec<Draw>) {
    draws.clear();
    for g in 0..GROUPS {
        let count = starts[g + 1];
        if count > 0 {
            draws.push(Draw { layer: g as u32 / IMAGES, image: g as u32 % IMAGES, first: starts[g], count })
        }
        starts[g + 1] += starts[g]
    }
}
/// Written for speed, with structs: count how many there are of each group, and put everyone where it belongs. All
/// memory is kept from one picture to the next.
#[derive(Default)]
pub struct Tuned {
    seen: Vec<u32>,
    starts: Vec<u32>,
}
impl Way for Tuned {
    fn paint(&mut self, sprites: &[Sprite], view: &View, to: &mut Picture) -> Option<()> {
        self.seen.clear();
        self.starts.clear();
        self.starts.resize(GROUPS + 1, 0);
        for (i, s) in sprites.iter().enumerate() {
            if view.sees(s) {
                if !s.has_image() {
                    return None;
                }
                self.seen.push(i as u32);
                self.starts[s.group() + 1] += 1
            }
        }
        orders(&mut self.starts, &mut to.draws);
        to.instances.resize(self.seen.len(), Instance::default());
        for &i in &self.seen {
            let s = &sprites[i as usize];
            let at = &mut self.starts[s.group()];
            to.instances[*at as usize] = s.instance();
            *at += 1
        }
        Some(())
    }
}

/// Tests many at once, without a jump, so that the compiler can do several of them in one go.
fn look(view: &View, x: &[f32], y: &[f32], reach: &[f32], seen: &mut [bool]) {
    let (n, view) = (seen.len(), *view);
    let (x, y, reach) = (&x[..n], &y[..n], &reach[..n]);
    for i in 0..n {
        seen[i] = (x[i] + reach[i] > view.left)
            & (x[i] - reach[i] < view.right)
            & (y[i] + reach[i] > view.bottom)
            & (y[i] - reach[i] < view.top)
    }
}
/// The same without a jump for each sprite. The four numbers of the test are taken out of the structs, 512 at a time, so
/// that several sprites are tested at once.
#[derive(Default)]
pub struct Blocks {
    seen: Vec<u32>,
    starts: Vec<u32>,
}
impl Way for Blocks {
    fn paint(&mut self, sprites: &[Sprite], view: &View, to: &mut Picture) -> Option<()> {
        const BLOCK: usize = 512;
        let (mut x, mut y, mut reach, mut seen) = ([0.0; BLOCK], [0.0; BLOCK], [0.0; BLOCK], [false; BLOCK]);
        self.seen.resize(sprites.len() + 1, 0);
        self.starts.clear();
        self.starts.resize(GROUPS + 1, 0);
        let mut many = 0;
        for (b, some) in sprites.chunks(BLOCK).enumerate() {
            for (i, s) in some.iter().enumerate() {
                (x[i], y[i], reach[i]) = (s.x, s.y, s.reach())
            }
            look(view, &x, &y, &reach, &mut seen[..some.len()]);
            let before = many;
            for (i, seen) in seen[..some.len()].iter().enumerate() {
                self.seen[many] = (b * BLOCK + i) as u32;
                many += *seen as usize
            }
            for &i in &self.seen[before..many] {
                let s = &sprites[i as usize];
                if !s.has_image() {
                    return None;
                }
                self.starts[s.group() + 1] += 1
            }
        }
        orders(&mut self.starts, &mut to.draws);
        to.instances.resize(many, Instance::default());
        for &i in &self.seen[..many] {
            let s = &sprites[i as usize];
            let at = &mut self.starts[s.group()];
            to.instances[*at as usize] = s.instance();
            *at += 1
        }
        Some(())
    }
}

/// Built around the work: what is looked at together lies together. The numbers of the test have an array each, and what
/// the graphics card reads is ready as whole rows. For that, the sprites have to be handed over.
#[derive(Default)]
pub struct Fast {
    x: Vec<f32>,
    y: Vec<f32>,
    reach: Vec<f32>,
    /// `GROUPS` stands for an image that is not there.
    group: Vec<u16>,
    rows: Vec<Instance>,
    in_view: Vec<bool>,
    seen: Vec<u32>,
    starts: Vec<u32>,
}
impl Way for Fast {
    fn load(&mut self, sprites: &[Sprite]) {
        let n = sprites.len();
        self.x.resize(n, 0.0);
        self.y.resize(n, 0.0);
        self.reach.resize(n, 0.0);
        self.group.resize(n, 0);
        self.rows.resize(n, Instance::default());
        let (x, y, reach) = (&mut self.x[..n], &mut self.y[..n], &mut self.reach[..n]);
        let (group, rows) = (&mut self.group[..n], &mut self.rows[..n]);
        for (i, s) in sprites.iter().enumerate() {
            (x[i], y[i], reach[i]) = (s.x, s.y, s.reach());
            group[i] = if s.has_image() { s.group() } else { GROUPS } as u16;
            rows[i] = s.instance()
        }
    }
    fn paint(&mut self, _: &[Sprite], view: &View, to: &mut Picture) -> Option<()> {
        let n = self.x.len();
        self.in_view.resize(n, false);
        self.seen.resize(n + 1, 0);
        self.starts.clear();
        self.starts.resize(GROUPS + 1, 0);
        look(view, &self.x, &self.y, &self.reach, &mut self.in_view);
        let mut many = 0;
        for (i, seen) in self.in_view.iter().enumerate() {
            self.seen[many] = i as u32;
            many += *seen as usize
        }
        for &i in &self.seen[..many] {
            *self.starts.get_mut(self.group[i as usize] as usize + 1)? += 1
        }
        orders(&mut self.starts, &mut to.draws);
        to.instances.resize(many, Instance::default());
        for &i in &self.seen[..many] {
            let at = &mut self.starts[self.group[i as usize] as usize];
            to.instances[*at as usize] = self.rows[i as usize];
            *at += 1
        }
        Some(())
    }
}

/// What the graphics card reads, with an array for each field, in the same order as in `Instance`.
pub type Split = [Vec<f32>; 8];
/// One array of sprites to eight arrays, in one pass.
pub fn split(sprites: &[Sprite], to: &mut Split) {
    let n = sprites.len();
    let [x, y, half_width, half_height, turn, cell_x, cell_y, tint] = to.each_mut().map(|c| {
        c.resize(n, 0.0);
        &mut c[..n]
    });
    for (i, s) in sprites.iter().enumerate() {
        x[i] = s.x;
        y[i] = s.y;
        half_width[i] = s.half_width;
        half_height[i] = s.half_height;
        turn[i] = s.turn;
        cell_x[i] = s.cell_x;
        cell_y[i] = s.cell_y;
        tint[i] = s.tint
    }
}
/// Eight arrays to one, for a graphics card that reads whole instances.
pub fn interleave(from: [&[f32]; 8], to: &mut [Instance]) -> usize {
    let n = from[0].len();
    let [x, y, half_width, half_height, turn, cell_x, cell_y, tint] = from.map(|c| &c[..n]);
    for (i, to) in to[..n].iter_mut().enumerate() {
        *to = Instance {
            x: x[i],
            y: y[i],
            half_width: half_width[i],
            half_height: half_height[i],
            turn: turn[i],
            cell_x: cell_x[i],
            cell_y: cell_y[i],
            tint: tint[i],
        }
    }
    n
}
/// `Tuned` once more, with an array for each field, going in and coming out. That is how Juke keeps things, so this shows
/// what the layout costs and what the language costs.
#[derive(Default)]
pub struct Columns {
    sprites: Split,
    layer: Vec<u32>,
    image: Vec<u32>,
    seen: Vec<u32>,
    starts: Vec<u32>,
    out: Split,
    draws: Vec<Draw>,
}
impl Columns {
    pub fn find(&mut self, view: &View) -> Option<()> {
        self.seen.clear();
        self.starts.clear();
        self.starts.resize(GROUPS + 1, 0);
        let n = self.layer.len();
        let [x, y, w, h, ..] = self.sprites.each_ref().map(|c| &c[..n]);
        let (layer, image) = (&self.layer[..n], &self.image[..n]);
        for i in 0..n {
            let reach = w[i] + h[i];
            if x[i] + reach > view.left
                && x[i] - reach < view.right
                && y[i] + reach > view.bottom
                && y[i] - reach < view.top
            {
                if layer[i] >= LAYERS || image[i] >= IMAGES {
                    return None;
                }
                self.seen.push(i as u32);
                self.starts[(layer[i] * IMAGES + image[i]) as usize + 1] += 1
            }
        }
        Some(())
    }
    pub fn write(&mut self) {
        orders(&mut self.starts, &mut self.draws);
        let (n, m) = (self.layer.len(), self.seen.len());
        let from = self.sprites.each_ref().map(|c| &c[..n]);
        let to = self.out.each_mut().map(|c| {
            c.clear();
            c.resize(m, 0.0);
            &mut c[..m]
        });
        let (layer, image) = (&self.layer[..n], &self.image[..n]);
        for &i in &self.seen {
            let i = i as usize;
            let start = &mut self.starts[(layer[i] * IMAGES + image[i]) as usize];
            let at = *start as usize;
            *start += 1;
            to[0][at] = from[0][i];
            to[1][at] = from[1][i];
            to[2][at] = from[2][i];
            to[3][at] = from[3][i];
            to[4][at] = from[4][i];
            to[5][at] = from[5][i];
            to[6][at] = from[6][i];
            to[7][at] = from[7][i]
        }
    }
}
impl Painter for Columns {
    fn load(&mut self, sprites: &[Sprite]) {
        split(sprites, &mut self.sprites);
        self.layer.clear();
        self.layer.extend(sprites.iter().map(|s| s.layer));
        self.image.clear();
        self.image.extend(sprites.iter().map(|s| s.image))
    }
    fn draw(&mut self, _: &[Sprite], view: &View) -> bool {
        self.find(view).map(|()| self.write()).is_some()
    }
    fn pack(&self, to: &mut [Instance]) -> usize {
        interleave(self.out.each_ref().map(|c| &c[..]), to)
    }
    fn draws(&self) -> Vec<Draw> {
        self.draws.clone()
    }
}
