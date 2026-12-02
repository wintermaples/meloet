//! Round 14 F2: the keys the person set for operations, kept in `settings.json` (and so in the
//! settings file) as `"shortcuts": {"<id>": "<key>", …}`.
//!
//! Ids and keys are the screen's text (`meloet_protocol::Shortcut`); this keeps one key to
//! one id and nothing more. An entry that is not a string (one a newer meloet wrote in
//! another shape) is kept as it is and written back, but not shown.

use std::collections::BTreeMap;

use meloet_protocol::{SHORTCUT_ID_MAX, SHORTCUT_KEY_MAX, SHORTCUTS_MAX, Shortcut};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shortcuts {
    keys: BTreeMap<String, String>,
    other: Map<String, Value>,
}

impl Shortcuts {
    pub fn from_disk(fields: Map<String, Value>) -> Shortcuts {
        let mut kept = Shortcuts::default();
        for (id, value) in fields {
            match value {
                Value::String(key) if kept.fits(&id, &key) && !kept.taken(&id, &key) => {
                    kept.keys.insert(id, key);
                }
                Value::String(_) => {}
                other => {
                    kept.other.insert(id, other);
                }
            }
        }
        kept
    }

    pub fn to_disk(&self) -> Map<String, Value> {
        let mut fields = self.other.clone();
        for (id, key) in &self.keys {
            fields.insert(id.clone(), Value::String(key.clone()));
        }
        fields
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.other.is_empty()
    }

    fn fits(&self, id: &str, key: &str) -> bool {
        !id.is_empty()
            && id.len() <= SHORTCUT_ID_MAX
            && !key.is_empty()
            && key.len() <= SHORTCUT_KEY_MAX
            && (self.keys.contains_key(id) || self.keys.len() + self.other.len() < SHORTCUTS_MAX)
    }

    fn taken(&self, id: &str, key: &str) -> bool {
        self.keys.iter().any(|(i, k)| k == key && i != id)
    }

    /// Whether anything changed.
    pub fn set(&mut self, id: &str, key: Option<&str>) -> bool {
        match key {
            None => self.keys.remove(id).is_some() | self.other.remove(id).is_some(),
            Some(key) if self.keys.get(id).map(String::as_str) == Some(key) => false,
            Some(key) if !self.fits(id, key) || self.taken(id, key) => false,
            Some(key) => {
                self.other.remove(id);
                self.keys.insert(id.to_owned(), key.to_owned());
                true
            }
        }
    }

    /// Whether anything changed.
    pub fn reset(&mut self) -> bool {
        let had = !self.is_empty();
        *self = Shortcuts::default();
        had
    }

    pub fn view(&self) -> Vec<Shortcut> {
        (self.keys.iter())
            .map(|(id, key)| Shortcut {
                id: id.clone(),
                key: key.clone(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn of(value: Value) -> Shortcuts {
        match value {
            Value::Object(fields) => Shortcuts::from_disk(fields),
            _ => unreachable!(),
        }
    }

    #[test]
    fn one_key_to_one_id() {
        let mut s = Shortcuts::default();
        assert!(s.set("menu.mixer", Some("Shift+M")));
        assert!(!s.set("menu.mixer", Some("Shift+M")), "the same again");
        assert!(!s.set("menu.loop", Some("Shift+M")), "taken by another id");
        assert!(s.set("menu.mixer", Some("Mod+Shift+M")), "moved");
        assert!(s.set("menu.loop", Some("Shift+M")), "free again");
        assert!(!s.set("", Some("K")));
        assert!(!s.set("menu.loop", Some("")));
        assert!(!s.set(&"x".repeat(SHORTCUT_ID_MAX + 1), Some("K")));
        assert!(!s.set("menu.loop", Some(&"x".repeat(SHORTCUT_KEY_MAX + 1))));
        assert!(s.set("menu.loop", None));
        assert!(!s.set("menu.loop", None));
        assert_eq!(
            s.view(),
            vec![Shortcut {
                id: "menu.mixer".into(),
                key: "Mod+Shift+M".into(),
            }]
        );
        assert!(s.reset());
        assert!(!s.reset());
        assert!(s.view().is_empty());
    }

    #[test]
    fn at_most_the_limit() {
        let mut s = Shortcuts::default();
        for i in 0..SHORTCUTS_MAX {
            assert!(s.set(&format!("id{i}"), Some(&format!("K{i}"))));
        }
        assert!(!s.set("one.more", Some("Mod+1")));
        assert!(s.set("id0", Some("Mod+1")), "a kept id can change");
    }

    #[test]
    fn what_a_newer_meloet_wrote_is_kept() {
        let disk = json!({
            "menu.mixer": "Shift+M",
            "newer.operation": "Mod+Alt+N",
            "newer.shape": {"keys": ["Mod+1", "Mod+2"]},
            "zz.same": "Shift+M",
            "bad.empty": ""
        });
        let s = of(disk);
        assert_eq!(s.view().len(), 2, "{s:?}");
        assert_eq!(
            Value::Object(s.to_disk()),
            json!({
                "menu.mixer": "Shift+M",
                "newer.operation": "Mod+Alt+N",
                "newer.shape": {"keys": ["Mod+1", "Mod+2"]}
            })
        );
        let mut s = s;
        assert!(s.set("newer.shape", Some("Mod+3")), "set by hand: a key");
        assert!(s.set("newer.operation", None));
        assert_eq!(
            Value::Object(s.to_disk()),
            json!({"menu.mixer": "Shift+M", "newer.shape": "Mod+3"})
        );
    }
}
