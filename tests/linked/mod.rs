//! Games that share libraries which are somewhere else. In their folders `libraries`, there are only links to them. Wherever `..`
//! leads to behind such a link, there are other libraries of the same names. Nothing is wrong with those either, so nobody would
//! notice by a message that one of them was taken.
//!
//! The command and the plugin find files each on their own, so both are held against this.
#![allow(dead_code)]
use std::path::{Path, PathBuf};

/// A game, and the library that is a link in it.
#[derive(Clone)]
pub struct Shared {
    /// The folder of the game.
    pub folder: PathBuf,
    /// What the library is called there. Empty if the folder is one like every other.
    pub library: String,
    /// Where that link leads to.
    pub real: PathBuf,
}
/// How somebody asks for a file: the folder that they are in, where the shell says that they are, and what they write in front of the
/// name of the file.
pub struct Way {
    pub here: PathBuf,
    pub shell: Option<PathBuf>,
    pub path: String,
}

/// What is in a library called `weather` or `wind`. Everything in there says from which place it is.
fn library(put: &dyn Fn(&str, &str), folder: &str, place: u32) {
    let main = "use clouds\nuse library wind\npart Wet {\n    sky: Sky\n    wind: Wind\n}\n";
    put(&format!("{folder}/weather/main.jk"), &format!("// {place}\n{main}"));
    let clouds = "part Sky {\n    n = 1\n    function more() { n += 1 }\n}\n";
    put(&format!("{folder}/weather/clouds.jk"), &format!("// {place}\n{clouds}"));
    // a small game that shows what this library can do, and is a file of it
    let demo = "use main\nuse clouds\nobject Demo {\n    wet: Wet\n    sky: Sky\n    on update { sky.more() }\n}\n";
    put(&format!("{folder}/weather/demo.jk"), &format!("// {place}\n{demo}"));
    put(&format!("{folder}/weather/fog/thick/drops.jk"), &format!("// {place}\npart Drops {{ n = 1 }}\n"));
    wind(put, folder, place)
}
fn wind(put: &dyn Fn(&str, &str), folder: &str, place: u32) {
    let text = "part Wind {\n    n = 1\n    function more() { n += 1 }\n}\n";
    put(&format!("{folder}/wind/main.jk"), &format!("// {place}\n{text}"))
}
/// What a link says in a folder that is this deep.
fn up(from: usize, to: &str) -> PathBuf {
    to.split('/').fold((0..from).map(|_| "..").collect(), |p: PathBuf, n| p.join(n))
}
/// Makes all of this in a new folder. There is nothing if we are not allowed to make a link.
pub fn games(root: &Path) -> Vec<Shared> {
    let put = |name: &str, text: &str| {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap()
    };
    library(&put, "shared", 1);
    // here, the folder that the links lead to is called `libraries` as well
    library(&put, "all/libraries", 2);
    // and these are only near: around `shared`, in it, and in the library itself
    library(&put, "libraries", 3);
    library(&put, "shared/libraries", 4);
    library(&put, "shared/weather/libraries", 5);
    // the folder of a game that looks like a library, and has others of its own
    library(&put, "hut", 7);
    wind(&put, "hut/weather/libraries", 7);
    // in a library can be links as well: to what is next to them, to what is further in, to the library itself, and out of it
    for (at, out) in [("shared/weather", "all/libraries"), ("all/libraries/weather", "libraries")] {
        let out = up(at.split('/').count(), &format!("{out}/weather/fog"));
        let hut = up(at.split('/').count(), "hut/weather/fog");
        let links = [
            ("mist", "fog".into()),
            ("haze", up(0, "fog/thick")),
            ("here", up(1, "weather")),
            ("out", out),
            ("hut", hut),
        ];
        for (name, to) in links {
            if !link(&to, &root.join(at).join(name)) {
                return vec![];
            }
        }
    }
    let mut found = vec![];
    for (game, library, from) in [
        ("farm", "weather", "shared/weather"),
        ("town", "weather", "shared/weather"),
        // its name there is the one of the link
        ("city", "rain", "shared/weather"),
        ("barn", "weather", "all/libraries/weather"),
        ("field", "weather", "all/libraries/weather"),
    ] {
        put(&format!("{game}/game.jk"), &format!("use library {library}\nobject Game {{ wet: Wet }}\n"));
        put(&format!("{game}/crops/corn.jk"), "part Corn { n = 1 }\n");
        let libraries = root.join(game).join("libraries");
        // the field shares all of them at once
        if game == "field" {
            assert!(link(&up(1, "all/libraries"), &libraries))
        }
        put(&format!("{game}/libraries/mud/main.jk"), "part Mud { n = 1 }\n");
        match game {
            "field" => {}
            _ if !link(&up(2, from), &libraries.join(library)) => return vec![],
            // these have a wind of their own
            "barn" => wind(&put, "barn/libraries", 6),
            "town" => wind(&put, "town/libraries", 8),
            _ => assert!(link(&up(2, "shared/wind"), &libraries.join("wind"))),
        }
        found.push(Shared { folder: root.join(game), library: library.into(), real: root.join(from) })
    }
    found
}
/// Makes a link to a folder, or to a file. On Windows, not everybody is allowed to, and then there is nothing to test. But on
/// GitHub there is.
pub fn link(to: &Path, at: &Path) -> bool {
    #[cfg(unix)]
    let done = std::os::unix::fs::symlink(to, at);
    #[cfg(windows)]
    let done = match at.parent().unwrap().join(to).is_file() {
        true => std::os::windows::fs::symlink_file(to, at),
        false => std::os::windows::fs::symlink_dir(to, at),
    };
    if let Err(e) = &done {
        assert!(cfg!(windows) && std::env::var_os("CI").is_none(), "{}: {e}", at.display());
    }
    done.is_ok()
}
/// Takes a link away, and leaves what it leads to alone.
pub fn unlink(at: &Path) {
    assert!(at.is_symlink());
    if cfg!(windows) && at.is_dir() { std::fs::remove_dir(at) } else { std::fs::remove_file(at) }.unwrap()
}

impl Shared {
    /// All files behind a file of this library, in the order in which they are found. Each is read from the folder of the game.
    pub fn found(&self, file: &str) -> Vec<(String, String)> {
        let folder = if self.library.is_empty() { String::new() } else { format!("libraries/{}/", self.library) };
        let first: &[&str] =
            if file == "main.jk" { &["main.jk", "clouds.jk"] } else { &["demo.jk", "main.jk", "clouds.jk"] };
        let all = first.iter().map(|f| format!("{folder}{f}")).chain(["libraries/wind/main.jk".to_string()]);
        all.map(|name| (std::fs::read_to_string(self.folder.join(&name)).unwrap(), name)).map(|f| (f.1, f.0)).collect()
    }
    /// Every way to this library, and every way through it to somewhere else, each with whose files are found then. The shell
    /// always says that we are in the library itself, unless we are further in. That only counts if it is true.
    pub fn ways(&self) -> Vec<(Way, Shared)> {
        let (game, library) = (self.folder.file_name().unwrap().to_str().unwrap(), &self.library);
        let root = self.folder.parent().unwrap();
        let way = |here: PathBuf, path: &str| {
            let shell = if here.starts_with(self.inside()) { here.clone() } else { self.inside() };
            Way { here, shell: Some(shell), path: path.into() }
        };
        let farm = |path: &str| way(self.folder.clone(), &format!("libraries/{library}/{path}"));
        let mut all = vec![
            farm(""),
            way(self.folder.clone(), &format!("./libraries/{library}/./")),
            way(self.folder.join("libraries"), &format!("{library}/")),
            way(self.folder.join("libraries/mud"), &format!("../{library}/")),
            way(self.folder.join("crops"), &format!("../libraries/{library}/")),
            way(root.into(), &format!("{game}/libraries/{library}/")),
            way(root.into(), &format!("{game}/crops/../libraries/{library}/")),
            way(root.into(), &format!("{game}/libraries/mud/../{library}/")),
            way(root.into(), &format!("{}/", self.inside().display())),
            // right in there, through the link
            way(self.inside(), ""),
            way(self.inside(), "./"),
            // into something that is in there, and back
            farm("fog/../"),
            farm("fog/thick/../../"),
            farm("mist/../"),
            farm("here/"),
            farm("here/fog/.././"),
            way(self.inside().join("fog"), "../"),
            way(self.inside().join("fog/thick"), "../../"),
            way(self.inside().join("mist"), "../"),
            way(self.folder.join("libraries/mud"), &format!("../{library}/fog/../")),
            way(root.into(), &format!("{}/fog/../", self.inside().display())),
        ];
        // Windows takes back the name before `..`, whatever that is. Everybody else goes by where the system is
        if cfg!(windows) {
            all.extend([farm("out/../"), farm("hut/../"), way(self.inside().join("out"), "../")]);
            return all.into_iter().map(|w| (w, self.clone())).collect();
        }
        let real = self.real.strip_prefix(root).unwrap();
        let back: String = real.iter().map(|_| "../").collect();
        all.extend([
            farm("haze/../../"),
            farm("haze/../../here/mist/../"),
            way(self.inside().join("haze"), "../../"),
            // out of it, and in again, by the name that it has there
            farm("../weather/"),
            farm("../weather/fog/../"),
            way(self.inside(), "../weather/"),
            // all the way back, and into the game once more
            farm(&format!("{back}{game}/libraries/{library}/")),
            farm(&format!("{back}{game}/libraries/{library}/fog/../")),
        ]);
        let mut all: Vec<_> = all.into_iter().map(|w| (w, self.clone())).collect();
        // through this library into the one of another game
        let other = if game == "town" { "farm" } else { "town" };
        let its = Shared { folder: root.join(other), library: "weather".into(), real: root.join("shared/weather") };
        all.push((farm(&format!("{back}{other}/libraries/weather/fog/../")), its));
        // where nobody has said what the folder is called, it counts where it is
        let shared = real.starts_with("shared");
        let (folder, real) =
            (root.join(if shared { "all" } else { "" }), if shared { "all/libraries" } else { "libraries" });
        let out =
            || Shared { folder: folder.clone(), library: "weather".into(), real: root.join(real).join("weather") };
        let hut =
            || Shared { folder: root.join("hut/weather"), library: String::new(), real: root.join("hut/weather") };
        all.extend([(farm("out/../"), out()), (way(self.inside().join("out"), "../"), out())]);
        all.extend([(farm("hut/../"), hut()), (way(self.inside().join("hut"), "../"), hut())]);
        all
    }
    /// The folder of this library in the game, which is a link.
    pub fn inside(&self) -> PathBuf {
        self.folder.join("libraries").join(&self.library)
    }
}
