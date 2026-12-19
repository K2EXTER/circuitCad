//! The wording changed from the inspector: `ui-text.tsv` beside the style sheet, one change a line (`the text in the code<TAB>the text
//! to show`, `i18n::parse_overrides`). Shown at once on the Japanese screen (`i18n::set_overrides`: `tr`, `tr_dyn`, `trf!` look there
//! first), read again when saved like the sheet. A change is a trial: `python tools/apply_ui_text.py` writes them into the code (and
//! the keys of the English tables) and empties the file.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

/// When the file was last read (`None`: not yet; `Some(None)`: there was none).
static SEEN: Mutex<Option<Option<SystemTime>>> = Mutex::new(None);

/// The wording file beside a sheet.
pub fn file_beside(sheet: &Path) -> PathBuf {
    sheet.with_file_name("ui-text.tsv")
}

/// Every half second from `style::tick`: the file read again when it changed. A message for the status line, except on the first look.
pub fn check(sheet: &Path) -> Option<String> {
    let path = file_beside(sheet);
    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let first = seen.is_none();
    if *seen == Some(modified) {
        return None;
    }
    *seen = Some(modified);
    let pairs = i18n::parse_overrides(&std::fs::read_to_string(&path).unwrap_or_default());
    i18n::set_overrides(&pairs);
    (!first).then(|| format!("文言の変更を読み直しました ({} か所): {}", pairs.len(), path.display()))
}

/// The text `key` (as written in the code) shown as `new`, or as it is written again (`None`): the file changed and read at once.
pub fn set(key: &str, new: Option<&str>) -> Result<PathBuf, String> {
    let path = file_beside(&super::writable_file()?);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let text = with_change(&old, key, new);
    std::fs::write(&path, &text).map_err(|e| format!("文言の変更を書けません ({}): {e}", path.display()))?;
    i18n::set_overrides(&i18n::parse_overrides(&text));
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::fs::metadata(&path).and_then(|m| m.modified()).ok());
    Ok(path)
}

const HEAD: &str = "# 画面の文言の変更 (見た目の調査の窓で書いたもの)。1 行 1 か所: コードの文<TAB>出す文 (改行は \\n)\n# コードに入れるには: python tools/apply_ui_text.py\n";

/// The file's text with the line of `key` replaced, added or (with `None`) taken away.
fn with_change(old: &str, key: &str, new: Option<&str>) -> String {
    let mut lines: Vec<String> = old.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect();
    let mine = |l: &str| !l.starts_with('#') && i18n::parse_overrides(l).first().is_some_and(|(k, _)| k == key);
    lines.retain(|l| !mine(l));
    if let Some(n) = new.filter(|n| *n != key) {
        lines.push(i18n::override_line(key, n));
    }
    if !lines.iter().any(|l| l.starts_with('#')) && lines.iter().any(|l| !l.starts_with('#')) {
        return format!("{HEAD}{}\n", lines.join("\n"));
    }
    if lines.is_empty() { String::new() } else { format!("{}\n", lines.join("\n")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_added_replaced_and_taken_away() {
        let one = with_change("", "計算", Some("実行"));
        assert!(one.starts_with('#'), "the head explains the file");
        assert_eq!(i18n::parse_overrides(&one), vec![("計算".to_string(), "実行".to_string())]);
        let two = with_change(&one, "保存", Some("書き込む\n(Ctrl+S)"));
        let three = with_change(&two, "計算", Some("走らせる"));
        assert_eq!(i18n::parse_overrides(&three), vec![("保存".into(), "書き込む\n(Ctrl+S)".into()), ("計算".into(), "走らせる".into())]);
        let back = with_change(&three, "保存", None);
        assert_eq!(i18n::parse_overrides(&back).len(), 1);
        assert_eq!(i18n::parse_overrides(&with_change(&back, "計算", Some("計算"))).len(), 0, "the same text is no change");
    }
}
