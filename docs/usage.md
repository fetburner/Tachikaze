# 使い方

README の「最短の使い方」の続きとして、各コマンドの詳しい挙動、ファイルの置き場所、exit code、未対応の入力、既知の制限をまとめる。オプションの一覧は `tachikaze <コマンド> --help` でも見られる。

## コマンド一覧

| コマンド | 何をするか |
|---|---|
| `prepare` | elst 除去・字幕トラック除去・字幕抽出を1回の ffmpeg 呼び出しにまとめる（`cut` が拒否する構成の前処理） |
| `analyze` | 外部3ツールを走らせて Trim リストを作る。`--report` で診断と gate 判定を出す |
| `cut` | Trim をキーフレーム境界へ丸め、mp4 を再エンコードせずに切り出す |
| `remap-subs` | 字幕サイドカーの時刻を cut 後のタイムラインへ張り替える |
| `auto` | `prepare`→`analyze`→gate→`cut`→`remap-subs` を対話なしで実行する（`--mark` のときは `cut` の代わりに `mark`） |
| `make-logo` | 入力とロゴ矩形から `.lgd`（ロゴデータ）を作る |
| `review` | `analyze` の結果を確認・修正する HTML（キーフレームのサムネイル付き）を作る |
| `mark` | 録画を切らず、CM 区間の位置を `.edl`（Kodi 形式）と、チャプターを足した mp4 に書き出す |

**解析とカットは別のコマンドに分かれている。** CM 検出には見逃しがあるため（[jls-settings.md](jls-settings.md)）、`analyze` と `cut` のあいだで目視確認と手動修正を挟めるようにしてある。どのコマンドも入力は1本で、複数ファイルはシェルのループで回す（下記「auto」）。

## prepare

```console
$ tachikaze prepare IN.mp4 [--subs PATH] [--cache-dir DIR]
```

elst（edit list）の除去、字幕トラックの除去、字幕の抽出を1回の ffmpeg 呼び出しで行う。`cut` は elst 付き・字幕トラック付きの入力を拒否するので（下記「未対応の入力」）、その回避策をここにまとめてある。`auto` は自動で実行する。

- 出力は入力の隣ではなく、入力ごとのキャッシュ（`input_prepared.mp4`、字幕は `subs.ass` か `subs.srt`）に書く。入力ファイルは書き換えない。書いた場所は stderr に出る
- elst も字幕も無ければ ffmpeg を呼ばず、入力をそのまま使う
- 映像2本以上・音声2本以上の入力はエラーで止まる。黙って1本目だけを残すと、二重音声放送などで音声が欠けるため
- 字幕トラックが2本以上ある場合はエラーにせず、警告のうえ先頭の1本だけを抽出する
- `--subs PATH` を指定すると、mp4 内蔵の字幕を抽出する代わりに、指定したファイルを字幕サイドカーとして使う。ARIB 字幕から作った外部の `.ass` は、mp4 内の字幕よりスタイル情報が多いことがあるため。指定しても字幕トラックの除去は行う

## analyze

```console
$ tachikaze analyze IN.mp4 [-o trim.avs|-] [--report] [--cache-dir DIR]
                           [--jls-set KEY=VALUE]... [--jl-file FILE]
                           [--logo FILE.lgd | --no-logo] [--logo-dir DIR]
                           [--logo-ffmpeg-input-arg=<ARG>]... [--logo-ffmpeg-vf=<FILTER>]
```

`dtvindex build`、`chapter_exe`、ロゴ検出、`join_logo_scp` の順に実行し、Trim リスト（`trim.avs`）を作る。成果物（`.dtvi` / `trim.avs` / `detail.jls`）はキャッシュに残る。`cut` の `--dtvi`、`review`、`mark` は、指定が無ければこれを使う。

- `-o` は省略できる。省略するとキャッシュにだけ書き、その場所を stderr に出す
- `-o -` は `trim.avs` を標準出力へ書く。診断はすべて stderr に出るので、`tachikaze analyze IN.mp4 -o - | tachikaze cut IN.mp4 --trim - -o OUT.mp4` のようにパイプで繋げる
- `join_logo_scp` には `-set autocm_sub 11 -set param_cuttr 1` を既定で渡す。`--jls-set KEY=VALUE` で上書き・追加でき、`--jl-file` で JL コマンドファイルを差し替えられる。値の意味と調整方法は [jls-settings.md](jls-settings.md)
- 結果を人手で直したい場合は、`trim.avs` を編集して `cut` に渡すか、`review` の確認画面を使う

### --report と gate 判定

`--report` を付けると、次の診断を stderr に出す。

- 各カット境界とキーフレームの距離
- キーフレームへ丸めたことで余分に残る合計秒数
- 見逃し候補の警告（既知の CM ブロックと同じ長さなのに切られていない区間）
- gate 判定

**gate** は「このまま切ってよいか」の機械判定で、`auto` はこれを見て `cut` に進むかを決める。見逃し候補が1件以上ある場合と、除去するフレームが0の場合に「疑わしいので止める」と判定する。保持率などの他の値は参考として表示するだけである。見逃し候補の判定が効かない番組もあるため、gate が止めないことは検出が正しい保証ではない。

### ロゴ検出

ロゴ検出の結果を `join_logo_scp` に渡すと、CM 判定の精度が上がる。指定方法は3通りある。

| 指定 | 挙動 |
|---|---|
| どちらも省略（既定） | 入力自身からロゴを自動推定する（下記） |
| `--logo FILE.lgd` | 指定した `.lgd` で検出する。`.lgd` は `make-logo` で作る |
| `--no-logo` | ロゴ検出をしない |

既定の自動推定は次の順に進む。各段階の結果（辞書に当たったか、候補とその評価値、何番目の候補で成功したか、検出したフレームの割合など）は stderr に出る。

1. まずロゴ無しで `join_logo_scp` を1回走らせ、その結果を保持する
2. ロゴ辞書に、解像度が一致する学習済みの `.lgd` があれば、それで検出を試す。成功すればここで決まる
3. 辞書で決まらなければ、手順1の結果を手がかりに入力からロゴ矩形の候補を推定し、先頭から最大5件まで学習と検出を試す
4. 成功した候補の `.lgd` を辞書に保存し、ロゴ付きで `join_logo_scp` をもう1回走らせて最終結果にする。全候補が失敗したら手順1の結果を使う

ロゴの検出結果は、検出したフレームの割合が閾値以上のときだけ `join_logo_scp` に渡す。閾値は 0.1 で、7分以下の映像では 0.03 である。下回った場合は、誤ったロゴ情報で判定を崩すよりロゴ無しの結果を選ぶ。

- ロゴ辞書の場所は `--logo-dir` で変えられる（既定の場所は下記「ファイルの置き場所」）。`--logo` / `--no-logo` を指定したときは辞書を読み書きしない
- ロゴ用の ffmpeg 設定（ハードウェアデコードなど）の上書きは README「ロゴ用 ffmpeg の上書き」を参照。`--no-logo` とは併用できない
- `.dtvi` のフレーム数と、ロゴ検出で読んだフレーム数が食い違う場合は、`join_logo_scp` を走らせずに止まる

自動推定の限界は下記「既知の制限」と、[jls-settings.md](jls-settings.md)「既知の失敗モード: ロゴ検出」にある。

## cut

```console
$ tachikaze cut IN.mp4 --trim trim.avs|- -o OUT.mp4 [--dtvi work.mp4.dtvi] [--cache-dir DIR]
                       [--snap outward|inward] [--cm-output CM.mp4]
                       [--video-only] [--verify] [--segment-map PATH]
```

Trim の境界をキーフレームへ丸め、映像と音声のパケットを再エンコードせずにコピーして書き出す。書き出した後に自己検証（パケット数、表示順の連続性、区間ごとの音声の位置など）を行い、通った場合だけ `-o` のパスへ置く。検証に失敗するとエラーで止まり、出力は作られない。

- `--snap outward`（既定）は保持区間を外側へ広げて丸める。本編を欠かさない代わりに、カット境界あたり平均 2.1〜2.5 秒の CM が残る。`--snap inward` は内側へ丸めるので CM は残らないが、本編の端が最大でキーフレーム間隔ぶん欠ける
- `--cm-output CM.mp4` は、除去した側（CM 側）を別ファイルに書く。検出が本編を切りすぎていないかを目視で確かめるためのもの。保持側と CM 側でフレームの過不足が無いことも検査する。`--snap inward` とは併用できない
- `--verify` は、ffprobe でパケット単位の CRC32 を比べ、出力のパケットが入力とビット一致することを追加で確かめる
- `--video-only` は音声を出力しない
- `--trim -` は Trim リストを標準入力から読む
- `--dtvi` は省略できる。同じ入力に `analyze` を実行していれば、キャッシュから `work.mp4.dtvi` を見つける。見つからなければ `analyze` の実行例を添えて止まる。`.dtvi` はオープン GOP の判定と自己検証に必須で、省略できるのはパスの指定だけである
- 成功すると、区間マップ（丸めた後の境界と出力上の開始時刻）をキャッシュの `work.mp4.segmap.json` に書く。`remap-subs` がこれを使う。`--segment-map PATH` で別の場所にも書ける

## remap-subs

```console
$ tachikaze remap-subs IN.mp4 [--segment-map PATH] [--subs PATH] [-o OUT.ass|OUT.srt] [--cache-dir DIR]
```

字幕サイドカー（`.ass` / `.ssa` / `.srt`）の時刻を、`cut` の区間マップを使って cut 後のタイムラインへ張り替える。

- 区間マップと字幕は、指定が無ければキャッシュから探す（字幕は `prepare` が書いた `subs.ass`、次に `subs.srt`）
- 字幕の各行を、ずらす（保持区間に収まる）、捨てる（CM に完全に含まれる）、切り詰める（境界を跨ぐ）のどれかに分け、それぞれの件数をログに出す。時刻以外の内容はそのまま残す
- `-o` を省略すると、入力の隣に `<入力の stem>_CMcut.<字幕の拡張子>` を書く

## auto

```console
$ tachikaze auto IN.mp4 -o OUT.mp4 [--cm-output CM.mp4] [--ignore-gate] [-f|--force]
                 [--mark [--edl-only]] [--analyze-only] [--no-subtitles]
                 [--snap outward|inward] [--verify] [--cache-dir DIR]
                 [--jl-file FILE] [--jls-set KEY=VALUE]...
                 [--logo FILE.lgd | --no-logo] [--logo-dir DIR]
                 [--logo-ffmpeg-input-arg=<ARG>]... [--logo-ffmpeg-vf=<FILTER>]
```

`prepare` → `analyze` → gate 判定 → `cut` → `remap-subs` を対話なしで実行する。各ステップは単体のコマンドと同じ処理である。

- **gate が止めたとき**は `cut` せずに exit code 3 で終わり、`trim.avs` のパス、確認画面を作る `review` のコマンド例、「直して `cut` する」コマンド例を出す。`review` は自動では実行しない
- `--ignore-gate` は gate の判定だけを無視して `cut` へ進む。`cut` の自己検証や `.dtvi` が必須であることは変わらない
- `--analyze-only` は gate 判定までで止め、`cut` に進まない。止まったときと同じコマンド例を出す。gate が疑わしいと判定していれば、`--ignore-gate` があっても exit code は 3 になる
- `-o` は必須。字幕があれば、`-o` と同じ stem の `.ass` / `.srt` を隣に書く。CM 側は `--cm-output` を指定したときだけ出す
- 字幕の張り替えに失敗するとエラーで止まる（本編だけを出して字幕を黙って落とさないため）。字幕が不要なら `--no-subtitles` を付ける
- **既存の出力があればスキップする**。本編・CM 側・字幕サイドカーのどれかが既にあると、その入力を処理せずに exit code 0 で終わる。上書きするには `-f` / `--force` を付ける。例外として、字幕トラックのある入力で字幕サイドカーだけが欠けている場合は、前回の失敗とみなしてやり直す
- `analyze` はキャッシュがあっても毎回実行する。キャッシュはパスだけで入力を区別するため、同じパスの別の録画に古い結果を使わないようにしている
- `--logo` などのロゴ関係のオプションは、そのまま `analyze` に渡す

**`--mark`** を付けると、`cut` と `remap-subs` の代わりに `mark` と同じ処理を元の録画に対して行う。

- `-o OUT.mp4` はチャプター付きの mp4 と隣の `OUT.edl` を書く。`--mark --edl-only` は `-o` を取らず、入力の隣に `<stem>.edl` だけを書く
- スキップ判定の対象は `OUT.mp4` と `OUT.edl`（`--edl-only` では `<stem>.edl`）
- `--cm-output`・`--snap`・`--verify`・`--no-subtitles` とは併用できない（exit code 2）

複数ファイルはシェルのループで回す。出力名を `_CMcut.mp4` で終わる名前に固定し、前回の出力を `*.mp4` の glob で再び取り込まないように `case` で除く。

```console
$ for f in *.mp4; do
    case "$f" in *_CMcut.mp4) continue;; esac
    tachikaze auto "$f" -o "${f%.mp4}_CMcut.mp4"
  done
```

## make-logo

```console
$ tachikaze make-logo IN.mp4 --rect x,y,w,h -o OUT.lgd [--threshold N]
                      [--logo-ffmpeg-input-arg=<ARG>]... [--logo-ffmpeg-vf=<FILTER>]
```

入力とロゴ矩形だけから、ロゴ検出に使う `.lgd`（Amatsukaze 形式のロゴデータ）を作る。`.dtvi` も外部3ツールも使わない。`analyze` / `auto` は既定でロゴ矩形を自動推定するので、このコマンドは矩形を手で指定したいときに使い、できた `.lgd` を `--logo` に渡す。

- `--rect` は映像の左上を原点とする表示ピクセル座標。2の倍数に丸め、丸めた場合は stderr に知らせる。ロゴそのものより少し広めに取ると学習しやすい
- 矩形の外周1ピクセルが単色のフレームだけを学習に使う。外周の最大値と最小値の差が `--threshold`（既定 12）を超えるフレームは除く
- 入力全体を使う。CM 区間だけを使うと「ロゴが無い」ロゴデータになるため、区間を絞る引数は無い
- 学習に使えたフレーム数を stderr に出す。使えたフレームが4未満の場合と、計算結果が数値として壊れた場合は、ロゴデータを書かずに失敗する

## review

```console
$ tachikaze review IN.mp4 [-o OUT.mp4] [--cache-dir DIR]
```

`analyze` のキャッシュから、CM 検出の結果を確認・修正する HTML を作る。`analyze` は実行しないので、先に `analyze`（または `auto --analyze-only`）を実行しておく。必要なファイルが無ければ `analyze` の実行例を添えて止まる。

- 出力はキャッシュ内の `review/index.html` と、キーフレームのサムネイル `review/thumbs/00001.jpg` 以降（幅 160px）。標準出力には `index.html` の絶対パスを1行だけ出す。ブラウザは開かないので、macOS なら `open "$(tachikaze review IN.mp4)"` で開ける
- 画面の初期状態は `cut --trim trim.avs` と同じ区間である。切りすぎ候補（カット区間にロゴが出ている、または長さが15秒単位からずれている）と、見逃し候補を色分けして示す
- 画面で直した結果は、`Trim(...)` を標準入力から渡す `cut` コマンドとして出る。`--cache-dir` を指定していれば、それも付く
- `-o` はそのコマンドの出力先になる。省略すると入力と同じディレクトリの `<stem>_CMcut.mp4` になる。`prepare` 後の入力を渡すと既定の出力先がキャッシュ内になるので、録画の隣に出したいときは `-o` を指定する
- サムネイルの作成や検査に失敗したときは、前回の `review/` をそのまま残す

切りすぎ候補の閾値はまだ実測で決めていない。前後の番組にロゴが出る録画では、問題が無くても印が付くことがある。ロゴ検出をしていない録画ではロゴによる判定をしないので、候補が0件でも切りすぎが残っている可能性がある。サムネイルと時刻の実測は [measurements.md](measurements.md)「確認画面（review）のサムネイルと時刻」。

## mark

```console
$ tachikaze mark IN.mp4 [--trim trim.avs|-] [--dtvi X.dtvi] [--cache-dir DIR] (-o OUT.mp4 | --edl-only)
```

録画を切らずに、CM 区間の位置だけを残す。元の録画を手元に残したまま、プレイヤーで CM を飛ばせるようにするためのもの。`-o` と `--edl-only` のどちらか一方が必須。

- `-o OUT.mp4` は、入力の全ストリームを再エンコードせずに残し、チャプター（本編と CM の交互）を足した mp4 を作る。隣に `OUT.edl` も書く
- 出力には章トラックが1本増える。ffmpeg がチャプターを QuickTime のテキストトラックとしても書くためで、避けられない。映像・音声・字幕のパケットは入力とビット一致する
- `--edl-only` は mp4 を作らず、入力の隣に `<入力の stem>.edl` だけを書く。再生するのは元の録画なので、EDL もその隣に置く
- EDL は CM 区間ごとに `開始秒<TAB>終了秒<TAB>3` の1行で、`3` は commercial break を表す。Kodi は再生する動画と同名の `.edl` を読んで CM を自動で飛ばす。EDL は symlink を辿らず、指定したパスの隣に置く
- `--trim` / `--dtvi` を省略すると、キャッシュの `trim.avs` / `work.mp4.dtvi` を使う。無ければ `analyze` の実行例を添えて止まる
- 境界は `.dtvi` の表示順のフレーム時刻をそのまま使い、キーフレームへ丸めない。そのため `cut` のような境界ごとの CM の残りは無い
- EDL の秒は ms へ切り捨てて書く（チャプターは pts の整数のまま）。Kodi は書かれた時刻以上の最初のフレームを表示するので、四捨五入で境界のフレームより後の時刻を書くと、本編の最初の1フレームが見えなくなるため（#226）
- elst 付きの録画では、`.dtvi` と出力の時刻のずれを自動で補正する（補正しないと、実測ではチャプターが 2 フレーム遅れた）。どちらの時刻とも一致しない `.dtvi` は、別の録画のものとしてエラーにする
- 書き出す前に、`.dtvi` と入力のフレーム数が一致するか、`-o` が入力と同じファイルでないかなどを確かめる。満たさなければ何も書かずに止まる
- mp4 は一時ファイルに書いてから置き換える。元の録画は読むだけで変更しない

プレイヤーでの実測（Kodi・QuickTime Player）は [measurements.md](measurements.md)「mark の出力とプレイヤーでの着地位置（#217）」。分かっている問題は下記「既知の制限」にある。

## exit code

| code | 意味 |
|---|---|
| 0 | 完了。`auto` が既存の出力を見つけてスキップした場合も 0 |
| 1 | エラー |
| 2 | 引数の誤り（clap の既定） |
| 3 | `auto` の gate が疑わしいと判定して停止した。他のコマンドは 3 を返さない |

gate の停止が 2 ではなく 3 なのは、2 を clap が引数の誤りに使っているためである。

## ファイルの置き場所

インストールして使う場合も、パスは次の規則で決まる。配置手順は [toolchain-macos.md](toolchain-macos.md)「ビルド後の配置とインストール」、Docker で使う場合は [docker.md](docker.md)。

| 種類 | 探索順・既定 |
|---|---|
| 実行ファイル（外部3ツール、`ffmpeg`、`ffprobe`） | `PATH` だけを探す |
| JL コマンドファイル（既定 `JL_標準.txt`） | `--jl-file` → `<join_logo_scp の実体のパス>/../../share/join_logo_scp/JL/` |
| キャッシュ（作り直せる中間ファイル） | `--cache-dir` → 既定 `~/.cache/tachikaze/` |
| ロゴ辞書（学習済みの `.lgd`） | `--logo-dir` → 既定 `$XDG_DATA_HOME/tachikaze/logos`。`XDG_DATA_HOME` が未設定か空なら `~/.local/share/tachikaze/logos` |
| 出力 | 明示指定だけ（`cut` / `auto` の `-o` は必須） |

**実行ファイル**は `PATH` 以外を探さない。別の場所にあるものを使うには `PATH=/opt/jls/bin:$PATH tachikaze ...` のように前置する。

**キャッシュ**は入力ごとに `<根>/<入力の絶対パスのハッシュ>-<stem>/` を使う。自動では消さず、同じ入力を再実行すると再利用する。消しても `analyze` を実行し直せば作り直せる。使い捨てにしたい場合は `--cache-dir "$(mktemp -d)"` を使う。ホームディレクトリが特定できない環境では、`--cache-dir` の指定を促すエラーで止まる（一時ディレクトリへ黙って逃げると、`analyze` と `cut` が別々のキャッシュを見てしまうため）。置かれるもの:

| ファイル | 中身 |
|---|---|
| `work.mp4` | 入力への symlink |
| `work.mp4.dtvi` / `trim.avs` / `detail.jls` | `analyze` の成果物 |
| `logo-scores-<キー>.bin` | `analyze` のロゴ検出の途中結果（入力の実体が変わると別のキーになる） |
| `input_prepared.mp4` / `subs.ass` / `subs.srt` | `prepare` の出力 |
| `work.mp4.segmap.json` | `cut` が書く区間マップ |
| `chapters.ffmeta` | `mark -o` が書くチャプター |
| `review/` | `review` の確認画面 |

**ロゴ辞書**はキャッシュと別の場所に置く。`.lgd` は元の録画を消すと作り直せないためである。

**出力**は明示指定させる。例外は3つある。`mark --edl-only`（`auto --mark --edl-only` も同じ）は、Kodi が動画と同名の EDL を探すので、入力の隣に `<stem>.edl` を書く。`remap-subs` を単体で使うときは、入力の隣に `<stem>_CMcut.ass` / `.srt` を既定で書く。`auto` の字幕サイドカーは、プレイヤーが自動で読み込めるよう `-o` と同じ stem で書く。

## 未対応の入力

次の入力は、黙って壊れた出力を作らないよう、`cut`（一部は `prepare` も）がエラーで止める。

| 入力 | 回避策 |
|---|---|
| edit list（`elst`）がある | `prepare` で取り除く（`auto` は自動で行う） |
| 字幕などのトラックがある | `prepare` が字幕をサイドカーへ抽出して取り除く。cut 後は `remap-subs` で時刻を合わせる |
| 映像が2本以上、または音声が2本以上 | 無い（映像1本・音声1本だけに対応） |
| 映像が `avc3` または `hev1` | 再エンコードしない回避策は確認できていない |
| 音声が QuickTime の `.mp3` sample entry | 再エンコードしない回避策は確認できていない |
| `stsd` のエントリが複数ある | 無い |
| オープン GOP（H.264・H.265 とも） | 無い |
| `.dtvi` が無い | `analyze` を実行して作る |

`prepare` を使わずに elst だけを取り除く場合は次のコマンドでもよい。取り除いた後も映像・音声のパケットはビット一致する。

```console
$ ffmpeg -i IN.mp4 -c copy -use_editlist 0 -movflags +faststart OUT.mp4
```

字幕をトラックのまま `cut` に通す対応はしない。ARIB 字幕の装飾は mp4 の字幕トラックに変換する時点で一部失われるので、トラックで持たせても解決しないためである。

## 既知の制限

README「既知の制限」に加えて、次のことが分かっている。

**カットの結果**

- `prepare` で elst を取り除いた AAC の録画は、保持する最初の区間が録画の先頭から始まるときに限り、音声が最大で数十ミリ秒ずれる（実測 21.333ms）。ファイルにつき1回で、区間ごとに積み重ならない。Opus には影響しない。詳細は [measurements.md](measurements.md)「elst 除去と A/V 相対時刻」
- 継ぎ目で音声にクリックノイズが出ることがある。継ぎ目は残る CM の内側に来るため、許容している
- `cut` は sample entry を書き直すので、付加情報の一部が落ちることがある（例: AC-3・E-AC-3・FLAC のビットレート情報 `btrt`）。多チャンネルの Opus を `cut` した出力は検証していない
- 同じパスの録画を別の内容に差し替えたときは、`analyze` を実行し直す。キャッシュはパスだけで入力を区別するので、`cut` の `--dtvi` 省略時に古い `.dtvi` を見つけてしまう（`auto` は毎回 `analyze` するので影響しない）

**CM 検出**

- ロゴ矩形の自動推定の閾値は、4局（BS日テレ・TOKYO MX・フジテレビ・テレビ朝日）の録画で決めた値である。他の局では合わない可能性がある。実測は [measurements.md](measurements.md)「ロゴ矩形の自動推定」
- 同じ入力に `auto` を再実行すると、ロゴ辞書の有無によって trim と gate の判定が変わることがある（#229）

**プレイヤー（`mark` の出力）**

- Kodi では、EDL の終端（本編の先頭）で1フレーム後に着地することがあった。本編の最初の1フレーム（約 33ms）が見えない。EDL の秒を ms へ切り捨てるよう直したが、Kodi での再測定はまだで、直ったかは未検証（#226）
- Kodi は、先頭にある 5 秒未満の CM を飛ばさない（#227）
- チャプターの言語が `und` になる。QuickTime Player のメニューに出るかは確かめていない（#228）

## CLI の設計判断

- **入力を1本に絞っている理由**: 1プロセスで複数の入力を受けると、exit code が「N 本中 M 本失敗」に潰れ、スクリプトから「その入力がどうなったか」を読めない。繰り返しはシェルの `for` や `xargs -n1` に任せる
- **`-f` / `--force` が上書きの意味である理由**: `cp -f` / `rm -f` の慣習に合わせた。gate の無視は別に `--ignore-gate` がある
- **`auto -o` が必須である理由**: 出力先は暗黙に決めるより明示させる方がよい。CM 側を出すかどうかも `--cm-output` の有無だけで決まる
- **診断を stderr に出す理由**: stdout はデータ、stderr は診断という UNIX の慣習に合わせた。空いた stdout は `analyze -o -` で `trim.avs` をパイプに流すのに使える

**`auto` があっても `analyze` と `cut` を分けている理由**: 検出には見逃しがあるので、人手で確認する手段は残す。そのうえで `auto` を安全に使えるのは、次の3つが揃っているからである。

1. **やり直しが安い**: 入力の mp4 は書き換えず、中間ファイルはキャッシュに残る。`auto` が誤っても、`cut` を実行し直せば直せる
2. **後から確かめられる**: `--cm-output` で CM 側を別ファイルに出し、本編が欠けていないかを目視できる
3. **疑わしいときだけ止まる**: gate が見逃し候補などを機械的に判定し、疑わしいときだけ人手を呼ぶ

対話しながら都度確認したい場合は、`analyze` → `review` → `cut` の順に使う。
