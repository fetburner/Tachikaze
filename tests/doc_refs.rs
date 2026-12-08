//! 文書とコードの間の参照が実在するかを検査する。
//!
//! 文書の改名・節名の変更・識別子の削除をしても、参照する側はエラーを出さずに古いまま残る。
//! 次の3種類の参照を、`CLAUDE.md`・`README.md`・`docs/`・`.github/`・`src/`・`tests/` から集めて確かめる。
//!
//! - `X.md「節」`（間に `` ` ``・`)`・` の` があってもよい）: 節の文字列が X.md の本文にある
//! - `[..](相対パス)` と `` `docs/X.md` ``: ファイルがある
//! - `` `src/a/b.rs::name` ``: ファイルがあり、`name` が fn / struct / enum / const / static / mod /
//!   type / trait として定義されている

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn collect(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, ext, out);
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

fn sources() -> Vec<PathBuf> {
    let r = root();
    let mut v = vec![r.join("CLAUDE.md"), r.join("README.md")];
    collect(&r.join("docs"), "md", &mut v);
    collect(&r.join(".github"), "md", &mut v);
    collect(&r.join("src"), "rs", &mut v);
    collect(&r.join("tests"), "rs", &mut v);
    // この検査自身の doc comment は書式の例を含むので除く。
    v.retain(|p| p.is_file() && !p.ends_with("tests/doc_refs.rs"));
    v
}

fn rel(p: &Path) -> String {
    p.strip_prefix(root()).unwrap_or(p).display().to_string()
}

/// 強調・等幅・空白を除いた本文（節名の表記揺れのうち、これらだけは許す）。
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '`' | '*') && !c.is_whitespace())
        .collect()
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/')
}

/// `X.md` の解決先。参照元からの相対、リポジトリ直下、`docs/` の順に探す。
fn resolve_md(from: &Path, name: &str) -> Option<PathBuf> {
    let base = Path::new(name).file_name()?;
    [
        from.parent().map(|d| d.join(name)),
        Some(root().join(name)),
        Some(root().join("docs").join(base)),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.is_file())
}

#[test]
fn section_references_exist() {
    let mut broken = Vec::new();
    for file in sources() {
        let text = fs::read_to_string(&file).unwrap();
        for (no, line) in text.lines().enumerate() {
            let chars: Vec<char> = line.chars().collect();
            let mut i = 0;
            while i + 3 <= chars.len() {
                if chars[i..i + 3] != ['.', 'm', 'd']
                    || chars.get(i + 3).is_some_and(|c| c.is_ascii_alphanumeric())
                {
                    i += 1;
                    continue;
                }
                let mut s = i;
                while s > 0 && is_name_char(chars[s - 1]) {
                    s -= 1;
                }
                let name: String = chars[s..i + 3].iter().collect();
                let mut j = i + 3;
                while j < chars.len() && matches!(chars[j], '`' | ')' | ' ' | 'の') {
                    j += 1;
                }
                i += 3;
                if chars.get(j) != Some(&'「') {
                    continue;
                }
                let Some(len) = chars[j + 1..].iter().position(|&c| c == '」') else {
                    continue;
                };
                let section: String = chars[j + 1..j + 1 + len].iter().collect();
                let ok = resolve_md(&file, &name)
                    .map(|p| plain(&fs::read_to_string(p).unwrap()).contains(&plain(&section)))
                    .unwrap_or(false);
                if !ok {
                    broken.push(format!("{}:{}: {name}「{section}」", rel(&file), no + 1));
                }
            }
        }
    }
    assert!(
        broken.is_empty(),
        "参照先の節（文字列）が見つからない:\n{}",
        broken.join("\n")
    );
}

/// 他リポジトリの文書への言及（このリポジトリには無い）。
const EXTERNAL_DOCS: [&str; 1] = ["docs/index-format-v1.md"]; // dtvindex の仕様書

#[test]
fn file_references_exist() {
    let mut broken = Vec::new();
    for file in sources() {
        let text = fs::read_to_string(&file).unwrap();
        for (no, line) in text.lines().enumerate() {
            let mut targets = Vec::new();
            // Markdown のリンク（md ファイルのみ）
            if file.extension().is_some_and(|x| x == "md") {
                for part in line.split("](").skip(1) {
                    let t = part.split(')').next().unwrap_or("");
                    let t = t.split('#').next().unwrap_or("");
                    if !t.is_empty() && !t.contains("://") && !t.starts_with("mailto:") {
                        targets.push((t.to_string(), true));
                    }
                }
            }
            // `docs/X.md` 形式の言及
            for (k, _) in line.match_indices("docs/") {
                let rest: String = line[k..].chars().take_while(|&c| is_name_char(c)).collect();
                if let Some(end) = rest.find(".md") {
                    targets.push((rest[..end + 3].to_string(), false));
                }
            }
            for (t, relative) in targets
                .into_iter()
                .filter(|(t, _)| !EXTERNAL_DOCS.contains(&t.as_str()))
            {
                let found = if relative {
                    file.parent().unwrap().join(&t).exists()
                } else {
                    root().join(&t).exists()
                };
                if !found {
                    broken.push(format!("{}:{}: {t}", rel(&file), no + 1));
                }
            }
        }
    }
    assert!(
        broken.is_empty(),
        "参照先のファイルが無い:\n{}",
        broken.join("\n")
    );
}

#[test]
fn symbol_references_exist() {
    const KINDS: [&str; 8] = [
        "fn", "struct", "enum", "const", "static", "mod", "type", "trait",
    ];
    let mut broken = Vec::new();
    for file in sources() {
        let text = fs::read_to_string(&file).unwrap();
        for (no, line) in text.lines().enumerate() {
            for (k, _) in line.match_indices("src/") {
                if k > 0 && is_name_char(line[..k].chars().last().unwrap()) {
                    continue;
                }
                let rest = &line[k..];
                let Some(sep) = rest.find(".rs::") else {
                    continue;
                };
                let path = &rest[..sep + 3];
                if !path.chars().all(is_name_char) {
                    continue;
                }
                let name: String = rest[sep + 5..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                let ok = fs::read_to_string(root().join(path)).is_ok_and(|src| {
                    src.lines().any(|l| {
                        let words: Vec<&str> = l
                            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                            .filter(|w| !w.is_empty())
                            .collect();
                        words
                            .windows(2)
                            .any(|w| KINDS.contains(&w[0]) && w[1] == name)
                    })
                });
                if !ok {
                    broken.push(format!("{}:{}: {path}::{name}", rel(&file), no + 1));
                }
            }
        }
    }
    assert!(
        broken.is_empty(),
        "参照先の識別子が無い:\n{}",
        broken.join("\n")
    );
}
