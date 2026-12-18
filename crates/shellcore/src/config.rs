//! Minimal INI configuration: `key = value` lines, `[section]` headers
//! prefix keys as `section.key`, `#` and `;` start comments.

use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Config {
    values: HashMap<String, String>,
}

impl Config {
    pub fn parse(text: &str) -> Self {
        let mut values = HashMap::new();
        let mut section = String::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name.trim().to_lowercase();
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                let key = key.trim().to_lowercase();
                if key.is_empty() {
                    continue;
                }
                let key = if section.is_empty() {
                    key
                } else {
                    format!("{}.{}", section, key)
                };
                values.insert(key, value.trim().to_string());
            }
        }
        Self { values }
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(&key.to_lowercase()).map(String::as_str)
    }

    pub fn get_or<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.get(key).unwrap_or(default)
    }

    pub fn get_u32(&self, key: &str, default: u32) -> u32 {
        self.get(key).and_then(|v| v.parse().ok()).unwrap_or(default)
    }

    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        match self.get(key).map(str::to_lowercase).as_deref() {
            Some("1" | "true" | "yes" | "on") => true,
            Some("0" | "false" | "no" | "off") => false,
            _ => default,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections_comments_and_whitespace() {
        let cfg = Config::parse(
            "# comment\n[Taskbar]\nHeight = 44\n; note\nStartButtonWidth=120\n[Desktop]\nShowIcons = yes\n",
        );
        assert_eq!(cfg.get_u32("taskbar.height", 30), 44);
        assert_eq!(cfg.get_u32("taskbar.startbuttonwidth", 0), 120);
        assert!(cfg.get_bool("desktop.showicons", false));
        assert_eq!(cfg.get("missing"), None);
        assert_eq!(cfg.get_or("missing", "fallback"), "fallback");
    }

    #[test]
    fn malformed_lines_are_ignored() {
        let cfg = Config::parse("no equals sign\nkey = value\n=empty key\n");
        assert_eq!(cfg.get("key"), Some("value"));
        assert_eq!(cfg.get(""), None);
    }

    #[test]
    fn missing_file_yields_defaults() {
        let cfg = Config::load(Path::new("/definitely/not/here.ini"));
        assert_eq!(cfg.get_u32("anything", 7), 7);
        assert!(!cfg.get_bool("anything", false));
    }
}
