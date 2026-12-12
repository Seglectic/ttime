use crate::Options;
use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub struct Config {
    path: Option<PathBuf>,
    previous: Option<Options>,
    pub warning: Option<String>,
}

impl Config {
    pub fn load() -> (Self, Options) {
        let mut config = Self {
            path: None,
            previous: None,
            warning: None,
        };
        let root = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                env::home_dir()
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join(".config"))
            });
        let Some(root) = root else {
            config.warning =
                Some("cannot locate the config directory; settings are temporary".into());
            return (config, Options::default());
        };
        let path = root.join("ttime/config.toml");
        // Follow an existing config symlink so atomic saves preserve the link.
        let result = (|| {
            let target = match fs::symlink_metadata(&path) {
                Ok(_) => fs::canonicalize(&path)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    config.path = Some(path.clone());
                    return Ok(Options::default());
                }
                Err(e) => return Err(e),
            };
            if !target.is_file() {
                return Err(io::Error::other("expected a regular config file"));
            }
            let contents = fs::read_to_string(&target)?;
            let o: Options = toml::from_str(&contents).map_err(io::Error::other)?;
            if !(1..=120).contains(&o.fps)
                || o.color.is_some_and(|c| c > 7)
                || (o.millis && !o.seconds)
                || (o.center && o.rebound)
            {
                return Err(io::Error::other(
                    "expected fps 1–120, color 0–7, seconds with millis, and only one of center or rebound",
                ));
            }
            config.previous = Some(o.clone());
            config.path = Some(target);
            Ok(o)
        })();
        let options = result.unwrap_or_else(|e| {
            config.warning = Some(format!(
                "cannot load {}: {e}; using temporary settings",
                path.display()
            ));
            Options::default()
        });
        (config, options)
    }

    pub fn save(&mut self, o: &Options) {
        let Some(path) = &self.path else {
            return;
        };
        if self.previous.as_ref() == Some(o) {
            return;
        }
        match write_atomic(path, o) {
            Ok(()) => self.previous = Some(o.clone()),
            Err(e) => {
                self.warning = Some(format!(
                    "cannot save {}: {e}; changes are temporary",
                    path.display()
                ));
                self.path = None;
            }
        }
    }
}

fn write_atomic(path: &Path, options: &Options) -> io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    // Check file write access explicitly: rename alone can replace a read-only file.
    let permissions = match OpenOptions::new().write(true).open(path) {
        Ok(file) => Some(file.metadata()?.permissions()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let data = toml::to_string_pretty(options).map_err(io::Error::other)?;
    let mut create = OpenOptions::new();
    create.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        create.mode(0o600);
    }
    for attempt in 0..100 {
        let temp = dir.join(format!(".ttime-{}-{attempt}.tmp", std::process::id()));
        let mut file = match create.open(&temp) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let result = (|| {
            file.write_all(data.as_bytes())?;
            if let Some(mode) = permissions {
                file.set_permissions(mode)?;
            }
            drop(file);
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        return result;
    }
    Err(io::Error::other("could not create a temporary config file"))
}
