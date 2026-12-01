//! 「参考曲」 (round 13 P3) for the AI link: the song's mix and a reference file, measured
//! side by side (loudness, peak, and how the energy spreads over frequency bands). Nothing
//! of the song changes.

use std::path::PathBuf;

use meloet_core::ai::heard::{AiHeardError, AiHeardFile, hear_file};
use meloet_core::ai::{AiAnalysisAsk, AiBandLayout, AiBandLevel};
use rmcp::model::{CallToolResult, RequestMetaObject};
use rmcp::{
    ErrorData as McpError, Peer, RoleServer, handler::server::wrapper::Parameters, schemars, tool,
    tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::analyze::{BandsArg, lufs, measure_ask};
use super::{Tools, closing, db, done, failed, levels_value, path_ok};

const HOW_TO_READ: &str = "share_percent is a band's part of all the energy; \
    balance_difference_db is 10·log10 of the song's share over the reference's in that band, \
    so it compares the balance and not the loudness: +3 means the band is 3 dB stronger in the \
    song, against the rest of its own sound, than in the reference. lufs_difference is the \
    song's integrated loudness minus the reference's (the reference is heard whole, the song \
    over the bars measured). A guide for the ear, not a target.";

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct CompareArgs {
    /// The first bar of the song to measure (from 1).
    #[schemars(range(min = 1, max = 9999))]
    pub from_bar: u32,
    /// The last bar, measured to its end.
    #[schemars(range(min = 1, max = 9999))]
    pub to_bar: u32,
    /// "five" (default) or "octave".
    #[serde(default)]
    pub bands: BandsArg,
    /// An audio file (wav, flac, mp3, ogg; absolute path) to compare with in place of the
    /// song's reference (「参考曲」).
    #[serde(default)]
    #[schemars(length(min = 1, max = 4096))]
    pub file: Option<String>,
}

fn power_db(power: f64) -> Option<f64> {
    (power > 0.0).then(|| (10.0 * power.log10() * 100.0).round() / 100.0)
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn bands_of(names: &[&'static str], levels: &[AiBandLevel]) -> Vec<Value> {
    (names.iter().zip(levels))
        .map(|(name, l)| {
            json!({
                "band": name,
                "dbfs": power_db(l.power),
                "share_percent": round1(l.share * 100.0),
            })
        })
        .collect()
}

fn heard_value(file: &std::path::Path, h: &AiHeardFile) -> Value {
    let names: Vec<&'static str> = h.bands.iter().map(|b| b.name).collect();
    json!({
        "file": file.display().to_string(),
        "sample_rate": h.sample_rate,
        "channels": h.channels,
        "seconds": round1(h.frames as f64 / f64::from(h.sample_rate.max(1))),
        "cut_at_seconds": h.cut.then_some(AiHeardFile::MOST_S),
        "peak_dbfs": db(h.peak),
        "rms_dbfs": db(h.rms),
        "lufs": lufs(h.lufs),
        "short_term_max_lufs": lufs(h.lufs_short_max),
        "bands": bands_of(&names, &h.levels),
    })
}

#[tool_router(router = reference_router, vis = "pub(super)")]
impl Tools {
    /// Compares bars of the song's mix with its reference (「参考曲」) or another audio file:
    /// LUFS, peak and the share of energy in each frequency band of both, and per band how
    /// much stronger the song is against its own balance. Renders as measure_mix does.
    #[tool(annotations(
        title = "Compare with reference",
        read_only_hint = true,
        open_world_hint = false
    ))]
    async fn compare_reference(
        &self,
        Parameters(a): Parameters<CompareArgs>,
        meta: RequestMetaObject,
        peer: Peer<RoleServer>,
        ct: CancellationToken,
    ) -> Result<CallToolResult, McpError> {
        check!(self.allowed());
        let read = check!(self.read().await);
        let file: PathBuf = match (&a.file, &read.song.session.reference) {
            (Some(file), _) => check!(path_ok(file)),
            (None, Some(reference)) => reference.clone(),
            (None, None) => {
                return Ok(failed(
                    "the song has no reference (「参考曲」); the person chooses one with \
                     「参考曲を選ぶ…」, or give `file`",
                ));
            }
        };
        if !file.is_file() {
            return Ok(failed(format!("there is no file at {}", file.display())));
        }
        let layout = match a.bands {
            BandsArg::Five => AiBandLayout::Five,
            BandsArg::Octave => AiBandLayout::Octave,
        };
        let mut ask = check!(measure_ask(&read, a.from_bar, a.to_bar, None, None, false));
        // The mix alone: no track is rendered by itself.
        ask.alone = Some(Vec::new());
        ask.analysis = Some(AiAnalysisAsk {
            bands: layout,
            compare: Vec::new(),
            cuts: Vec::new(),
        });
        let levels = check!(self.run_measure(ask, &meta, &peer, &ct).await);
        let Some(analysis) = &levels.analysis else {
            return Ok(closing());
        };
        let (path, stop) = (file.clone(), ct.clone());
        let heard =
            tokio::task::spawn_blocking(move || hear_file(&path, layout, &|| stop.is_cancelled()))
                .await;
        let heard = match heard {
            Ok(Ok(h)) => h,
            Ok(Err(AiHeardError::Stopped)) => return Ok(failed("the call was cancelled")),
            Ok(Err(AiHeardError::Unreadable(why))) => {
                return Ok(failed(format!(
                    "{} does not read as audio ({why})",
                    file.display()
                )));
            }
            Err(_) => return Ok(closing()),
        };
        let names: Vec<&'static str> = analysis.bands.iter().map(|b| b.name).collect();
        let song_levels = analysis.levels.first().map_or(&[][..], Vec::as_slice);
        let mut song = levels_value(&levels.master, levels.sample_rate);
        song["from_bar"] = json!(a.from_bar);
        song["to_bar"] = json!(a.to_bar);
        song["bands"] = json!(bands_of(&names, song_levels));
        let reference = heard_value(&file, &heard);
        let differences: Vec<Value> = (names.iter().zip(song_levels).zip(&heard.levels))
            .map(|((name, s), r)| {
                let diff = (s.share > 0.0 && r.share > 0.0)
                    .then(|| round1(10.0 * (s.share / r.share).log10()));
                json!({
                    "band": name,
                    "song_share_percent": round1(s.share * 100.0),
                    "reference_share_percent": round1(r.share * 100.0),
                    "balance_difference_db": diff,
                })
            })
            .collect();
        let lufs_difference = match (levels.master.lufs, heard.lufs) {
            (Some(s), Some(r)) => Some(round1(f64::from(s) - f64::from(r))),
            _ => None,
        };
        let mut lines = vec![format!(
            "Bars {} to {} of the song against {}: loudness difference {} LU.",
            a.from_bar,
            a.to_bar,
            file.file_name().map_or_else(
                || file.display().to_string(),
                |n| n.to_string_lossy().into_owned()
            ),
            lufs_difference.map_or_else(|| "unknown".to_owned(), |d| format!("{d:+.1}")),
        )];
        for d in &differences {
            lines.push(format!(
                "{}: song {}%, reference {}% ({}).",
                d["band"].as_str().unwrap_or(""),
                d["song_share_percent"],
                d["reference_share_percent"],
                d["balance_difference_db"]
                    .as_f64()
                    .map_or_else(|| "silent in one".to_owned(), |x| format!("{x:+.1} dB")),
            ));
        }
        let value = json!({
            "song": song,
            "reference": reference,
            "lufs_difference": lufs_difference,
            "bands": differences,
            "how_to_read": HOW_TO_READ,
        });
        lines.push(value.to_string());
        Ok(done(lines.join("\n"), value))
    }
}
