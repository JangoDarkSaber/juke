//! The painter in Rust, three times.
use crate::{Draw, GROUPS, IMAGES, Instance, Painter, Sprite, View};

/// The way most people would write it: pick, sort, and write down.
pub fn plain(sprites: &[Sprite], view: &View) -> (Vec<Instance>, Vec<Draw>) {
    let mut seen: Vec<&Sprite> = sprites.iter().filter(|s| view.sees(s)).collect();
    seen.sort_by_key(|s| (s.layer, s.image));
    let mut draws: Vec<Draw> = vec![];
    for (i, s) in seen.iter().enumerate() {
        match draws.last_mut() {
            Some(d) if (d.layer, d.image) == (s.layer, s.image) => d.count += 1,
            _ => draws.push(Draw { layer: s.layer, image: s.image, first: i as u32, count: 1 }),
        }
    }
    (seen.iter().map(|s| s.instance()).collect(), draws)
}
#[derive(Default)]
pub struct Plain {
    sprites: Vec<Sprite>,
    instances: Vec<Instance>,
    draws: Vec<Draw>,
}
impl Painter for Plain {
    fn load(&mut self, sprites: &[Sprite]) {
        self.sprites.clear();
        self.sprites.extend_from_slice(sprites)
    }
    fn draw(&mut self, view: &View) {
        (self.instances, self.draws) = plain(&self.sprites, view)
    }
    fn rows(&mut self) -> &[Instance] {
        &self.instances
    }
    fn draws(&self) -> Vec<Draw> {
        self.draws.clone()
    }
}

/// Written for speed, with structs: count how many there are of each group, and put everyone where it belongs. All
/// memory is kept from one picture to the next.
#[derive(Default)]
pub struct Tuned {
    sprites: Vec<Sprite>,
    seen: Vec<u32>,
    starts: Vec<u32>,
    instances: Vec<Instance>,
    draws: Vec<Draw>,
}
impl Tuned {
    pub fn find(&mut self, view: &View) {
        self.seen.clear();
        self.starts.clear();
        self.starts.resize(GROUPS + 1, 0);
        for (i, s) in self.sprites.iter().enumerate() {
            if view.sees(s) {
                self.seen.push(i as u32);
                self.starts[s.group() + 1] += 1
            }
        }
    }
    pub fn count(&mut self) {
        orders(&mut self.starts, &mut self.draws)
    }
    pub fn write(&mut self) {
        self.instances.clear();
        self.instances.resize(self.seen.len(), Instance::default());
        for &i in &self.seen {
            let s = &self.sprites[i as usize];
            let at = &mut self.starts[s.group()];
            self.instances[*at as usize] = s.instance();
            *at += 1
        }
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
impl Painter for Tuned {
    fn load(&mut self, sprites: &[Sprite]) {
        self.sprites.clear();
        self.sprites.extend_from_slice(sprites)
    }
    fn draw(&mut self, view: &View) {
        self.find(view);
        self.count();
        self.write()
    }
    fn rows(&mut self) -> &[Instance] {
        &self.instances
    }
    fn draws(&self) -> Vec<Draw> {
        self.draws.clone()
    }
}

/// The same once more with an array for each field, going in and coming out. That is how Juke keeps things, so this
/// shows what the layout costs and what the language costs.
#[derive(Default)]
pub struct Columns {
    x: Vec<f32>,
    y: Vec<f32>,
    half_width: Vec<f32>,
    half_height: Vec<f32>,
    turn: Vec<f32>,
    cell_x: Vec<f32>,
    cell_y: Vec<f32>,
    tint: Vec<f32>,
    layer: Vec<u32>,
    image: Vec<u32>,
    seen: Vec<u32>,
    starts: Vec<u32>,
    out: [Vec<f32>; 8],
    draws: Vec<Draw>,
    rows: Vec<Instance>,
}
impl Columns {
    pub fn find(&mut self, view: &View) {
        self.seen.clear();
        self.starts.clear();
        self.starts.resize(GROUPS + 1, 0);
        let n = self.x.len();
        let (x, y, w, h) = (&self.x[..n], &self.y[..n], &self.half_width[..n], &self.half_height[..n]);
        let (layer, image) = (&self.layer[..n], &self.image[..n]);
        for i in 0..n {
            let reach = w[i] + h[i];
            if x[i] + reach > view.left
                && x[i] - reach < view.right
                && y[i] + reach > view.bottom
                && y[i] - reach < view.top
            {
                self.seen.push(i as u32);
                self.starts[(layer[i] * IMAGES + image[i]) as usize + 1] += 1
            }
        }
    }
    pub fn count(&mut self) {
        orders(&mut self.starts, &mut self.draws)
    }
    pub fn write(&mut self) {
        let (n, m) = (self.x.len(), self.seen.len());
        for o in &mut self.out {
            o.clear();
            o.resize(m, 0.0)
        }
        let [x, y, w, h, turn, cell_x, cell_y, tint] = &mut self.out;
        let (layer, image) = (&self.layer[..n], &self.image[..n]);
        for &i in &self.seen {
            let i = i as usize;
            let start = &mut self.starts[(layer[i] * IMAGES + image[i]) as usize];
            let at = *start as usize;
            *start += 1;
            x[at] = self.x[i];
            y[at] = self.y[i];
            w[at] = self.half_width[i];
            h[at] = self.half_height[i];
            turn[at] = self.turn[i];
            cell_x[at] = self.cell_x[i];
            cell_y[at] = self.cell_y[i];
            tint[at] = self.tint[i]
        }
    }
}
/// Eight arrays to one, for a graphics card that reads whole instances.
pub fn interleave(from: [&[f32]; 8], rows: &mut Vec<Instance>) {
    let n = from[0].len();
    let [x, y, half_width, half_height, turn, cell_x, cell_y, tint] = from.map(|c| &c[..n]);
    rows.clear();
    rows.extend((0..n).map(|i| Instance {
        x: x[i],
        y: y[i],
        half_width: half_width[i],
        half_height: half_height[i],
        turn: turn[i],
        cell_x: cell_x[i],
        cell_y: cell_y[i],
        tint: tint[i],
    }))
}
impl Painter for Columns {
    fn load(&mut self, all: &[Sprite]) {
        fn put<T>(to: &mut Vec<T>, all: &[Sprite], what: impl Fn(&Sprite) -> T) {
            to.clear();
            to.extend(all.iter().map(what))
        }
        put(&mut self.x, all, |s| s.x);
        put(&mut self.y, all, |s| s.y);
        put(&mut self.half_width, all, |s| s.half_width);
        put(&mut self.half_height, all, |s| s.half_height);
        put(&mut self.turn, all, |s| s.turn);
        put(&mut self.cell_x, all, |s| s.cell_x);
        put(&mut self.cell_y, all, |s| s.cell_y);
        put(&mut self.tint, all, |s| s.tint);
        put(&mut self.layer, all, |s| s.layer);
        put(&mut self.image, all, |s| s.image)
    }
    fn draw(&mut self, view: &View) {
        self.find(view);
        self.count();
        self.write()
    }
    fn rows(&mut self) -> &[Instance] {
        interleave(std::array::from_fn(|i| &self.out[i][..]), &mut self.rows);
        &self.rows
    }
    fn draws(&self) -> Vec<Draw> {
        self.draws.clone()
    }
}
