//! The desktops a phone is paired with, and which one its user chose.
//!
//! They live in one file in the phone app's private storage, written by the
//! app and by the links of its keyboard and bubble. All of them run in one
//! process, so a lock here is enough to keep their changes apart.

use crate::client::Desktop;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desktops {
    /// The `desktop_id` of the one the user chose.
    selected: Option<String>,
    desktops: Vec<Desktop>,
}

impl Desktops {
    pub fn iter(&self) -> impl Iterator<Item = &Desktop> {
        self.desktops.iter()
    }

    /// The computer the user chose. The only one whose cursor text may be
    /// typed at.
    pub fn selected(&self) -> Option<&Desktop> {
        self.desktops
            .iter()
            .find(|d| Some(&d.desktop_id) == self.selected.as_ref())
            .or_else(|| self.desktops.first())
    }

    /// All of them, the chosen one first: the order to try them in when any
    /// will do, which is when the text comes back to the phone.
    pub fn chosen_first(&self) -> Vec<Desktop> {
        let chosen = self.selected();
        chosen
            .into_iter()
            .chain(self.desktops.iter().filter(|d| Some(*d) != chosen))
            .cloned()
            .collect()
    }

    /// False if there is no such computer.
    pub fn select(&mut self, desktop_id: &str) -> bool {
        let known = self.desktops.iter().any(|d| d.desktop_id == desktop_id);
        if known {
            self.selected = Some(desktop_id.to_string());
        }
        known
    }

    /// Adds a newly paired computer and chooses it. Pairing again with one
    /// already here replaces its old pairing, which is returned.
    pub fn add(&mut self, desktop: Desktop) -> Option<Desktop> {
        self.selected = Some(desktop.desktop_id.clone());
        let known = self
            .desktops
            .iter_mut()
            .find(|d| d.desktop_id == desktop.desktop_id);
        match known {
            Some(known) => Some(std::mem::replace(known, desktop)),
            None => {
                self.desktops.push(desktop);
                None
            }
        }
    }

    /// Without the chosen one, the first of those left is chosen.
    pub fn remove(&mut self, desktop_id: &str) -> Option<Desktop> {
        let index = self
            .desktops
            .iter()
            .position(|d| d.desktop_id == desktop_id)?;
        let removed = self.desktops.remove(index);
        if self.selected.as_deref() == Some(desktop_id) {
            self.selected = self.desktops.first().map(|d| d.desktop_id.clone());
        }
        Some(removed)
    }

    /// Remembers where a computer was found and what it's called now. Does
    /// nothing if it was unpaired, or paired anew, in the meantime.
    pub fn refresh(&mut self, found: &Desktop) {
        if let Some(known) = self
            .desktops
            .iter_mut()
            .find(|d| d.desktop_id == found.desktop_id && d.device_id == found.device_id)
        {
            *known = found.clone();
        }
    }
}

static FILE: Mutex<()> = Mutex::new(());

fn load(path: &Path) -> Desktops {
    let Ok(json) = std::fs::read_to_string(path) else {
        return Desktops::default();
    };
    serde_json::from_str(&json)
        // Until 0.14 a phone had one computer, and the file was just that.
        .or_else(|_| {
            serde_json::from_str::<Desktop>(&json).map(|desktop| Desktops {
                selected: Some(desktop.desktop_id.clone()),
                desktops: vec![desktop],
            })
        })
        .unwrap_or_default()
}

fn store(path: &Path, desktops: &Desktops) -> std::io::Result<()> {
    if desktops.desktops.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string(desktops).expect("desktops serialize");
    // Renamed into place: a kill mid-write must not unpair.
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)
}

pub fn read(path: &Path) -> Desktops {
    let _file = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    load(path)
}

/// Changes what is stored, and returns what `change` does.
pub fn update<T>(path: &Path, change: impl FnOnce(&mut Desktops) -> T) -> std::io::Result<T> {
    let _file = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    let before = load(path);
    let mut desktops = before.clone();
    let result = change(&mut desktops);
    if desktops != before {
        store(path, &desktops)?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn desktop(id: &str) -> Desktop {
        Desktop {
            desktop_id: id.into(),
            desktop_name: id.to_uppercase(),
            addresses: vec!["192.168.1.2".parse().unwrap()],
            port: 47823,
            fingerprint: "ab".repeat(32),
            device_id: format!("phone-on-{id}"),
            secret: "secret".into(),
        }
    }

    fn ids(desktops: &[Desktop]) -> Vec<&str> {
        desktops.iter().map(|d| d.desktop_id.as_str()).collect()
    }

    /// A file of its own for each test, gone when the test is.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("handy-desktops-{}-{test}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join("desktop.json")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_pairing_from_before_there_were_several_survives() {
        let scratch = Scratch::new("legacy");
        // As 0.14 wrote it.
        std::fs::write(
            scratch.file(),
            r#"{"desktop_id":"star","desktop_name":"Star","addresses":["192.168.1.2"],"port":47823,"fingerprint":"ab","device_id":"d1","secret":"s1"}"#,
        )
        .unwrap();
        let read = read(&scratch.file());
        assert_eq!(read.selected().unwrap().secret, "s1");

        update(&scratch.file(), |d| d.add(desktop("tv"))).unwrap();
        let read = super::read(&scratch.file());
        assert_eq!(read.selected().unwrap().desktop_id, "tv");
        assert_eq!(ids(&read.chosen_first()), ["tv", "star"]);
        assert_eq!(read.iter().next().unwrap().secret, "s1");
    }

    #[test]
    fn unpairing_one_leaves_the_others() {
        let scratch = Scratch::new("unpair");
        let path = scratch.file();
        for id in ["star", "tv", "laptop"] {
            update(&path, |d| d.add(desktop(id))).unwrap();
        }
        assert!(update(&path, |d| d.select("tv")).unwrap());

        // Not the chosen one: the choice stands.
        let removed = update(&path, |d| d.remove("star")).unwrap();
        assert_eq!(removed, Some(desktop("star")));
        assert_eq!(ids(&read(&path).chosen_first()), ["tv", "laptop"]);

        update(&path, |d| d.remove("tv")).unwrap();
        assert_eq!(read(&path).selected(), Some(&desktop("laptop")));

        update(&path, |d| d.remove("laptop")).unwrap();
        assert_eq!(read(&path).selected(), None);
        // No secret stays behind.
        assert!(!path.exists());
    }

    #[test]
    fn only_a_paired_computer_can_be_chosen() {
        let mut desktops = Desktops::default();
        desktops.add(desktop("star"));
        assert!(!desktops.select("tv"));
        assert_eq!(desktops.selected(), Some(&desktop("star")));
    }

    #[test]
    fn pairing_again_replaces_the_old_pairing() {
        let mut desktops = Desktops::default();
        desktops.add(desktop("star"));
        desktops.add(desktop("tv"));
        let again = Desktop {
            device_id: "new".into(),
            ..desktop("star")
        };
        assert_eq!(desktops.add(again.clone()), Some(desktop("star")));
        assert_eq!(desktops.chosen_first(), [again, desktop("tv")]);
    }

    #[test]
    fn a_link_never_brings_back_an_unpaired_computer() {
        let mut desktops = Desktops::default();
        desktops.add(desktop("star"));
        desktops.add(desktop("tv"));

        let moved = Desktop {
            addresses: vec!["10.0.0.5".parse().unwrap()],
            ..desktop("star")
        };
        desktops.refresh(&moved);
        assert_eq!(desktops.iter().next(), Some(&moved));
        assert_eq!(desktops.selected(), Some(&desktop("tv")));

        desktops.remove("star");
        desktops.refresh(&moved);
        assert_eq!(ids(&desktops.chosen_first()), ["tv"]);

        // Paired anew: the old pairing's link has nothing more to say.
        desktops.refresh(&Desktop {
            device_id: "old".into(),
            ..desktop("tv")
        });
        assert_eq!(desktops.selected(), Some(&desktop("tv")));
    }
}
