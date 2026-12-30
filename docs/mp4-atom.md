# mp4-atom クレートの使い方

→ 選定理由: [tech-stack.md](tech-stack.md)

mp4 の読み書きコードを書くときはこの文書を読む。**検証は主に実ファイル（H.264 + Opus / AAC）で行った。** H.265 は [measurements.md](measurements.md)「映像コーデック別の検証状況」を参照。実装は `src/mp4io/`（`read.rs` / `write.rs` / `order_map.rs` / `support.rs`）にある。手順と入力検証は各関数の doc comment とテストが正。

## なぜこのクレートか

本ツールはコーデックを理解する必要がない。理想は **`stsd` を不透明なバイト列としてコピーすること**。`mp4-atom` はサンプル表（`stsz` / `stsc` / `stco` / `co64` / `stts` / `ctts` / `stss`）を公開するので、読み書きを純 Rust で書ける。ただし sample entry の生バイト保持は未対応（下記「`stsd` sample entry の再 encode による情報欠落」）。

- 未知の sample entry は `Codec::Unknown(FourCC, Vec<u8>)` で本体を保持するが、0.17 でも encode 時に `UnknownCodec` エラーになる（`stsd/mod.rs`）
- 未知アトムは `Any::Unknown(FourCC, Vec<u8>)` で不透明なバイト列として保持する

### 映像トラックとして扱う Codec

判定は `src/mp4io/read.rs::is_video_codec` の allowlist が唯一の基準（`Avc1` / `Avc3` / `Hvc1` / `Hev1`）。このうち `cut` と `prepare` が通すのは `Avc1` と `Hvc1` だけで、`Avc3` と `Hev1` は `src/mp4io/support.rs::check_no_unsupported_codecs` が理由を添えて拒否する。サンプル内のパラメータセットが途中で変わりうるためである。

コーデックを問わず、入力はクローズド GOP に限る（`src/mp4io/support.rs::check_closed_gop`）。どこまで実際に確かめたかは [measurements.md](measurements.md)「映像コーデック別の検証状況」。

### 音声トラックとして扱う Codec

判定は `src/mp4io/read.rs::is_audio_codec` の allowlist が唯一の基準（拒否する Codec と理由も同関数の doc comment）。E2E で実検証済みか、認識のみかは [measurements.md](measurements.md)「音声コーデック別の検証状況」。

## 検証済みの事実

`moov` を decode → encode すると**バイト一致しない**。実測では decode 前が 3,174,871。encode 後は 3,174,931（+60 bytes）。サンプルテーブルはこちらで作り直すので問題にならないが、「ラウンドトリップがバイト一致する」ことを前提にしたコードを書かないこと。

## `stsd` sample entry の再 encode による情報欠落

`mp4-atom` は encode 時に sample entry を正規化する。子 box は crate 側の固定順になり、`esds` の長さ表現は最小バイト数に直る。QuickTime sound description v1/v2 は v0 で書き戻される（0.16 と 0.17 で同じ）。

- 未知の子 box は捨てる。`btrt` を保持する field が無い Codec（`Ac3` / `Eac3` / `Flac` / `Samr`）は cut を通るので、`btrt` の欠落は実際に起きうる
- 常に v2 の `Lpcm` や `chan` / `clap` を持つ entry は、cut で気付かず情報を失いうる。QuickTime `.mp3` は同じ理由で `cut` / `prepare` が拒否する
- **Opus 多チャンネル（channel mapping family 1 以上）の cut 出力は未検証。** フィクスチャが無く、拒否もしない

対策の方針は決定済みで、出力 `stsd` に元のバイト列をそのままコピーする。
