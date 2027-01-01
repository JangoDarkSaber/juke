//! Games that share libraries which are somewhere else. In their folders `libraries`, there are only links to them. Wherever `..`
//! leads to behind such a link, there are other libraries of the same names. Nothing is wrong with those either, so nobody would
//! notice by a message that one of them was taken.
//!
//! The command and the plugin find files each on their own, so both are held against this.
#![allow(dead_code)]
use std::path::{Path, PathBuf};

/// A game, and the library that is a link in it.
pub struct Shared {
    /// The folder of the game.
    pub folder: PathBuf,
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
    wind(put, folder, place)
}
fn wind(put: &dyn Fn(&str, &str), folder: &str, place: u32) {
    let text = "part Wind {\n    n = 1\n    function more() { n += 1 }\n}\n";
    put(&format!("{folder}/wind/main.jk"), &format!("// {place}\n{text}"))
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
    // and these are never meant: around `shared`, in it, and in the library itself
    library(&put, "libraries", 3);
    library(&put, "shared/libraries", 4);
    library(&put, "shared/weather/libraries", 5);
    let up = |to: &str| to.split('/').fold(Path::new("..").join(".."), |p, n| p.join(n));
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
            assert!(link(&Path::new("..").join("all").join("libraries"), &libraries))
        }
        put(&format!("{game}/libraries/mud/main.jk"), "part Mud { n = 1 }\n");
        match game {
            "field" => {}
            _ if !link(&up(from), &libraries.join(library)) => return vec![],
            // the barn has a wind of its own
            "barn" => wind(&put, "barn/libraries", 6),
            _ => assert!(link(&up("shared/wind"), &libraries.join("wind"))),
        }
        found.push(Shared { folder: root.join(game), library: library.into(), real: root.join(from) })
    }
    found
}
/// Makes a link to a folder. On Windows, not everybody is allowed to, and then there is nothing to test. But on GitHub there is.
pub fn link(to: &Path, at: &Path) -> bool {
    #[cfg(unix)]
    let done = std::os::unix::fs::symlink(to, at);
    #[cfg(windows)]
    let done = std::os::windows::fs::symlink_dir(to, at);
    if let Err(e) = &done {
        assert!(cfg!(windows) && std::env::var_os("CI").is_none(), "{}: {e}", at.display());
    }
    done.is_ok()
}
/// Takes a link away, and leaves what it leads to alone.
pub fn unlink(at: &Path) {
    assert!(at.is_symlink());
    if cfg!(windows) { std::fs::remove_dir(at) } else { std::fs::remove_file(at) }.unwrap()
}

impl Shared {
    /// All files behind a file of this library, in the order in which they are found. Each is read from the folder of the game.
    pub fn found(&self, file: &str) -> Vec<(String, String)> {
        let own = |f: &str| format!("libraries/{}/{f}", self.library);
        let first: &[&str] =
            if file == "main.jk" { &["main.jk", "clouds.jk"] } else { &["demo.jk", "main.jk", "clouds.jk"] };
        let all = first.iter().map(|f| own(f)).chain(["libraries/wind/main.jk".to_string()]);
        all.map(|name| (std::fs::read_to_string(self.folder.join(&name)).unwrap(), name)).map(|f| (f.1, f.0)).collect()
    }
    /// Every way to this library. All of them lead to the same files. The shell always says that we are in the library itself, which
    /// only counts if we are.
    pub fn ways(&self) -> Vec<Way> {
        let (game, library) = (self.folder.file_name().unwrap().to_str().unwrap(), &self.library);
        let root = self.folder.parent().unwrap();
        let way = |here: PathBuf, path: &str| Way { here, shell: Some(self.inside()), path: path.into() };
        let all = ["", "./"].into_iter().flat_map(|dot| {
            [
                way(self.folder.clone(), &format!("{dot}libraries/{library}/")),
                way(self.folder.join("libraries"), &format!("{dot}{library}/")),
                way(self.folder.join("libraries/mud"), &format!("{dot}../{library}/")),
                way(self.folder.join("crops"), &format!("{dot}../libraries/{library}/")),
                way(root.into(), &format!("{dot}{game}/libraries/{library}/")),
                way(root.into(), &format!("{dot}{game}/crops/../libraries/{library}/")),
                way(root.into(), &format!("{dot}{game}/libraries/mud/../{library}/")),
                // right in there, through the link
                way(self.inside(), dot),
            ]
        });
        all.chain([way(root.into(), &format!("{}/", self.inside().display()))]).collect()
    }
    /// The folder of this library in the game, which is a link.
    pub fn inside(&self) -> PathBuf {
        self.folder.join("libraries").join(&self.library)
    }
}
