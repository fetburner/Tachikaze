//! `prepare` サブコマンド: elst 除去と字幕抽出を1か所に集約する。
//!
//! `cut` は elst 付き入力と字幕トラック付き入力を明示エラーで拒否する
//! (`mp4io::support::check_no_edit_list` / `check_track_counts`、#41 の調査結果。
//! この方針は変えない)。`auto`(`src/auto.rs`)と前処理を別々に持つと elst の扱いと
//! 字幕の抽出元が必ずずれるため、同じコードをここ1か所に置く。
//!
//! # 複数トラックの扱い(黙って1本目だけを残さない)
//!
//! `run()` は `read_moov` の直後に `check_no_unsupported_codecs` を呼び、`avc3` / `hev1` と
//! QuickTime `.mp3` sample entry を拒否する。
//! 続けてトラック数を確認する。ffmpeg へ渡すコマンドは `-map 0:v:0 -map 0:a:0` 固定であり、
//! 映像2本以上・音声2本以上の入力(二重音声放送など)でも黙って1本目だけを
//! 残してしまう。これは `mp4io::support::check_track_counts` が `cut` に対して
//! 拒否しているのと同じ構成を、`prepare` が黙って通過させてしまうことを意味する
//! (`prepare` の目的は「`cut` が受け付けられる形にする」ことであり、`cut` 自体が
//! 拒否する構成を黙って作ってはいけない)。そのため [`run`] は続けて
//! [`reject_multiple_video_or_audio_tracks`] を呼び、映像・音声のどちらかが
//! 2本以上あれば ffmpeg を呼ぶ前に明示エラーで停止する。
//!
//! 字幕トラックは音声・映像とは深刻度が異なる(無くても本編再生に支障が無い)ため、
//! 2本以上あってもエラーにはしない。[`subtitle_format_in`] は最初の1本だけを見て
//! 抽出対象を決める(既存動作を維持)が、[`inspect_moov`] は
//! [`MoovInspection::subtitle_track_count`] に該当トラックの総数を持たせており、
//! [`run`] はこれが2以上のとき警告ログを出す(1本目だけを抽出し、残りは破棄する
//! ことを黙って行わない)。
//!
//! # なぜ「除去」ではなく「除去して字幕はここで抽出」なのか
//!
//! `use_editlist` は muxer 専用オプション(`ffmpeg -h muxer=mp4` で `E..........`)。
//! demuxer は既定で edit list を適用して読む(`ignore_editlist=false`)。つまり
//! elst 除去とは「読みで畳み込んで、書かない」ことであり、strip 後のファイルの
//! 時間軸は元ファイルとずれる(ずれの量は #60 で実測済み。AAC で +45.4ms、
//! Opus で +60.2ms。詳細は docs/measurements.md「elst 除去と A/V 相対時刻」)。
//! 字幕を元ファイルから別に抽出すると、そのずれが字幕にだけ乗ってしまう。だから
//! elst 除去と字幕抽出は**必ず同じ ffmpeg 呼び出し**で行い、同じ時間軸のずれを
//! 両方が等しく受ける。
//!
//! # 罠: strip 後、自己検証5は「元ファイル」を見誤る
//!
//! `cut` の自己検証5(`src/verify.rs` の検査5)は「元ファイルと出力で
//! 映像pts−音声ptsが保たれているか」を見る。`prepare` が作った
//! `input_prepared.mp4` を `cut` の入力として渡すと、この検証は
//! **strip 後のファイルを「元ファイル」として** 比較する。elst 除去そのものが
//! 音声・映像のタイムスタンプを変える(#60 で実測済み。上記のとおり AAC で
//! +45.4ms、Opus で +60.2ms のずれが実際に生じる)ため、検証は「strip 後
//! ファイルと最終出力の一致」しか見ておらず、「真の元ファイルと最終出力の
//! 一致」は見ていない。つまりこの検証は
//! **strip によるタイムスタンプのずれを検出できない穴**を持つ(ずれの量が
//! 実測済みであることと、この検証がその量を検出できないことは別の話である点に
//! 注意)。elst 除去の CRC32一致([`mp4io::support`] のドキュメント)も
//! ペイロード(パケットの中身)しか
//! 見ておらず、タイムスタンプが保たれる根拠にはならない。
//!
//! なお `prepare`/`auto` は elst を自動除去してよいと判断している
//! (docs/measurements.md「elst 除去と A/V 相対時刻」の「方針: ずれを許容して
//! 記録する」参照。Opus は実害なし、AAC の残存ずれはファイルにつき高々1回・
//! 1フレーム未満・非累積)。
//!
//! # 出力先
//!
//! 入力の隣には何も作らない。すべて [`workdir::prepared_input_path`] /
//! [`workdir::subs_path`] が指す、入力ごとの XDG キャッシュディレクトリ
//! (`workdir` モジュールの doc comment参照)に書く。800MB 級の
//! `input_prepared.mp4` が残ることになるが、自動削除はしない
//! (`analyze` の中間ファイルと同じ「消えても再生成できるキャッシュ」という
//! 位置づけ。`cut --dtvi` が `analyze` のキャッシュを自動的に見つけるのと同じ
//! 発想で、将来 `cut` 側からもこのキャッシュを再利用できる余地を残す)。
//!
//! # 再実行時の扱い
//!
//! `prepare` を同じ入力に対して再実行すると、前処理が必要な限り
//! **毎回 ffmpeg を再実行して上書きする**(既存の `input_prepared.mp4` の
//! 有無やタイムスタンプを見て「作り直すかどうか」を判断することはしない)。
//! 理由: `analyze` の中間ファイル(`workdir::WorkDir` のdoc comment)も同じ方針で、
//! `dtvindex` / `chapter_exe` / `join_logo_scp` の出力を毎回上書きしている。
//! 入力ファイルが同じパスのまま更新されている可能性を否定できない以上、
//! 「キャッシュが最新かどうか」を判定するより「常に作り直す」ほうが安全
//! (誤って古い前処理済みファイルを使い続けると、CM カットの結果が
//! 静かに壊れる)。800MB 級のコピーが
//! 毎回発生するトレードオフは許容する。ただし「入力ごとに1回 `prepare` を
//! 呼ぶ」以上の頻度(例えば将来の `auto` が cut のたびに毎回呼ぶ設計)には
//! しないこと。
//!
//! # 字幕抽出の形式
//!
//! 字幕トラックのコーデックは `mp4-atom` の `Codec` から判定する
//! ([`SubtitleFormat`])。`Tx3g`(mov_text)/`Wvtt`(WebVTT)はプレーンテキスト
//! 主体の字幕形式なので SRT に変換する。それ以外(`Codec::Unknown` 等。
//! 代表例としてARIB字幕がffmpegに解釈された場合の私的トラックを想定)は
//! 色・位置などのスタイル情報を落とさないよう ASS に変換する。
//! **未検証**: 実際にどの Codec が来るか、ffmpeg がデコードできるかどうかは
//! 確認していない(手元にARIB字幕付きmp4の実フィクスチャが無いため)。
//! デコードに失敗した場合は ffmpeg 自体がエラー終了し、
//! [`external::run`] がコマンドラインと stderr 末尾を含むエラーを返す。
//!
//! 元がARIB字幕由来の`.ass`サイドカーとして別に存在する場合、mp4内の
//! `mov_text` から抽出したものより情報量が多いことがある。`--subs PATH`
//! (`cli::Commands::Prepare::subs`)で外部ファイルを優先的に使えるように
//! しており、この場合 mp4 内蔵の字幕トラックの抽出(ffmpeg呼び出し)は行わない
//! (ただし elst 除去や、mp4 内蔵字幕トラック自体の除去は引き続き行う)。

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use mp4_atom::{Codec, Moov};

use crate::errctx::PathContext;
use crate::mp4io::read::{is_audio_codec, is_video_codec, track_codec};
use crate::{external, tools, workdir};

/// 字幕トラックのコーデックから判定した、抽出に使う字幕形式。
///
/// `mp4_atom::Codec` は `#[non_exhaustive]` であり、判定は
/// [`subtitle_format_in`] 1か所に集約する。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubtitleFormat {
    /// `Tx3g`(mov_text)。
    Tx3g,
    /// `Wvtt`(WebVTT)。
    Wvtt,
    /// 上記以外(代表例: ARIB字幕をffmpegが解釈した場合の私的トラック)。
    Unknown,
}

impl SubtitleFormat {
    /// サイドカーファイルの拡張子(`.` なし)。
    fn extension(self) -> &'static str {
        match self {
            SubtitleFormat::Tx3g | SubtitleFormat::Wvtt => "srt",
            SubtitleFormat::Unknown => "ass",
        }
    }

    /// ffmpeg の `-c:s` に渡すエンコーダ名。
    fn ffmpeg_encoder(self) -> &'static str {
        match self {
            SubtitleFormat::Tx3g | SubtitleFormat::Wvtt => "srt",
            SubtitleFormat::Unknown => "ass",
        }
    }

    /// 人間向けの表示名(ログ用)。
    fn label(self) -> &'static str {
        match self {
            SubtitleFormat::Tx3g => "Tx3g(mov_text)",
            SubtitleFormat::Wvtt => "Wvtt(WebVTT)",
            SubtitleFormat::Unknown => "Unknown(未知の字幕コーデック)",
        }
    }
}

/// `moov` から読み取った、前処理の要否判定に必要な情報。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoovInspection {
    /// `elst`(edit list)を持つトラックがあるか。
    pub has_edit_list: bool,
    /// 字幕トラックがあれば、そのコーデックから判定した抽出形式(最初の1本のみ)。
    pub subtitle: Option<SubtitleFormat>,
    /// 映像でも音声でもない(字幕などの)トラックの総数。2以上なら [`run`] が
    /// 警告ログを出す(モジュール doc comment「複数トラックの扱い」参照)。
    pub subtitle_track_count: usize,
}

/// `elst`(edit list)を持つトラックがあるかを判定する。
///
/// `mp4io::support::check_no_edit_list` と同じ判定条件(`trak.edts.elst`の有無)
/// だが、あちらは「エラーにする」ためのチェック、こちらは「除去が必要かどうか」
/// の判定なので別関数として持つ(役割が違う: support.rs は明示エラー化に特化した
/// モジュールで、prepare 固有の判断をそこに混ぜたくない)。
fn has_edit_list(moov: &Moov) -> bool {
    moov.trak
        .iter()
        .any(|trak| trak.edts.as_ref().is_some_and(|edts| edts.elst.is_some()))
}

/// 映像でも音声でもない最初のトラックを字幕トラックとみなし、その `Codec` から
/// [`SubtitleFormat`] を判定する。
///
/// 対象素材は映像1本+音声1本+(あれば)字幕1本を想定しており、字幕が2本以上ある
/// 構成は元々 `check_track_counts` が拒否する対象なので、ここでは最初の1本だけを
/// 見れば十分(`mp4io::read::find_video_track` / `find_audio_track` と同じ
/// 「最初の1本を返す」設計)。
fn subtitle_format_in(moov: &Moov) -> Option<SubtitleFormat> {
    moov.trak.iter().find_map(|trak| {
        let codec = track_codec(trak)?;
        match codec {
            codec if is_video_codec(codec) => None,
            codec if is_audio_codec(codec) => None,
            Codec::Tx3g(_) => Some(SubtitleFormat::Tx3g),
            Codec::Wvtt(_) => Some(SubtitleFormat::Wvtt),
            _ => Some(SubtitleFormat::Unknown),
        }
    })
}

/// 映像・音声・それ以外(字幕など)のトラック数をそれぞれ数える。
///
/// `mp4io::support::check_track_counts` と同じ分類基準(`stsd` 先頭コーデックが
/// `is_video_codec` なら映像、`is_audio_codec` なら音声、それ以外はすべて「その他」)を使う。
/// あちらは「エラーにする」ためのチェック、こちらは `prepare` 固有の判断(映像/音声
/// 2本以上は拒否、字幕相当は警告に留める)に使うため、判定条件だけを共有し関数は
/// 分けている(`has_edit_list` と同じ理由)。
fn track_counts(moov: &Moov) -> (usize, usize, usize) {
    let mut video = 0usize;
    let mut audio = 0usize;
    let mut other = 0usize;
    for trak in &moov.trak {
        match track_codec(trak) {
            Some(codec) if is_video_codec(codec) => video += 1,
            Some(codec) if is_audio_codec(codec) => audio += 1,
            _ => other += 1,
        }
    }
    (video, audio, other)
}

/// 映像トラックが2本以上、または音声トラックが2本以上ある入力を拒否する。
///
/// `run()` が実際に ffmpeg へ渡すコマンドは `-map 0:v:0 -map 0:a:0` 固定であり、
/// この検査が無いと二重音声放送のような入力でも黙って1本目だけを残してしまう
/// (モジュール doc comment「複数トラックの扱い」参照)。`mp4io::support`
/// (`check_track_counts`)と同じ制約を `prepare` の入口でも課すことで、`cut` が
/// 本来拒否すべき構成を `prepare` が黙って作らないようにする。
fn reject_multiple_video_or_audio_tracks(moov: &Moov) -> Result<()> {
    let (video, audio, _other) = track_counts(moov);
    if video >= 2 || audio >= 2 {
        anyhow::bail!(
            "prepare: 映像トラックが{video}本、音声トラックが{audio}本あります。\
             複数トラックには対応していません(cut は映像1本+音声1本の構成のみ受け付けるため、\
             prepare の `-map 0:v:0 -map 0:a:0` で黙って1本目だけを残すと、cut が本来\
             拒否すべき構成を素通しさせてしまいます。mp4io::support::check_track_counts と\
             同じ制約です)。"
        );
    }
    Ok(())
}

/// `moov` を検査し、elst の有無と字幕トラックの形式を判定する。
pub fn inspect_moov(moov: &Moov) -> MoovInspection {
    let (_, _, other) = track_counts(moov);
    MoovInspection {
        has_edit_list: has_edit_list(moov),
        subtitle: subtitle_format_in(moov),
        subtitle_track_count: other,
    }
}

/// `prepare` の実行結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrepareOutcome {
    /// `cut` にそのまま渡せる映像+音声のパス。前処理が不要なら入力そのもの、
    /// 必要なら [`workdir::prepared_input_path`] が指すキャッシュ内のファイル。
    pub media_path: PathBuf,
    /// 字幕サイドカー(mp4 内蔵の字幕トラックから抽出、または `--subs` で
    /// 指定された外部ファイル)。どちらも無ければ `None`。
    pub subtitle_path: Option<PathBuf>,
    /// elst 除去や字幕トラック除去のために ffmpeg を実際に実行したか。
    pub ran_ffmpeg: bool,
    /// 入力に elst があったか(ログ・呼び出し元の判断用)。
    pub had_edit_list: bool,
}

/// `prepare` 本体。
///
/// - `input`: 入力 mp4。
/// - `cache_dir`: `--cache-dir`(キャッシュの根)。未指定なら既定値
///   (`workdir::cache_root` の doc comment参照)。
/// - `external_subs`: `--subs PATH`。指定時は mp4 内蔵の字幕トラックを
///   抽出せず、このパスをそのまま [`PrepareOutcome::subtitle_path`] にする。
///
/// 前処理(elst 除去・字幕トラック除去・字幕抽出)が何も要らない場合は ffmpeg を
/// 一切呼ばず、`input` をそのまま `media_path` として返す(無駄な800MB級の
/// コピーを作らない)。
pub fn run(
    input: &Path,
    cache_dir: Option<&Path>,
    external_subs: Option<&Path>,
) -> Result<PrepareOutcome> {
    let moov = crate::mp4io::read::read_moov(input).path_ctx("入力 mp4 の読み込み", input)?;

    // cut と同じ未対応 Codec は、ffmpeg を呼ぶかどうかに関わらず拒否する。
    crate::mp4io::support::check_no_unsupported_codecs(&moov)?;

    // 映像/音声が2本以上ある入力は、ffmpeg を呼ぶかどうかに関わらずここで明示エラーに
    // する(モジュール doc comment「複数トラックの扱い」参照)。needs_strip が false
    // (elst も字幕も無い)場合でも、後続の `cut` が同じ理由で拒否するだけなので早期に
    // 分かりやすいメッセージを出す。
    reject_multiple_video_or_audio_tracks(&moov)?;

    let inspection = inspect_moov(&moov);

    if inspection.subtitle_track_count >= 2 {
        eprintln!(
            "[prepare] 警告: 字幕トラックが{}本あります。先頭の1本のみ抽出し、\
             残りは破棄します: {}",
            inspection.subtitle_track_count,
            input.display()
        );
    }

    let needs_strip = inspection.has_edit_list || inspection.subtitle.is_some();

    if !needs_strip {
        eprintln!(
            "[prepare] 前処理不要: edit list も字幕トラックもありません。入力をそのまま使えます: {}",
            input.display()
        );
        return Ok(PrepareOutcome {
            media_path: input.to_path_buf(),
            subtitle_path: external_subs.map(Path::to_path_buf),
            ran_ffmpeg: false,
            had_edit_list: false,
        });
    }

    // ffmpeg はここまで来て初めて必要になる(elst 除去または字幕トラック除去が
    // 要るとわかった時点)。見つからない場合は、何のために必要かと手動で行う
    // 場合のコマンド例を添えて停止する。
    let ffmpeg_path = tools::resolve_tool(tools::FFMPEG).with_context(|| {
        format!(
            "prepare: 入力に edit list または字幕トラックがあり、除去に ffmpeg が必要です。\n\
             手動で行う場合の例(字幕が無い場合):\n  \
             ffmpeg -i {} -map 0:v:0 -map 0:a:0 -c copy -use_editlist 0 -movflags +faststart <OUT>.mp4",
            input.display()
        )
    })?;

    let prepared_path =
        workdir::prepared_input_path(cache_dir, input).path_ctx("キャッシュパスの解決", input)?;
    // 入力ごとのキャッシュディレクトリ（`--cache-dir` の値そのものではなく、
    // その配下の `<入力ハッシュ>-<stem>/`）。ffmpeg の作業ディレクトリとして使う。
    let ffmpeg_cwd = prepared_path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("キャッシュパスに親ディレクトリがありません"))?
        .to_path_buf();
    fs::create_dir_all(&ffmpeg_cwd).path_ctx("キャッシュディレクトリの作成", &ffmpeg_cwd)?;

    if inspection.has_edit_list {
        eprintln!(
            "[prepare] edit list (elst) を検出しました。除去して書き出します: {}",
            prepared_path.display()
        );
    }

    // `external::run` は `ffmpeg_cwd` を作業ディレクトリとして `Command::current_dir`
    // に渡す（`external::run` 自身が絶対化する）。`input` が相対パスのままだと、
    // ffmpeg 側はそれを新しい cwd（`ffmpeg_cwd`）からの相対として解釈してしまい、
    // 呼び出し元のカレントディレクトリにある入力を見失う（`-i` に渡す直前に
    // 絶対化しないと踏む罠。`workdir::cache_root` の `--cache-dir` 絶対化と同種の
    // 問題で、実機で `cwd` を `ffmpeg_cwd` に変えた状態で相対 `input` を渡すと
    // 再現した）。
    let absolute_input = fs::canonicalize(input).path_ctx("入力ファイルの絶対パス解決", input)?;

    let mut args: Vec<OsString> = vec![
        OsString::from("-hide_banner"),
        OsString::from("-loglevel"),
        OsString::from("error"),
        OsString::from("-y"),
        OsString::from("-i"),
        absolute_input.into_os_string(),
        OsString::from("-map"),
        OsString::from("0:v:0"),
        OsString::from("-map"),
        OsString::from("0:a:0"),
        OsString::from("-c"),
        OsString::from("copy"),
        OsString::from("-use_editlist"),
        OsString::from("0"),
        OsString::from("-movflags"),
        OsString::from("+faststart"),
        prepared_path.clone().into_os_string(),
    ];

    // 字幕パスの決定はこの match 式1箇所に集約する。`(Some(format), None)`
    // アームも他のアームと同じく、そのアームの結果そのものを返す(呼び出し元で
    // `subtitle_path.or(extracted_subtitle)` のように2つの値を合成しない)。
    // 決定が2箇所に分かれていると、将来どちらのアームも値を持つよう変更した際に
    // 片方が黙って捨てられる恐れがあるため。
    let subtitle_path = match (inspection.subtitle, external_subs) {
        (Some(format), Some(external)) => {
            eprintln!(
                "[prepare] 字幕トラック({})を検出しましたが、--subs で指定された外部ファイルを\
                 優先します(mp4 内蔵の字幕トラックは破棄): {}",
                format.label(),
                external.display()
            );
            Some(external.to_path_buf())
        }
        (Some(format), None) => {
            let subs_out = workdir::subs_path(cache_dir, input, format.extension())
                .path_ctx("字幕サイドカーのキャッシュパスの解決", input)?;
            eprintln!(
                "[prepare] 字幕トラック({})を検出しました。抽出します: {}",
                format.label(),
                subs_out.display()
            );
            args.extend([
                OsString::from("-map"),
                OsString::from("0:s:0"),
                OsString::from("-c:s"),
                OsString::from(format.ffmpeg_encoder()),
                subs_out.clone().into_os_string(),
            ]);
            Some(subs_out)
        }
        (None, Some(external)) => {
            eprintln!(
                "[prepare] 字幕トラックはありませんが、--subs で指定された外部ファイルを使います: {}",
                external.display()
            );
            Some(external.to_path_buf())
        }
        (None, None) => None,
    };

    let args_ref: Vec<&OsStr> = args.iter().map(AsRef::as_ref).collect();
    external::run(&ffmpeg_path, &args_ref, &ffmpeg_cwd)?;

    eprintln!(
        "[prepare] 前処理済みファイルはキャッシュに残ります(自動削除しません): {}",
        prepared_path.display()
    );

    Ok(PrepareOutcome {
        media_path: prepared_path,
        subtitle_path,
        ran_ffmpeg: true,
        had_edit_list: inspection.has_edit_list,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mp4_atom::{
        Avc1, Avc3, Dops, Edts, Elst, ElstEntry, Hev1, Hvc1, Mdia, Minf, Opus, PlainText, Stbl,
        Stsd, Trak, Tx3g, VttC, Wvtt,
    };

    fn trak_with_codec(codec: Codec) -> Trak {
        Trak {
            mdia: Mdia {
                minf: Minf {
                    stbl: Stbl {
                        stsd: Stsd {
                            codecs: vec![codec],
                        },
                        ..Default::default()
                    },
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn video_trak() -> Trak {
        trak_with_codec(Codec::Avc1(Avc1::default()))
    }

    fn audio_trak() -> Trak {
        trak_with_codec(Codec::Opus(Opus {
            audio: mp4_atom::Audio {
                data_reference_index: 1,
                channel_count: 2,
                sample_size: 16,
                sample_rate: 48_000u16.into(),
            },
            dops: Dops {
                output_channel_count: 2,
                pre_skip: 0,
                input_sample_rate: 48_000,
                output_gain: 0,
                channel_mapping: None,
            },
            btrt: None,
        }))
    }

    #[test]
    fn inspect_moov_reports_no_edit_list_and_no_subtitle_for_plain_input() {
        let moov = Moov {
            trak: vec![video_trak(), audio_trak()],
            ..Default::default()
        };
        let inspection = inspect_moov(&moov);
        assert!(!inspection.has_edit_list);
        assert_eq!(inspection.subtitle, None);
        assert_eq!(inspection.subtitle_track_count, 0);
    }

    // --- 複数トラックを黙って1本目だけ残さない ---

    #[test]
    fn reject_multiple_video_or_audio_tracks_accepts_single_video_and_audio() {
        let moov = Moov {
            trak: vec![video_trak(), audio_trak()],
            ..Default::default()
        };
        assert!(reject_multiple_video_or_audio_tracks(&moov).is_ok());
    }

    #[test]
    fn track_counts_recognizes_other_video_codecs_as_video_not_subtitle() {
        for codec in [
            Codec::Avc3(Avc3::default()),
            Codec::Hvc1(Hvc1::default()),
            Codec::Hev1(Hev1::default()),
        ] {
            let moov = Moov {
                trak: vec![trak_with_codec(codec), audio_trak()],
                ..Default::default()
            };
            assert_eq!(track_counts(&moov), (1, 1, 0));
            assert_eq!(inspect_moov(&moov).subtitle, None);
        }
    }

    #[test]
    fn mp3_is_audio_not_subtitle_before_rejection() {
        let moov = Moov {
            trak: vec![
                video_trak(),
                trak_with_codec(Codec::Mp3(mp4_atom::Mp3 {
                    audio: mp4_atom::Audio {
                        data_reference_index: 1,
                        channel_count: 2,
                        sample_size: 16,
                        sample_rate: 48_000u16.into(),
                    },
                })),
            ],
            ..Default::default()
        };
        assert_eq!(track_counts(&moov), (1, 1, 0));
        let err = crate::mp4io::support::check_no_unsupported_codecs(&moov).unwrap_err();
        assert!(err
            .reason
            .contains("QuickTime `.mp3` sample entry (`Codec::Mp3`) は未対応です"));
        assert_eq!(inspect_moov(&moov).subtitle, None);
    }

    #[test]
    fn reject_multiple_video_or_audio_tracks_rejects_two_video_tracks() {
        let moov = Moov {
            trak: vec![video_trak(), video_trak(), audio_trak()],
            ..Default::default()
        };
        let err = reject_multiple_video_or_audio_tracks(&moov).expect_err("映像2本は拒否するはず");
        assert!(err.to_string().contains("複数トラックには対応していません"));
        assert!(err.to_string().contains("映像トラックが2本"));
    }

    #[test]
    fn reject_multiple_video_or_audio_tracks_rejects_two_audio_tracks() {
        let moov = Moov {
            trak: vec![video_trak(), audio_trak(), audio_trak()],
            ..Default::default()
        };
        let err = reject_multiple_video_or_audio_tracks(&moov).expect_err("音声2本は拒否するはず");
        assert!(err.to_string().contains("複数トラックには対応していません"));
        assert!(err.to_string().contains("音声トラックが2本"));
    }

    #[test]
    fn inspect_moov_counts_multiple_subtitle_like_tracks_but_still_picks_first_format() {
        // 字幕が2本以上あっても `subtitle`(抽出対象)は最初の1本の形式のまま
        // (既存動作を維持)。`subtitle_track_count` だけが2以上になり、
        // `run()` がこれを見て警告する(エラーにはしない、モジュール doc comment参照)。
        let moov = Moov {
            trak: vec![
                video_trak(),
                audio_trak(),
                trak_with_codec(Codec::Tx3g(Tx3g::default())),
                trak_with_codec(Codec::Tx3g(Tx3g::default())),
            ],
            ..Default::default()
        };
        let inspection = inspect_moov(&moov);
        assert_eq!(inspection.subtitle, Some(SubtitleFormat::Tx3g));
        assert_eq!(inspection.subtitle_track_count, 2);
        // 複数あっても字幕はエラー対象ではない(映像/音声のみ拒否する)。
        assert!(reject_multiple_video_or_audio_tracks(&moov).is_ok());
    }

    #[test]
    fn inspect_moov_detects_edit_list() {
        let mut moov = Moov {
            trak: vec![video_trak(), audio_trak()],
            ..Default::default()
        };
        moov.trak[0].edts = Some(Edts {
            elst: Some(Elst {
                entries: vec![ElstEntry {
                    segment_duration: 1000,
                    media_time: Some(0),
                    media_rate: 1.into(),
                }],
            }),
        });

        let inspection = inspect_moov(&moov);
        assert!(inspection.has_edit_list);
    }

    #[test]
    fn inspect_moov_detects_tx3g_subtitle() {
        let moov = Moov {
            trak: vec![
                video_trak(),
                audio_trak(),
                trak_with_codec(Codec::Tx3g(Tx3g::default())),
            ],
            ..Default::default()
        };
        let inspection = inspect_moov(&moov);
        assert_eq!(inspection.subtitle, Some(SubtitleFormat::Tx3g));
    }

    #[test]
    fn inspect_moov_detects_wvtt_subtitle() {
        let wvtt = Wvtt {
            plaintext: PlainText {
                data_reference_index: 1,
            },
            config: VttC {
                config: "WEBVTT\n".into(),
            },
            label: None,
            btrt: None,
        };
        let moov = Moov {
            trak: vec![
                video_trak(),
                audio_trak(),
                trak_with_codec(Codec::Wvtt(wvtt)),
            ],
            ..Default::default()
        };
        let inspection = inspect_moov(&moov);
        assert_eq!(inspection.subtitle, Some(SubtitleFormat::Wvtt));
    }

    #[test]
    fn inspect_moov_treats_other_non_av_track_as_unknown_subtitle() {
        // `Trak::default()` は `stsd.codecs` が空で `track_codec` が `None` を
        // 返すため対象外になる(コーデック情報が無いトラックは判定しようがない)。
        // ここでは「映像でも音声でも Tx3g/Wvtt でもない実在のコーデック」を持つ
        // トラックとして、`Codec::Unknown` (代表例: TTML の `stpp`) を使う。
        let moov = Moov {
            trak: vec![
                video_trak(),
                audio_trak(),
                trak_with_codec(Codec::Unknown(mp4_atom::FourCC::new(b"stpp"), vec![])),
            ],
            ..Default::default()
        };
        let inspection = inspect_moov(&moov);
        assert_eq!(inspection.subtitle, Some(SubtitleFormat::Unknown));
    }

    #[test]
    fn subtitle_format_extension_and_encoder_match() {
        assert_eq!(SubtitleFormat::Tx3g.extension(), "srt");
        assert_eq!(SubtitleFormat::Wvtt.extension(), "srt");
        assert_eq!(SubtitleFormat::Unknown.extension(), "ass");
        assert_eq!(SubtitleFormat::Tx3g.ffmpeg_encoder(), "srt");
        assert_eq!(SubtitleFormat::Unknown.ffmpeg_encoder(), "ass");
    }

    /// `run()` 自体の単体テストは `mp4-atom` での判定ロジック
    /// (`inspect_moov`)を主眼にしている。「前処理不要なら入力をそのまま返す」
    /// 「elst / 字幕を検出したら ffmpeg を呼ぶ」という分岐は実際の mp4 ファイルと
    /// ffmpeg が要る(合成 `Moov` では `read_moov` を通せない)ため、
    /// `tests/prepare_e2e.rs` の統合テストで確認する。ここでは
    /// 存在しない/mp4 として読めない入力を渡した場合に `read_moov` のエラーが
    /// そのまま伝播することだけを確認する。
    #[test]
    fn run_propagates_read_moov_error_for_invalid_input() {
        let dir = std::env::temp_dir().join(format!(
            "tachikaze-prepare-test-invalid-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let input = dir.join("IN.mp4");
        fs::write(&input, b"not a real mp4").unwrap();

        let err = run(&input, None, None).expect_err("mp4 として読めない入力はエラーになるはず");
        assert!(err
            .to_string()
            .contains("入力 mp4 の読み込みに失敗しました"));

        fs::remove_dir_all(&dir).ok();
    }
}
