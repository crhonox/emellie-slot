//! A port's own picture, for the Pocket's screen when the card has no label of its own for it.
//! A PortMaster port comes as its script in Games/PORTS and a folder beside it whose port.json
//! names the script among its items and the port's screenshot among its images.

use std::path::{Path, PathBuf};

/// The screenshot of the port `script` starts: the port.json in a folder beside it that lists
/// it, that port's `attr.image.screenshot`, screenshot.png when it names none.
pub(crate) fn screenshot(script: &Path) -> Option<PathBuf> {
    let dir = script.parent()?;
    let item = json_string(script.file_name()?.to_str()?);
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let folder = entry.path();
        if !folder.is_dir() || crate::scan::is_hidden(&folder) {
            continue;
        }
        let Ok(json) = std::fs::read_to_string(folder.join("port.json")) else {
            continue;
        };
        if !items(&json).is_some_and(|items| items.contains(&item)) {
            continue;
        }
        let name = value_of(&json, "screenshot").unwrap_or_else(|| "screenshot.png".into());
        // a plain file of the port's folder, never a way out of it
        if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
            return None;
        }
        return Some(folder.join(name)).filter(|p| p.is_file());
    }
    None
}

/// `s` as a JSON string, quotes included, as port.json writes a name.
fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The `"items": [...]` list of a port.json, as its text.
fn items(json: &str) -> Option<&str> {
    let at = json.find("\"items\"")?;
    let rest = &json[at..];
    let open = rest.find('[')?;
    let close = rest[open..].find(']')?;
    Some(&rest[open..open + close])
}

/// The string value of `"key": "value"`, the first of that key, unescaped of its quotes only.
fn value_of(json: &str, key: &str) -> Option<String> {
    let at = json.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = json[at..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(dir: &Path, folder: &str, json: &str, shot: Option<&str>) {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
        std::fs::write(dir.join(folder).join("port.json"), json).unwrap();
        if let Some(shot) = shot {
            std::fs::write(dir.join(folder).join(shot), b"png").unwrap();
        }
    }

    const APOTRIS: &str = r#"{"version": 4, "name": "apotris.zip",
        "items": ["Apotris.sh", "apotris/"], "items_opt": null,
        "attr": {"title": "Apotris", "image": {"screenshot": "screenshot.png", "covers": []}}}"#;

    #[test]
    fn a_port_shows_the_screenshot_of_the_folder_that_lists_its_script() {
        let t = tempfile::tempdir().unwrap();
        port(t.path(), "apotris", APOTRIS, Some("screenshot.png"));
        port(
            t.path(),
            "taisei",
            r#"{"items": ["Taisei Project.sh", "taisei/"], "attr": {"image": {"screenshot": "shot.jpg"}}}"#,
            Some("shot.jpg"),
        );
        assert_eq!(
            screenshot(&t.path().join("Apotris.sh")),
            Some(t.path().join("apotris/screenshot.png"))
        );
        assert_eq!(
            screenshot(&t.path().join("Taisei Project.sh")),
            Some(t.path().join("taisei/shot.jpg"))
        );
    }

    #[test]
    fn no_picture_when_none_lists_it_or_its_picture_is_missing_or_outside() {
        let t = tempfile::tempdir().unwrap();
        port(t.path(), "apotris", APOTRIS, None);
        assert_eq!(screenshot(&t.path().join("Apotris.sh")), None);
        assert_eq!(screenshot(&t.path().join("Other.sh")), None);
        port(
            t.path(),
            "bad",
            r#"{"items": ["Bad.sh"], "attr": {"image": {"screenshot": "../../x.png"}}}"#,
            None,
        );
        assert_eq!(screenshot(&t.path().join("Bad.sh")), None);
    }

    #[test]
    fn a_name_is_matched_whole_with_its_quotes() {
        let t = tempfile::tempdir().unwrap();
        port(
            t.path(),
            "simon",
            r#"{"items": ["Castlevania 2 Simon's Quest Revamped.sh", "simonsqrev/"]}"#,
            Some("screenshot.png"),
        );
        assert!(screenshot(&t.path().join("Castlevania 2 Simon's Quest Revamped.sh")).is_some());
        assert_eq!(screenshot(&t.path().join("Revamped.sh")), None);
    }
}
