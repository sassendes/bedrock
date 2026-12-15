use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Host {
    pub root: PathBuf,
    pub proc: PathBuf,
    pub sys: PathBuf,
    pub own_pid: u32,
}

impl Host {
    pub fn node() -> Self {
        Self::under(Path::new("/"))
    }

    pub fn under(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            proc: root.join("proc"),
            sys: root.join("sys"),
            own_pid: std::process::id(),
        }
    }

    pub fn at(&self, relative: &str) -> PathBuf {
        self.root.join(relative.trim_start_matches('/'))
    }

    pub fn proc_at(&self, relative: &str) -> PathBuf {
        self.proc.join(relative.trim_start_matches('/'))
    }

    pub fn sys_at(&self, relative: &str) -> PathBuf {
        self.sys.join(relative.trim_start_matches('/'))
    }

    pub fn allowed_folders(&self) -> Vec<PathBuf> {
        ["var", "opt", "run"]
            .iter()
            .map(|folder| self.at(folder))
            .filter(|path| path.is_dir())
            .collect()
    }

    pub fn allowed_files(&self) -> Vec<PathBuf> {
        ["etc/rancher/rke2/config.yaml"]
            .iter()
            .map(|file| self.at(file))
            .filter(|path| path.is_file())
            .collect()
    }
}
