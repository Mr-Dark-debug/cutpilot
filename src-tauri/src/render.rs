//! Renders a timeline to MP4 with ffmpeg.
//!
//! Pass A assembles the kept clips in chunks (input seeking + re-encode = frame
//! accurate, short audio fades at every cut). Pass B overlays B-roll, titles and
//! captions, mixes a ducked music bed and normalises loudness to −14 LUFS.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::edit::Timeline;
use crate::project::Project;
use crate::{export, media, tools};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RenderOpts {
    /// "preview" (720p, fast) or "final".
    pub quality: String,
    pub captions: bool,
    /// "16:9" (source framing) or "9:16" (centre crop).
    pub aspect: String,
    pub broll: bool,
    pub titles: bool,
    pub music: bool,
}

impl Default for RenderOpts {
    fn default() -> Self {
        Self { quality: "final".into(), captions: false, aspect: "16:9".into(), broll: true, titles: true, music: true }
    }
}

/// Clips per pass-A ffmpeg run. Every clip is a decoder; 4K HEVC decoders take
/// a lot of memory, so big footage goes in smaller groups.
const CHUNK: usize = 24;
const CHUNK_4K: usize = 6;

fn even(x: f64) -> u32 {
    ((x / 2.0).round() as u32).max(1) * 2
}

fn out_size(tl: &Timeline, opts: &RenderOpts) -> (u32, u32) {
    let preview = opts.quality == "preview";
    if opts.aspect == "9:16" {
        return if preview { (720, 1280) } else { (1080, 1920) };
    }
    let (w, h) = (tl.width.max(2) as f64, tl.height.max(2) as f64);
    let max_h = if preview { 720.0 } else { 2160.0 };
    if h > max_h {
        (even(w * max_h / h), even(max_h))
    } else {
        (even(w), even(h))
    }
}

/// Scale + pad (contain) or scale + crop (cover) to exactly W×H.
fn fit(w: u32, h: u32, cover: bool) -> String {
    if cover {
        format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}")
    } else {
        format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black")
    }
}

fn font_file() -> Option<PathBuf> {
    font_from(&["arialbd.ttf", "segoeuib.ttf", "arial.ttf"])
}

fn font_from(names: &[&str]) -> Option<PathBuf> {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    names.iter().map(|f| PathBuf::from(&windir).join("Fonts").join(f)).find(|p| p.exists())
}

/// Indic scripts (Devanagari, Bengali, Gujarati, Tamil, Telugu…) need Nirmala UI.
fn needs_indic_font(text: &str) -> bool {
    text.chars().any(|c| ('\u{0900}'..='\u{0DFF}').contains(&c))
}

pub async fn render(
    project: &Project,
    tl: &Timeline,
    opts: &RenderOpts,
    out: &Path,
    cancel: &CancellationToken,
    progress: &(dyn Fn(f64, &str) + Send + Sync),
) -> Result<()> {
    if tl.clips.is_empty() {
        bail!("the edit has no clips to render");
    }
    let ffmpeg = tools::ffmpeg()?;
    let work = project.dir().join("work").join("render");
    if work.exists() {
        let _ = std::fs::remove_dir_all(&work);
    }
    std::fs::create_dir_all(&work)?;
    let (w, h) = out_size(tl, opts);
    let fps = format!("{}/{}", tl.fps_num, tl.fps_den);
    let vertical = opts.aspect == "9:16";
    let enc = media::h264_args(&opts.quality).await;

    // ---------------- pass A: assemble clips
    let big = project.sources.iter().filter_map(|s| s.info.as_ref()).any(|i| i.width as u64 * i.height as u64 > 2560 * 1440);
    let chunks: Vec<_> = tl.clips.chunks(if big { CHUNK_4K } else { CHUNK }).collect();
    let mut parts = vec![];
    for (ci, chunk) in chunks.iter().enumerate() {
        if cancel.is_cancelled() {
            bail!("cancelled");
        }
        let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y", "-progress", "pipe:1", "-nostats"].map(String::from).to_vec();
        let mut graph = String::new();
        for (i, c) in chunk.iter().enumerate() {
            let src = project.source(&c.source).ok_or_else(|| anyhow::anyhow!("source {} missing", c.source))?;
            let info = src.info.clone().unwrap_or_default();
            let dur = c.src_out - c.src_in;
            if big {
                args.extend(["-threads".into(), "2".into()]);
            }
            args.extend(["-ss".into(), format!("{:.6}", c.src_in), "-t".into(), format!("{dur:.6}"), "-i".into(), src.path.clone()]);
            if info.has_video {
                let zoom = if c.zoom > 1.001 { format!("crop=iw/{z:.4}:ih/{z:.4},", z = c.zoom) } else { String::new() };
                let _ = write!(graph, "[{i}:v]{zoom}{},fps={fps},format=yuv420p,setsar=1[v{i}];", fit(w, h, vertical));
            } else {
                let _ = write!(graph, "color=c=black:s={w}x{h}:r={fps}:d={dur:.6},format=yuv420p,setsar=1[v{i}];");
            }
            if info.has_audio && c.gain_db > -50.0 {
                let fade = 0.012_f64.min(dur / 4.0);
                let gain = if c.gain_db.abs() > 0.01 { format!(",volume={:.1}dB", c.gain_db) } else { String::new() };
                let _ = write!(
                    graph,
                    "[{i}:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,apad,atrim=0:{dur:.6},afade=t=in:d={fade:.3},afade=t=out:st={:.6}:d={fade:.3}{gain}[a{i}];",
                    (dur - fade).max(0.0)
                );
            } else {
                let _ = write!(graph, "anullsrc=r=48000:cl=stereo,atrim=0:{dur:.6}[a{i}];");
            }
        }
        for i in 0..chunk.len() {
            let _ = write!(graph, "[v{i}][a{i}]");
        }
        let _ = write!(graph, "concat=n={}:v=1:a=1[v][a]", chunk.len());
        let part = work.join(format!("part_{ci:03}.mkv"));
        args.extend(["-filter_complex".into(), graph, "-map".into(), "[v]".into(), "-map".into(), "[a]".into()]);
        args.extend(enc.clone());
        args.extend(["-c:a".into(), "pcm_s16le".into(), part.to_string_lossy().to_string()]);
        let chunk_dur: f64 = chunk.iter().map(|c| c.src_out - c.src_in).sum();
        let base = ci as f64 / chunks.len() as f64;
        let span = 1.0 / chunks.len() as f64;
        media::run_with_progress(&ffmpeg, &args, None, chunk_dur, cancel, &|f| {
            progress((base + f * span) * 0.6, "Assembling clips");
        })
        .await?;
        parts.push(part);
    }
    let list = work.join("parts.txt");
    let mut list_txt = String::new();
    for p in &parts {
        let _ = writeln!(list_txt, "file '{}'", p.file_name().unwrap().to_string_lossy());
    }
    std::fs::write(&list, list_txt)?;

    // Measure loudness first so pass B can normalise precisely (two-pass loudnorm).
    progress(0.6, "Measuring loudness");
    let measured = measure_loudness(&ffmpeg, &work, cancel).await.unwrap_or(None);
    let loudnorm = match &measured {
        Some(m) => format!(
            "loudnorm=I=-14:TP=-1.5:LRA=11:measured_I={}:measured_TP={}:measured_LRA={}:measured_thresh={}:offset={}:linear=true",
            m.i, m.tp, m.lra, m.thresh, m.offset
        ),
        None => "loudnorm=I=-14:TP=-1.5:LRA=11".to_string(),
    };

    // ---------------- pass B: overlays, captions, audio
    let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y", "-progress", "pipe:1", "-nostats", "-f", "concat", "-safe", "0", "-i", "parts.txt"]
        .map(String::from)
        .to_vec();
    let mut graph = String::new();
    let mut vlabel = "0:v".to_string();
    let mut input_n = 1;
    let mut video_filtered = false;

    if opts.broll {
        for (k, b) in tl.broll.iter().enumerate() {
            let Some(a) = &b.asset else { continue };
            if !Path::new(&a.path).exists() {
                continue;
            }
            let dur = b.end - b.start;
            if a.is_image {
                args.extend(["-loop".into(), "1".into(), "-t".into(), format!("{dur:.3}"), "-i".into(), a.path.clone()]);
            } else {
                let skip = ((a.duration - dur) / 3.0).max(0.0);
                args.extend([
                    "-stream_loop".into(),
                    "-1".into(),
                    "-ss".into(),
                    format!("{skip:.3}"),
                    "-t".into(),
                    format!("{dur:.3}"),
                    "-i".into(),
                    a.path.clone(),
                ]);
            }
            // Photos keep their whole frame over a blurred copy of themselves (no black bars, no
            // cropped-off heads on portrait shots).
            let look = if a.is_image {
                format!(
                    "split[pa{k}][pb{k}];[pa{k}]{},boxblur=24:2,eq=brightness=-0.08[pbg{k}];[pb{k}]{}[pfg{k}];[pbg{k}][pfg{k}]overlay=(W-w)/2:(H-h)/2",
                    fit(w, h, true),
                    format!("scale={w}:{h}:force_original_aspect_ratio=decrease")
                )
            } else {
                fit(w, h, true)
            };
            let _ = write!(
                graph,
                "[{input_n}:v]{look},fps={fps},format=yuv420p,setsar=1,setpts=PTS-STARTPTS+{:.6}/TB[b{k}];[{vlabel}][b{k}]overlay=eof_action=pass:enable='between(t,{:.4},{:.4})'[vb{k}];",
                b.start,
                b.start,
                b.end
            );
            vlabel = format!("vb{k}");
            input_n += 1;
            video_filtered = true;
        }
    }

    let font = font_file();
    if let Some(f) = &font {
        let _ = std::fs::copy(f, work.join("font.ttf"));
    }
    let indic = tl.titles.iter().any(|t| needs_indic_font(&t.text)) || (opts.captions && tl.captions.iter().any(|c| needs_indic_font(&c.text)));
    if indic {
        if let Some(f) = font_from(&["Nirmala.ttc", "Nirmala.ttf"]) {
            let name = if f.extension().map(|e| e == "ttc").unwrap_or(false) { "indic.ttc" } else { "indic.ttf" };
            let _ = std::fs::copy(&f, work.join(name));
        }
    }
    let indic_font = ["indic.ttc", "indic.ttf"].into_iter().find(|f| work.join(f).exists());
    if opts.titles && font.is_some() {
        for (k, t) in tl.titles.iter().enumerate() {
            std::fs::write(work.join(format!("title_{k}.txt")), &t.text)?;
            let scale = h as f64 / 1080.0;
            let (size, y) = match t.kind.as_str() {
                "lower_third" => ((46.0 * scale) as u32, "h*0.80"),
                "callout" => ((58.0 * scale) as u32, "h*0.72"),
                "meme" => ((92.0 * scale) as u32, "h*0.16"),
                _ => ((84.0 * scale) as u32, "(h-text_h)/2"),
            };
            // Plain white text with a soft shadow (no box), like a creator's own titles.
            let sh = ((3.0 * scale).round() as u32).max(2);
            let _ = write!(
                graph,
                "[{vlabel}]drawtext=fontfile={}:textfile=title_{k}.txt:expansion=none:fontsize={size}:fontcolor=white:shadowcolor=black@0.6:shadowx={sh}:shadowy={sh}:x=(w-text_w)/2:y={y}:enable='between(t,{:.4},{:.4})'[vt{k}];",
                match indic_font {
                    Some(f) if needs_indic_font(&t.text) => f,
                    _ => "font.ttf",
                },
                t.start,
                t.end
            );
            vlabel = format!("vt{k}");
            video_filtered = true;
        }
    }
    if opts.captions && !tl.captions.is_empty() {
        std::fs::write(work.join("captions.srt"), export::srt(tl))?;
        let size = if vertical { 14 } else { 18 };
        let margin = if vertical { 70 } else { 30 };
        let cap_font = if indic_font.is_some() && tl.captions.iter().any(|c| needs_indic_font(&c.text)) { "Nirmala UI" } else { "Arial" };
        let _ = write!(
            graph,
            "[{vlabel}]subtitles=captions.srt:fontsdir=.:force_style='FontName={cap_font},FontSize={size},Bold=1,PrimaryColour=&H00FFFFFF,OutlineColour=&H60000000,BackColour=&H80000000,BorderStyle=1,Outline=1,Shadow=1,Alignment=2,MarginV={margin}'[vc];"
        );
        vlabel = "vc".into();
        video_filtered = true;
    }

    // Audio.
    let cues: Vec<&crate::edit::TlAudio> = tl.audio.iter().filter(|a| Path::new(&a.path).exists()).filter(|a| opts.music || a.kind == "sfx").collect();
    let music = project.music.as_ref().filter(|m| opts.music && Path::new(m).exists() && !tl.audio.iter().any(|a| a.kind != "sfx"));
    if !cues.is_empty() {
        let (mut beds, mut fx) = (vec![], vec![]);
        for a in &cues {
            let len = a.end - a.start;
            if a.kind == "sfx" {
                args.extend(["-i".into(), a.path.clone()]);
            } else {
                args.extend(["-stream_loop".into(), "-1".into(), "-ss".into(), format!("{:.3}", a.src_in), "-t".into(), format!("{len:.3}"), "-i".into(), a.path.clone()]);
            }
            // Music sits well under the voice (and ducks further when someone talks); the
            // closing song is louder; effects are short accents.
            let base = match a.kind.as_str() {
                "song" => -5.0,
                "sfx" => -6.0,
                _ => -13.0,
            } + a.gain_db;
            let delay = (a.start * 1000.0).round() as u64;
            let mut chain = format!("[{input_n}:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,atrim=0:{len:.3}");
            if a.fade_in > 0.0 {
                let _ = write!(chain, ",afade=t=in:d={:.2}", a.fade_in.min(len / 2.0));
            }
            if a.fade_out > 0.0 {
                let _ = write!(chain, ",afade=t=out:st={:.3}:d={:.2}", (len - a.fade_out).max(0.0), a.fade_out.min(len / 2.0));
            }
            let _ = write!(chain, ",volume={base:.1}dB,adelay={delay}|{delay}[c{input_n}];");
            graph.push_str(&chain);
            if a.kind == "sfx" { fx.push(input_n) } else { beds.push(input_n) }
            input_n += 1;
        }
        let mut mix_inputs = vec!["voice".to_string()];
        if beds.is_empty() {
            let _ = write!(graph, "[0:a]anull[voice];");
        } else {
            let labels: String = beds.iter().map(|i| format!("[c{i}]")).collect();
            let _ = write!(
                graph,
                "[0:a]asplit=2[voice][key];{labels}amix=inputs={}:duration=longest:normalize=0[bed];\
                 [bed][key]sidechaincompress=threshold=0.025:ratio=8:attack=20:release=600:makeup=1[duck];",
                beds.len()
            );
            mix_inputs.push("duck".into());
        }
        mix_inputs.extend(fx.iter().map(|i| format!("c{i}")));
        let labels: String = mix_inputs.iter().map(|l| format!("[{l}]")).collect();
        let _ = write!(graph, "{labels}amix=inputs={}:duration=first:normalize=0,{loudnorm},aresample=48000[aout];", mix_inputs.len());
    } else if let Some(m) = music {
        args.extend(["-stream_loop".into(), "-1".into(), "-t".into(), format!("{:.3}", tl.duration), "-i".into(), m.clone()]);
        let fade_st = (tl.duration - 3.0).max(0.0);
        let _ = write!(
            graph,
            "[0:a]asplit=2[voice][key];[{input_n}:a]aresample=48000,aformat=channel_layouts=stereo,volume=0.35,afade=t=out:st={fade_st:.3}:d=3[mus];\
             [mus][key]sidechaincompress=threshold=0.03:ratio=10:attack=15:release=450[duck];\
             [voice][duck]amix=inputs=2:duration=first:normalize=0,{loudnorm},aresample=48000[aout];"
        );
    } else {
        let _ = write!(graph, "[0:a]{loudnorm},aresample=48000[aout];");
    }
    let graph = graph.trim_end_matches(';').to_string();
    args.extend(["-filter_complex".into(), graph]);
    if video_filtered {
        args.extend(["-map".into(), format!("[{vlabel}]")]);
        args.extend(enc.clone());
    } else {
        args.extend(["-map".into(), "0:v".into(), "-c:v".into(), "copy".into()]);
    }
    args.extend(["-map".into(), "[aout]".into(), "-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]);
    args.extend(["-movflags".into(), "+faststart".into(), "-t".into(), format!("{:.6}", tl.duration)]);
    let tmp_out = out.with_extension("rendering.mp4");
    args.push(tmp_out.to_string_lossy().to_string());
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    media::run_with_progress(&ffmpeg, &args, Some(work.clone()), tl.duration, cancel, &|f| {
        progress(0.6 + f * 0.4, "Adding B-roll, titles and sound");
    })
    .await?;
    if out.exists() {
        let _ = std::fs::remove_file(out);
    }
    std::fs::rename(&tmp_out, out)?;
    let _ = std::fs::remove_dir_all(&work);
    Ok(())
}

struct Loudness {
    i: String,
    tp: String,
    lra: String,
    thresh: String,
    offset: String,
}

/// First loudnorm pass over the assembled audio (cwd = render work dir).
async fn measure_loudness(ffmpeg: &Path, work: &Path, cancel: &CancellationToken) -> Result<Option<Loudness>> {
    let out = crate::proc::run(
        ffmpeg,
        &["-hide_banner", "-nostats", "-f", "concat", "-safe", "0", "-i", "parts.txt", "-vn", "-af", "loudnorm=I=-14:TP=-1.5:LRA=11:print_format=json", "-f", "null", "-"],
        crate::proc::RunOpts { cwd: Some(work.to_path_buf()), cancel: Some(cancel.clone()), keep_bytes: 256 * 1024, ..Default::default() },
    )
    .await?;
    let text = &out.stderr;
    let (Some(a), Some(b)) = (text.rfind('{'), text.rfind('}')) else { return Ok(None) };
    if b <= a {
        return Ok(None);
    }
    let v: serde_json::Value = match serde_json::from_str(&text[a..=b]) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    let g = |k: &str| v[k].as_str().map(String::from);
    let (Some(i), Some(tp), Some(lra), Some(thresh), Some(offset)) = (g("input_i"), g("input_tp"), g("input_lra"), g("input_thresh"), g("target_offset")) else {
        return Ok(None);
    };
    // Silence measures as -inf, which loudnorm can't take back.
    if [&i, &tp, &lra, &thresh, &offset].iter().any(|x| x.contains("inf") || x.contains("nan")) {
        return Ok(None);
    }
    Ok(Some(Loudness { i, tp, lra, thresh, offset }))
}

/// Pre-mixed audio stems for DaVinci Resolve: music (ducked under the voice),
/// the closing song and the sound effects, each one file that starts at 0 and
/// runs the whole edit. Returns (track name, path) for the stems that have content.
pub async fn audio_stems(project: &Project, tl: &Timeline, base: &Path, cancel: &CancellationToken) -> Result<Vec<(String, String)>> {
    let ffmpeg = tools::ffmpeg()?;
    let work = base.with_extension("stems");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work)?;
    // The voice as a key for ducking: every kept range of the (16 kHz mono)
    // analysis audio, silence where a clip is muted or has no sound.
    let silence = work.join("silence.wav");
    crate::proc::run_ok(
        &ffmpeg,
        &["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "anullsrc=r=16000:cl=mono", "-t", "120", "-c:a", "pcm_s16le", &silence.to_string_lossy()],
        crate::proc::RunOpts { keep_bytes: 16 * 1024, ..Default::default() },
    )
    .await?;
    let mut list = String::new();
    for c in &tl.clips {
        let wav = project.work_dir(&c.source).join("audio.wav");
        let len = c.src_out - c.src_in;
        if wav.exists() && c.gain_db > -50.0 {
            let _ = writeln!(list, "file '{}'\ninpoint {:.6}\noutpoint {:.6}", wav.to_string_lossy().replace('\\', "/").replace('\'', "'\\''"), c.src_in, c.src_out);
        } else {
            let mut left = len;
            while left > 0.0005 {
                let piece = left.min(120.0);
                let _ = writeln!(list, "file 'silence.wav'\ninpoint 0\noutpoint {piece:.6}");
                left -= piece;
            }
        }
    }
    std::fs::write(work.join("key.txt"), list)?;
    let key = work.join("key.wav");
    crate::proc::run_ok(
        &ffmpeg,
        &["-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i", "key.txt", "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le", &key.to_string_lossy()],
        crate::proc::RunOpts { cwd: Some(work.clone()), cancel: Some(cancel.clone()), keep_bytes: 64 * 1024, ..Default::default() },
    )
    .await?;

    let mut out = vec![];
    for (kind, label) in [("music", "Music"), ("song", "Song"), ("sfx", "Sound effects")] {
        let cues: Vec<&crate::edit::TlAudio> = tl.audio.iter().filter(|a| a.kind == kind && Path::new(&a.path).exists()).collect();
        if cues.is_empty() {
            continue;
        }
        let duck = kind != "sfx";
        let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y"].map(String::from).to_vec();
        let mut graph = String::new();
        let mut n = 0;
        if duck {
            args.extend(["-i".into(), key.to_string_lossy().to_string()]);
            n = 1;
        }
        let mut labels = String::new();
        for a in &cues {
            let len = a.end - a.start;
            if a.kind == "sfx" {
                args.extend(["-i".into(), a.path.clone()]);
            } else {
                args.extend(["-stream_loop".into(), "-1".into(), "-ss".into(), format!("{:.3}", a.src_in), "-t".into(), format!("{len:.3}"), "-i".into(), a.path.clone()]);
            }
            let base_db = match a.kind.as_str() {
                "song" => -5.0,
                "sfx" => -6.0,
                _ => -13.0,
            } + a.gain_db;
            let delay = (a.start * 1000.0).round() as u64;
            let _ = write!(graph, "[{n}:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,atrim=0:{len:.3}");
            if a.fade_in > 0.0 {
                let _ = write!(graph, ",afade=t=in:d={:.2}", a.fade_in.min(len / 2.0));
            }
            if a.fade_out > 0.0 {
                let _ = write!(graph, ",afade=t=out:st={:.3}:d={:.2}", (len - a.fade_out).max(0.0), a.fade_out.min(len / 2.0));
            }
            let _ = write!(graph, ",volume={base_db:.1}dB,adelay={delay}|{delay}[c{n}];");
            let _ = write!(labels, "[c{n}]");
            n += 1;
        }
        // A second longer than the edit: Resolve takes a clip that runs even one frame
        // past the end of its media as offline.
        let dur = tl.duration + 1.0;
        if cues.len() > 1 {
            let _ = write!(graph, "{labels}amix=inputs={}:duration=longest:normalize=0[mix];", cues.len());
        } else {
            let _ = write!(graph, "{labels}anull[mix];");
        }
        if duck {
            let _ = write!(
                graph,
                "[0:a]aresample=48000,aformat=channel_layouts=stereo[key];[mix][key]sidechaincompress=threshold=0.025:ratio=8:attack=20:release=600:makeup=1[d];[d]apad=whole_dur={dur:.3},atrim=0:{dur:.3}[out]"
            );
        } else {
            let _ = write!(graph, "[mix]apad=whole_dur={dur:.3},atrim=0:{dur:.3}[out]");
        }
        let file = PathBuf::from(format!("{}-{kind}.m4a", base.to_string_lossy()));
        args.extend(["-filter_complex".into(), graph, "-map".into(), "[out]".into(), "-c:a".into(), "aac".into(), "-b:a".into(), "192k".into(), file.to_string_lossy().to_string()]);
        crate::proc::run_ok(&ffmpeg, &args, crate::proc::RunOpts { cancel: Some(cancel.clone()), keep_bytes: 64 * 1024, ..Default::default() }).await?;
        out.push((label.to_string(), file.to_string_lossy().to_string()));
    }
    let _ = std::fs::remove_dir_all(&work);
    Ok(out)
}
