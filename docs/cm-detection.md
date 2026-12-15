# CM 検出の仕組み（背景知識）

→ 実務的な調整: [jls-settings.md](jls-settings.md)

**この文書は理解のための背景知識。** 検出が外れたときの対処は [jls-settings.md](jls-settings.md) を先に読むこと。

## 全体構造

CM 判定は 3 種類の「証拠」を集めて外部ツールが統合判定する分業になっている。

```
                ┌─ ロゴの有無     … tachikaze 自前実装 (src/logo/) ─┐
映像・音声 ─────┼─ 無音区間       … chapter_exe                     ├→ join_logo_scp
                └─ シーンチェンジ … chapter_exe                     ─┘      ↓
                  ＋ PMT 変更点   … Amatsukaze 本体 (applyPmtCut)       Trim(a,b)++…
```

**本プロジェクトは PMT を使わない**（mp4 に PMT が無いため）。**ロゴ検出は自前実装している**。
経路の選び方（`--logo` / `--no-logo` / 既定の自動推定）は `src/analyze.rs::run_auto_logo_detection`。
対象の mp4 には局ロゴが残っていることが多い（[measurements.md](measurements.md)「ロゴの残存」）。

## ロゴ検出（自前実装）

日本の地上波は本編中は局ロゴが出て CM 中は消えるため、これが最も強い手がかりになる。**移植元は Amatsukaze 自前実装（`LogoScan.hpp` の相関方式）**で、最も作り込まれている部分。なお相関方式とは別に、本家 **logoframe**（Yobi 版、GitHub 上の別ツール、GPLv2）という輝度閾値ベースの実装も存在する。Amatsukaze の `LogoFrame`（本プロジェクトが移植した対象）はその logoframe の再実装であり、輝度閾値を持たない相関方式に置き換えている点が異なる。このプロジェクトが移植したのは Amatsukaze 側の相関方式で、logoframe の GPLv2 コードは一切参照・移植していない。

相関方式の中身（特徴点の選び方、`corr0`/`corr1` の2回評価、時間方向のフィルタ）は `src/logo/score.rs` と `src/logo/interval.rs` の module doc が正。カーネルを局所平均を引いたゼロ平均にするのは、単純に画素を掛け合わせると画像背景の濃淡に影響されるため。矩形の自動推定は `src/logo/estimate.rs`（t 検定を使わない理由も同 module doc）、学習済み `.lgd` の辞書は `src/logo/dict.rs` にある。

### 出力形式の要点

最良位置だけでなく**可能性の範囲**を渡す（`LogoScan.hpp`）。ロゴのフェードで境界は本質的に曖昧なので、確定させずに join_logo_scp に委ねる設計。形式は [pipeline.md](pipeline.md)。

**fade（フェード区間そのものの検出）と TOP/BTM（片フィールドロゴ、インターレースの上下フィールド別の表示区間）は出力しない**。logoframe 形式の `fade` は常に `0`、`TOP`/`BTM` の区別は使わず常に `ALL` を書く（`src/logo/interval.rs`）。理由: (1) Amatsukaze 自身もこれらを出していない、(2) 本ツールはカットをキーフレーム境界（GOP 120 = 約4秒）に丸めるため、数フレーム単位の境界精度はどのみち残存 CM マージンに吸収されて利得が小さい。

## join_logo_scp の構造

**26,000 行の C++。** 実体は「JL スクリプトのインタプリタ」＋「番組構成の推測エンジン」。

```
JlsIF                     ← CLI
 |- JlsDataset            ← データ保持（ロゴ区間 / 無音シーンチェンジ）
 |- JlsScript             ← JL スクリプト実行（6,000 行超）
     |- JlsScriptState    ← 条件分岐制御
     |- JlsScrReg         ← 変数（階層別）
     |- JlsAutoScript     ← Auto 系コマンド
         |- JlsAutoReform ← 基本構成推測処理（188 KB）
```

### 基本原則（`JL/doc/JLコマンド説明_全般.txt`）

> - ロゴ表示終了から補正した場所が CM カット開始位置、次のロゴ表示開始から補正した場所が CM カット終了位置となる。
> - カット位置が確定した所は以降の実行条件は無視する。
> - **カット位置が最後まで確定しなかった所は CM カットを行わない。**

3 行目が重要で、**確信が持てない箇所はカットしない側に倒れる**（本編を削るより CM を残す）。本ツールのスナップ方針（外側に寄せる）と同じ思想。

`-CutMrgIn` / `-CutMrgOut` は「シーンチェンジからロゴ表示開始までのフレーム数」「ロゴ表示終了からシーンチェンジまでのフレーム数」で、ロゴが CM 明けから遅れて出て CM 入りの前に消える局ごとの固定遅延を補正する。

### JL スクリプトは本物のスクリプト言語

| コマンド | 動作 |
|---|---|
| **`Find S/E/B 中心 範囲先頭 範囲末尾`** | ロゴ位置を基準に**無音シーンチェンジを探し、範囲内なら中心指定に最も近い場所を確定** |
| `Force S/E/B 指定位置` | 無音シーンチェンジを使わず、ロゴ位置＋固定オフセットで確定 |
| `Abort S/E/B` | そこはカットしないと確定 |
| `MkLogo` | 無音シーンチェンジを起点に**仮想ロゴを作る**（ロゴなし時の救済） |
| `DivLogo` | ロゴ区間を分割（Trim も分割される） |
| `Select` | ロゴ位置が自動検出できない時、**ロゴ可能性範囲内**から無音シーンチェンジを選ぶ |

変数、`If/ElsIf/Else/EndIf`、`Call` によるサブルーチン、ローカル変数、リスト変数、ファイル出力まである。局別 JL ファイルが 20〜30 KB あるのは、これが**局ごとに書かれたプログラム**だから。

システム変数 **`$NOLOGO`** はロゴなし時に 1 になる。

### Auto 系 = 15 秒格子への当てはめ

中核は `ScpArType` 列挙（`src/JlsNameSpace.hpp`）で、**「ロゴの有無（有 / 無 / 境界）」×「15 秒単位に乗っているか」の 2 軸で全区間を分類する**のが基本アイデア。`N_AUNIT`（合併すると 15 秒になる中間点）があるのは、15 秒 CM の途中に無音シーンチェンジが入った場合を吸収するため。許容誤差もパラメータ化されている（`msecMgnCmDetect` など）。

その上に `AutoCut TR/EC`（予告・エンドカードのカット）、`AutoAdd SP/EC/TR`（番組提供・エンドカード・予告の認識）、`AutoCM`、`AutoEdge`、`AutoIns` / `AutoDel` が乗る。`AutoAdd SP` の `-code` は「構成期間 6-13 秒」「15 秒限定」といった条件を数値でエンコードする形式で、**番組提供は 5〜15 秒**といった経験則が数値表になっている。

### `detail.jls` のラベル一覧

`src/JlsDataset.cpp` の `JlsDataset::outputResultDetailGetLineLabel()` が生成:

| ラベル | 意味 |
|---|---|
| `:CM` | ロゴ無 15 秒単位（`N_UNIT` / `N_AUNIT` / `N_BUNIT`） |
| `:Nologo` | ロゴ無 その他 |
| `:Border15s` / `:Border` | ロゴ境界 |
| `:L` | ロゴ有（`L_UNIT` / `L_OTHER`） |
| `:Mix` | ロゴ有・ロゴ無混合 |
| `:Trailer(add)` / `:Trailer(cut)` / `:Trailer(cut-cancel)` | 予告・番宣 |
| `:Sponsor(add)` / `:Sponsor(cut)` | 番組提供 |
| `:Endcard(add)` | エンドカード |
| `:L-Edge(cut/add)` / `:N-Edge(cut/add)` | ロゴ端部分 |

`(cut-cancel)` は「カット対象と判定したが設定でキャンセルした」。→ [jls-settings.md](jls-settings.md)

Amatsukaze の `CMAnalyze.hpp::MakeChapter`はこれらを `startsWith` で分類してチャプター名にしている。
