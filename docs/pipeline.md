# 処理パイプラインと外部ツールの入出力形式

処理の流れは `src/analyze.rs` と `src/auto.rs` の module doc が正。本ツールが読む形式（Trim / `detail.jls` / `.dtvi`）は `src/trim.rs` / `src/jls.rs` / `src/dtvi.rs` の module doc にある。ここにはコードから読み取れない外部ツール側の事情だけを書く。

## AviSynth が不要な理由

chapter_exe の Linux/macOS 版には **FFmpeg 直接入力モード**（dtvindex 経由）がある。README に実測比較が記載されている:

> MPEG-2 放送 TS 3 本を AviSynth+／L-SMASH Works 入力と比較した場合、無音・シーンチェンジ位置は ±30 フレームの範囲で 85.2% から 95.5% が対応し、最終フレーム番号の差は 0 から 3 フレームだった。**Logoframe および JoinLogoScp まで組み合わせた最終 Trim は、放送 TS 5 本すべてで AviSynth+ 入力と同一になった。**

中間の検出位置は多少ずれるが最終 Trim は一致する。macOS arm64 に AviSynth+ を用意する必要がない。

## 各ツールの入出力形式

すべてテキストで、**単位はフレーム番号**。

### chapter_exe の `-o` 出力（= join_logo_scp の `-inscp`）

```
CHAPTER01=00:00:01.602
CHAPTER01NAME=28フレーム  SCPos:63 62
CHAPTER02=00:00:09.343
CHAPTER02NAME=42フレーム ＿ SCPos:320 319
CHAPTER06=00:03:01.581
CHAPTER06NAME=30フレーム ★ SCPos:5458 5457
```

- `SCPos:<フレーム番号>` が無音シーンチェンジ位置
- 先頭の「Nフレーム」は無音の長さ
- `★` / `＿` / `＠` は候補の強さを示す印。`★` は 15 秒間隔で並んでいる候補（＝ CM の可能性が高い）

Amatsukaze 側では `-o` ではなく **stdout** を別に解析している（`CMAnalyze.hpp` で stdout をファイルに落とし、`mute N: a - b` と `SCPos: N` を正規表現で抽出）。本ツールでは `-o` 出力を join_logo_scp に渡すだけでよい。

### logoframe の出力（= join_logo_scp の `-inlogo`）

Amatsukaze の `LogoScan.hpp` が生成する形式で、自前実装（`src/logo/interval.rs`）も同じ形式で書く:

```
  1234 S 0 ALL   1220   1250     ← ロゴ開始: 最良位置 1234、可能性範囲 1220〜1250
  8765 E 0 ALL   8750   8780     ← ロゴ終了: 最良位置 8765、可能性範囲 8750〜8780
```

最良位置だけでなく**可能性の範囲**を渡すのが要点。join_logo_scp 側は `rise` / `rise_l` / `rise_r` / `fall` / `fall_l` / `fall_r` として受け取る（`JlsDataset::displayLogo()` のデバッグ出力で確認できる）。

join_logo_scp 側の挙動で、`-inlogo` を渡すかどうかの判断に効くもの:

- `-inlogo` を省略すると**全フレームがロゴ表示中とみなす**。よって `:L` ラベルは「ロゴあり」ではなく「情報なし」を意味する
- 空の logoframe ファイルを渡すと、警告を出したうえで同じく全フレームをロゴ表示中として扱う。そのため出力が空のときも `-inlogo` を渡さない（`src/analyze.rs::inlogo_decision`）

## Amatsukaze 側の対応実装（アルゴリズム参照用）

移植はしないが、同等処理の参照先として:

| 処理 | 場所 |
|---|---|
| Trim パース | `CMAnalyze.hpp::readTrimAVS` |
| シーンチェンジ抽出 | `CMAnalyze.hpp`（`mute N: a - b` と `SCPos: N` を正規表現で抽出） |
| チャプター生成 | `CMAnalyze.hpp::MakeChapter` |
| フレーム番号の写像 | `CMAnalyze.hpp`（`lower_bound` で切り詰め後の番号へ変換） |
| 音声の同期追従 | `StreamReform.hpp::fillAudioFrames` |
| Mux コマンド組み立て | `TranscodeSetting.hpp::makeMuxerArgs` |
