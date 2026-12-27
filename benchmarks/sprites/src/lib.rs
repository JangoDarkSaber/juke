//! What a 2D engine does once for every picture: leave out what nobody can see, put the rest in order by layer and
//! image, and write down what the graphics card needs. The same work in C++, in Rust and in Juke, on the same sprites,
//! and with exactly one right answer.
pub mod count;
pub mod in_cpp;
pub mod in_juke;
pub mod in_rust;

/// One picture that is to be drawn somewhere. All of it is in meters, except for the last six.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Sprite {
    pub x: f32,
    pub y: f32,
    pub half_width: f32,
    pub half_height: f32,
    pub turn: f32,
    pub layer: u32,
    pub image: u32,
    /// Which part of the image.
    pub cell_x: f32,
    pub cell_y: f32,
    pub tint: f32,
}
/// What the camera can see.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
}
/// What the graphics card reads for each sprite: 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Instance {
    pub x: f32,
    pub y: f32,
    pub half_width: f32,
    pub half_height: f32,
    pub turn: f32,
    pub cell_x: f32,
    pub cell_y: f32,
    pub tint: f32,
}
/// One order to the graphics card: so many instances with this image, from there on.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Draw {
    pub layer: u32,
    pub image: u32,
    pub first: u32,
    pub count: u32,
}
/// There are at most this many images. Layers and images together are a group.
pub const IMAGES: u32 = 256;
pub const LAYERS: u32 = 4;
pub const GROUPS: usize = (LAYERS * IMAGES) as usize;

impl Sprite {
    /// It can be turned, so it reaches half its width and half its height in every direction.
    pub fn reach(&self) -> f32 {
        self.half_width + self.half_height
    }
    /// Each by itself: image 256 of one layer is not image 0 of the next.
    pub fn has_image(&self) -> bool {
        self.layer < LAYERS && self.image < IMAGES
    }
    /// Only for a sprite with an image that is there.
    pub fn group(&self) -> usize {
        (self.layer * IMAGES + self.image) as usize
    }
    pub fn instance(&self) -> Instance {
        let Sprite { x, y, half_width, half_height, turn, cell_x, cell_y, tint, .. } = *self;
        Instance { x, y, half_width, half_height, turn, cell_x, cell_y, tint }
    }
}
impl View {
    /// One whose place is not a number is not seen.
    pub fn sees(&self, s: &Sprite) -> bool {
        let reach = s.reach();
        s.x + reach > self.left && s.x - reach < self.right && s.y + reach > self.bottom && s.y - reach < self.top
    }
}
impl Instance {
    pub fn bits(&self) -> [u32; 8] {
        [self.x, self.y, self.half_width, self.half_height, self.turn, self.cell_x, self.cell_y, self.tint]
            .map(f32::to_bits)
    }
}

/// Somebody who prepares pictures. The sprites belong to the engine, and the oldest comes first.
pub trait Painter {
    /// Hands them over. Whoever reads them where they are has nothing to do.
    fn load(&mut self, _sprites: &[Sprite]) {}
    /// Prepares a picture. Gives back whether that worked. It does not if somebody who is seen has an image that is not
    /// there, and then the picture before is still there.
    fn draw(&mut self, sprites: &[Sprite], view: &View) -> bool;
    /// Copies the instances to where the graphics card reads them, one after the other, and says how many there are.
    fn pack(&self, to: &mut [Instance]) -> usize;
    fn draws(&self) -> Vec<Draw>;
}

/// Everybody who takes part, with a name. The painters in Juke come last: each has a name and its code, and `fast` is how
/// a game is compiled for playing.
pub fn everyone(juke: &[(String, String)], fast: bool) -> Vec<(String, Box<dyn Painter>)> {
    use {in_cpp::Which, in_rust::*};
    let mut all: Vec<(String, Box<dyn Painter>)> = vec![];
    if let Some(cpp) = in_cpp::Cpp::new(true) {
        for (name, which) in [
            ("C++, everyday", Which::Plain),
            ("C++, everyday, sorting keys", Which::Keys),
            ("C++, tuned", Which::Tuned),
            ("C++, tuned, in blocks", Which::Blocks),
            ("C++, data-oriented", Which::Fast),
        ] {
            all.push((name.into(), Box::new(cpp.painter(which))))
        }
    }
    all.push(("Rust, everyday".into(), Box::new(InRust::<Plain>::default())));
    all.push(("Rust, tuned".into(), Box::new(InRust::<Tuned>::default())));
    all.push(("Rust, tuned, in blocks".into(), Box::new(InRust::<Blocks>::default())));
    all.push(("Rust, data-oriented".into(), Box::new(InRust::<Fast>::default())));
    all.push(("Rust, Juke's layout".into(), Box::new(Columns::default())));
    for (name, code) in juke {
        all.push((name.clone(), Box::new(in_juke::InJuke::new(code, fast))))
    }
    all
}

/// Whether this is the right answer. It goes by what is asked for, and not by how anybody gets there: everyone who is
/// seen, by layer, then by image, then by age, and one order for each image in each layer.
pub fn check(sprites: &[Sprite], view: &View, rows: &[Instance], draws: &[Draw]) -> Result<(), String> {
    let mut at = 0;
    let mut orders = draws.iter();
    for layer in 0..LAYERS {
        for image in 0..IMAGES {
            let mine = sprites.iter().filter(|s| s.layer == layer && s.image == image && view.sees(s));
            let first = at;
            for s in mine {
                let Some(row) = rows.get(at) else { return Err(format!("only {} instances", rows.len())) };
                if row.bits() != s.instance().bits() {
                    return Err(format!("instance {at} is {row:?}, and not {s:?}"));
                }
                at += 1
            }
            if at > first {
                let want = Draw { layer, image, first: first as u32, count: (at - first) as u32 };
                let got = orders.next();
                if got != Some(&want) {
                    return Err(format!("{got:?}, and not {want:?}"));
                }
            }
        }
    }
    if at != rows.len() || orders.next().is_some() {
        return Err(format!("{} instances instead of {at}, or too many orders", rows.len()));
    }
    Ok(())
}
/// The right answer, worked out in the most obvious way, so that many pictures can be compared quickly. The tests hold
/// it against `check`. Every image has to be there.
pub fn answer(sprites: &[Sprite], view: &View) -> (Vec<Instance>, Vec<Draw>) {
    in_rust::plain(sprites, view).expect("an image that is there")
}

/// Always the same numbers for the same start.
#[derive(Clone)]
pub struct Rng(pub u64);
impl Rng {
    pub fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 32) * n as u64 >> 32) as u32
    }
    /// From 0 up to 1.
    pub fn part(&mut self) -> f32 {
        self.below(1 << 24) as f32 / (1 << 24) as f32
    }
}
/// How wide and high the level is, in meters.
pub const LEVEL: f32 = 100.0;

/// A level full of sprites, of which some move, some go and some come between two pictures.
#[derive(Clone)]
pub struct Scene {
    pub sprites: Vec<Sprite>,
    pub view: View,
    images: u32,
    rng: Rng,
}
impl Scene {
    /// So many sprites, of which about this part can be seen, with so many images in each of the four layers. Layer and
    /// image change from one sprite to the next.
    pub fn new(count: usize, seen: f32, images: u32) -> Scene {
        let half = LEVEL / 2.0 * seen.sqrt();
        let (from, to) = (LEVEL / 2.0 - half, LEVEL / 2.0 + half);
        let view = if seen >= 1.0 {
            View { left: -9.0, right: LEVEL + 9.0, bottom: -9.0, top: LEVEL + 9.0 }
        } else {
            View { left: from, right: to, bottom: from, top: to }
        };
        let mut s = Scene { sprites: vec![], view, images, rng: Rng(0x9e37_79b9_7f4a_7c15 ^ count as u64) };
        for _ in 0..count {
            let new = s.somebody();
            s.sprites.push(new)
        }
        s
    }
    fn somebody(&mut self) -> Sprite {
        let r = &mut self.rng;
        Sprite {
            x: r.part() * LEVEL,
            y: r.part() * LEVEL,
            half_width: 0.1 + r.part() * 0.4,
            half_height: 0.1 + r.part() * 0.4,
            turn: r.part() * 6.0,
            layer: r.below(LAYERS),
            image: r.below(self.images),
            cell_x: r.below(8) as f32,
            cell_y: r.below(8) as f32,
            tint: r.below(1 << 24) as f32,
        }
    }
    /// A tenth of them moves, one in a hundred goes, and as many come.
    pub fn next(&mut self) {
        let count = self.sprites.len();
        let mut r = self.rng.clone();
        self.sprites.retain_mut(|s| {
            match r.below(100) {
                0 => return false,
                1..11 => {
                    s.x += r.part() - 0.5;
                    s.y += r.part() - 0.5
                }
                _ => {}
            }
            true
        });
        self.rng = r;
        while self.sprites.len() < count {
            let new = self.somebody();
            self.sprites.push(new)
        }
    }
}
