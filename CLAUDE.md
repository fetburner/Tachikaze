# Tachikaze

mp4 に変換済みの録画を再エンコードせずに CM カットする Rust 製 CLI。

```console
$ cargo test
$ cargo test -- --ignored   # E2E（要 ffmpeg / ffprobe。フィクスチャは bash tests/fixtures/gen.sh で生成）
```
