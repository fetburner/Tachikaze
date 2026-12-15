//! 文字列で見つけられる設計違反の検査。いずれも違反してもエラーにならず、結果だけが静かに壊れる。
//!
//! コメント行（`//`・`#` で始まる行）は説明として言及してよいので対象外にする。

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn collect(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if !p.ends_with("tests/fixtures") {
                collect(&p, exts, out);
            }
        } else if p.extension().is_some_and(|x| exts.iter().any(|e| x == *e)) {
            out.push(p);
        }
    }
}

/// `(ファイル, 行番号, 行)` のうちコメントでない行。
fn code_lines(files: &[PathBuf]) -> Vec<(String, usize, String)> {
    let mut out = Vec::new();
    for f in files {
        let text = fs::read_to_string(f).unwrap();
        for (no, line) in text.lines().enumerate() {
            let t = line.trim_start();
            if t.starts_with("//") || t.starts_with('#') && !t.starts_with("#[") {
                continue;
            }
            let rel = f.strip_prefix(root()).unwrap().display().to_string();
            out.push((rel, no + 1, line.to_string()));
        }
    }
    out
}

fn find(files: &[PathBuf], pred: impl Fn(&str) -> bool) -> Vec<String> {
    code_lines(files)
        .into_iter()
        .filter(|(f, _, l)| f != "tests/lint.rs" && pred(l))
        .map(|(f, n, l)| format!("{f}:{n}: {}", l.trim()))
        .collect()
}

/// 無劣化の検証に md5 を使わない。`h264_mp4toannexb` が IDR ごとに SPS/PPS を再挿入するため、
/// バイト数が一致してもハッシュがずれる。ffprobe の `-show_data_hash CRC32` でパケット単位に比べる
/// （`src/verify.rs::verify_audio_packets_with_ffprobe`）。
#[test]
fn verification_does_not_use_md5() {
    let mut files = Vec::new();
    for d in ["src", "tests", "scripts"] {
        collect(&root().join(d), &["rs", "sh"], &mut files);
    }
    let hits = find(&files, |l| l.to_ascii_lowercase().contains("md5"));
    assert!(
        hits.is_empty(),
        "md5 ではなくパケット単位の CRC32 で比べる:\n{}",
        hits.join("\n")
    );
}

/// 切り出しを時間指定（`ffmpeg -t`）で行わない。B フレームの並べ替え深度ぶん余分に取り込み、
/// フレーム数は合っているのに表示順に穴が空く。切り出しは `src/plan.rs::keep_list` のパケット数で行う。
#[test]
fn cut_is_not_time_based() {
    let mut files = Vec::new();
    collect(&root().join("src"), &["rs"], &mut files);
    let hits = find(&files, |l| l.contains("\"-t\""));
    assert!(
        hits.is_empty(),
        "時間指定で切り出さない（パケット数で切る）:\n{}",
        hits.join("\n")
    );
}

/// 解析側は mp4 を読まない。キーフレーム位置を `.dtvi` から取る設計にしてあり、mp4 から取ると
/// 解析とカットが結合する。
#[test]
fn analysis_side_does_not_read_mp4() {
    let r = root().join("src");
    let mut files = vec![r.join("analyze.rs"), r.join("gate.rs"), r.join("review.rs")];
    collect(&r.join("report"), &["rs"], &mut files);
    collect(&r.join("logo"), &["rs"], &mut files);
    let hits = find(&files, |l| l.contains("mp4io") || l.contains("mp4_atom"));
    assert!(
        hits.is_empty(),
        "解析側から mp4 を読んでいる:\n{}",
        hits.join("\n")
    );
}
