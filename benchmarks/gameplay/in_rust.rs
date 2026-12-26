//! The same work in Rust. What it comes to has to be the same in the last bit, so lengths are worked out like in Juke's
//! library: with 64 bits, and rounded at the end.

pub mod sparks {
    const GRAVITY: f32 = 10.0;
    const BOUNCE: f32 = 0.8;
    #[derive(Clone, Copy)]
    pub struct Spark {
        pub place: [f32; 3],
        pub velocity: [f32; 3],
    }
    /// As most people would write it.
    pub fn structs(all: &mut [Spark], dt: f32) {
        for s in all {
            s.velocity[1] -= GRAVITY * dt;
            for (p, v) in s.place.iter_mut().zip(s.velocity) {
                *p += v * dt
            }
            if s.place[1] < 0.0 {
                s.place[1] = -s.place[1];
                s.velocity[1] = -s.velocity[1] * BOUNCE
            }
        }
    }
    /// With every value in an array of its own: the place, and then the velocity.
    pub fn columns(all: &mut [Vec<f32>; 6], dt: f32) {
        let n = all[0].len();
        let [x, y, z, vx, vy, vz] = all.each_mut().map(|c| &mut c[..n]);
        for i in 0..n {
            let v = vy[i] - GRAVITY * dt;
            x[i] += vx[i] * dt;
            let h = y[i] + v * dt;
            z[i] += vz[i] * dt;
            let under = h < 0.0;
            y[i] = if under { -h } else { h };
            vy[i] = if under { -v * BOUNCE } else { v }
        }
    }
}

/// With links that are checked, and steps that can be undone, as at the end of guards.c.
pub mod guards {
    #[derive(Clone, Copy)]
    struct Link {
        slot: u32,
        generation: u32,
    }
    #[derive(Clone)]
    pub struct Mage {
        pub amount: f32,
        pub walked: f32,
        stunned: i32,
    }
    #[derive(Clone)]
    pub struct Guard {
        target: Link,
        delay: f32,
        pub age: f32,
        pub hits: f32,
        ready: i64,
        /// When the blow lands, if it is attacking.
        lands: Option<i64>,
    }
    enum Was {
        Mage(usize, Mage),
        Guard(usize, Guard),
    }
    pub struct Game {
        dt: f32,
        tick: i64,
        /// The generation, and where it is.
        slots: Vec<(u32, u32)>,
        pub mages: Vec<Mage>,
        pub guards: Vec<Guard>,
        was: Vec<Was>,
    }
    fn find(slots: &[(u32, u32)], l: Link) -> Option<usize> {
        slots.get(l.slot as usize).filter(|s| s.0 == l.generation).map(|s| s.1 as usize)
    }
    impl Game {
        pub fn new(start: &[(usize, f32)], dt: f32) -> Game {
            let guard = |(target, delay): &(usize, f32)| Guard {
                target: Link { slot: *target as u32, generation: 1 },
                delay: *delay,
                age: 0.0,
                hits: 0.0,
                ready: 0,
                lands: None,
            };
            Game {
                dt,
                tick: 0,
                slots: (0..start.len() as u32).map(|i| (1, i)).collect(),
                mages: vec![Mage { amount: 100.0, walked: 0.0, stunned: 0 }; start.len()],
                guards: start.iter().map(guard).collect(),
                was: vec![],
            }
        }
        pub fn undo(&mut self) {
            while let Some(was) = self.was.pop() {
                match was {
                    Was::Mage(i, m) => self.mages[i] = m,
                    Was::Guard(i, g) => self.guards[i] = g,
                }
            }
        }
        pub fn tick(&mut self) {
            self.tick += 1;
            for (i, m) in self.mages.iter_mut().enumerate() {
                self.was.clear();
                self.was.push(Was::Mage(i, m.clone()));
                if m.stunned == 0 {
                    m.walked += 2.0 * self.dt
                }
                if m.amount < 30.0 {
                    m.amount = 100.0
                }
            }
            for (i, g) in self.guards.iter_mut().enumerate() {
                self.was.clear();
                self.was.push(Was::Guard(i, g.clone()));
                g.age += self.dt;
                if let Some(target) = find(&self.slots, g.target)
                    && g.age >= g.delay
                    && self.tick >= g.ready
                {
                    let m = &mut self.mages[target];
                    self.was.push(Was::Mage(target, m.clone()));
                    g.ready = self.tick + 60;
                    g.lands = Some(self.tick + 30);
                    m.stunned += 1
                }
            }
            for (i, g) in self.guards.iter_mut().enumerate() {
                let Some(lands) = g.lands else { continue };
                let target = find(&self.slots, g.target);
                if target.is_some() && self.tick < lands {
                    continue;
                }
                self.was.clear();
                self.was.push(Was::Guard(i, g.clone()));
                g.lands = None;
                let Some(target) = target else { continue };
                let m = &mut self.mages[target];
                self.was.push(Was::Mage(target, m.clone()));
                m.stunned -= 1;
                m.amount -= 10.0;
                g.hits += 1.0
            }
        }
    }
}

pub mod crowd {
    type Vec3 = [f32; 3];
    #[derive(Clone, Copy)]
    pub struct Foe {
        pub place: Vec3,
        pub goal: Vec3,
    }
    #[derive(Clone, Copy)]
    pub struct Tower {
        pub place: Vec3,
        pub target: Option<usize>,
        pub closest: f32,
    }
    const SPEED: f32 = 2.0;
    const ROOM: f32 = 0.8;
    const REACH: f32 = 1000.0;
    fn sub(a: Vec3, b: Vec3) -> Vec3 {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }
    fn long(v: Vec3) -> f64 {
        let [x, y, z] = v.map(f64::from);
        (x * x + y * y + z * z).sqrt()
    }
    fn length(v: Vec3) -> f32 {
        long(v) as f32
    }
    fn normalized(v: Vec3) -> Vec3 {
        let n = long(v);
        if n > 0.0 { v.map(|a| (f64::from(a) / n) as f32) } else { [0.0; 3] }
    }
    fn around(way: &mut Vec3, gap: Vec3) {
        if length(gap) < ROOM {
            for (w, g) in way.iter_mut().zip(gap) {
                *w += g / ROOM
            }
        }
    }
    fn step(place: Vec3, way: Vec3, dt: f32) -> Vec3 {
        let way = normalized(way);
        std::array::from_fn(|a| place[a] + way[a] * SPEED * dt)
    }
    /// As most people would write it.
    pub fn structs(foes: &mut [Foe], towers: &mut [Tower], dt: f32) {
        for i in 0..foes.len() {
            let me = foes[i];
            let mut way = normalized(sub(me.goal, me.place));
            for other in &*foes {
                around(&mut way, sub(me.place, other.place))
            }
            foes[i].place = step(me.place, way, dt)
        }
        for me in towers {
            (me.target, me.closest) = (None, REACH);
            for (j, foe) in foes.iter().enumerate() {
                let far = length(sub(foe.place, me.place));
                if far < me.closest {
                    (me.target, me.closest) = (Some(j), far)
                }
            }
        }
    }

    const BLOCK: usize = 64;
    /// The places of 64 enemies, an array for each axis.
    #[derive(Clone, Copy)]
    pub struct Block([[f32; BLOCK]; 3]);
    /// As `columns` in crowd.c: a quick test for 64 of them leaves out whoever is certainly too far away.
    pub struct Columns {
        blocks: Vec<Block>,
        goals: Vec<Vec3>,
    }
    impl Block {
        fn place(&self, j: usize) -> Vec3 {
            [self.0[0][j], self.0[1][j], self.0[2][j]]
        }
        /// Rounding can make a distance a little shorter or longer, so there is a margin.
        fn close(&self, to: Vec3, than: f32) -> Option<[bool; BLOCK]> {
            let ([x, y, z], most) = (&self.0, than * than * 1.0001);
            let mut near = [false; BLOCK];
            for j in 0..BLOCK {
                let (a, b, c) = (x[j] - to[0], y[j] - to[1], z[j] - to[2]);
                near[j] = a * a + b * b + c * c < most
            }
            near.iter().fold(false, |any, n| any | n).then_some(near)
        }
    }
    impl Columns {
        pub fn new(foes: &[Foe]) -> Columns {
            let mut blocks = vec![Block([[f32::INFINITY; BLOCK]; 3]); foes.len().div_ceil(BLOCK)];
            for (i, f) in foes.iter().enumerate() {
                for (axis, v) in f.place.into_iter().enumerate() {
                    blocks[i / BLOCK].0[axis][i % BLOCK] = v
                }
            }
            Columns { blocks, goals: foes.iter().map(|f| f.goal).collect() }
        }
        pub fn place(&self, i: usize) -> Vec3 {
            self.blocks[i / BLOCK].place(i % BLOCK)
        }
        pub fn tick(&mut self, towers: &mut [Tower], dt: f32) {
            for i in 0..self.goals.len() {
                let place = self.place(i);
                let mut way = normalized(sub(self.goals[i], place));
                for block in &self.blocks {
                    let Some(near) = block.close(place, ROOM) else { continue };
                    for j in (0..BLOCK).filter(|j| near[*j]) {
                        around(&mut way, sub(place, block.place(j)))
                    }
                }
                let block = &mut self.blocks[i / BLOCK];
                for (axis, v) in step(place, way, dt).into_iter().enumerate() {
                    block.0[axis][i % BLOCK] = v
                }
            }
            for me in towers {
                (me.target, me.closest) = (None, REACH);
                for (b, block) in self.blocks.iter().enumerate() {
                    let Some(near) = block.close(me.place, me.closest) else { continue };
                    for j in (0..BLOCK).filter(|j| near[*j]) {
                        let far = length(sub(block.place(j), me.place));
                        if far < me.closest {
                            (me.target, me.closest) = (Some(b * BLOCK + j), far)
                        }
                    }
                }
            }
        }
    }
}
