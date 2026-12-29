//! Generated media: the sound-effect library, photo collages, the end card and
//! the beat grid of the closing song. Everything is made with ffmpeg, so there
//! is nothing to download or license.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use tokio_util::sync::CancellationToken;

use crate::{proc, tools, util};

/// (name, seconds, aevalsrc expression, extra filters)
const SOUNDS: &[(&str, f64, &str, &str)] = &[
    // Air moving past: band-passed noise swelling and falling away.
    ("whoosh", 0.7, "(random(0)*2-1)*pow(sin(PI*t/0.7),3)", "bandpass=f=900:width_type=o:w=2,highpass=f=200,volume=2.2"),
    ("swoosh", 0.35, "(random(0)*2-1)*pow(sin(PI*t/0.35),2)", "bandpass=f=2600:width_type=o:w=1.6,volume=2.4"),
    // Deep hit with a falling pitch (the "vine boom" family).
    ("boom", 1.4, "0.95*sin(2*PI*(38*t+90*(1-exp(-7*t))/7))*exp(-2.2*t)+0.25*(random(0)*2-1)*exp(-40*t)", "lowpass=f=900,acompressor=threshold=0.2:ratio=4,volume=1.6"),
    // Cartoon wood knock.
    ("bonk", 0.35, "0.8*sin(2*PI*520*t)*exp(-22*t)+0.45*sin(2*PI*833*t)*exp(-30*t)+0.3*sin(2*PI*1290*t)*exp(-45*t)", "volume=1.4"),
    ("pop", 0.14, "0.9*sin(2*PI*(260*t+700*(1-exp(-40*t))/40))*exp(-28*t)", "volume=1.3"),
    // Bright bell.
    ("ding", 1.6, "0.5*sin(2*PI*1318*t)*exp(-3*t)+0.25*sin(2*PI*2637*t)*exp(-4*t)+0.18*sin(2*PI*3627*t)*exp(-5*t)+0.1*sin(2*PI*5272*t)*exp(-7*t)", "volume=1.2"),
    // Tension build-up.
    ("riser", 2.2, "(0.35*sin(2*PI*(180*t+260*t*t))+0.25*(random(0)*2-1))*pow(t/2.2,2)", "highpass=f=150,volume=1.6"),
    ("shutter", 0.28, "(random(0)*2-1)*(exp(-90*t)+0.8*exp(-90*abs(t-0.12))*gt(t,0.12))", "bandpass=f=3000:width_type=o:w=2,volume=1.8"),
    ("glitch", 0.45, "0.5*if(gt(sin(2*PI*(200+900*mod(floor(t*23)*7,11)/11)*t),0),1,-1)*lt(mod(t,0.09),0.06)", "lowpass=f=6000,volume=0.9"),
    // Comedy slide whistle going up.
    ("slide_whistle", 0.9, "0.6*sin(2*PI*(600*t+700*t*t/0.9)+3*sin(2*PI*6*t))*sin(PI*t/0.9)", "volume=1.0"),
    // "Wah wah wah waaah": four falling notes, the last one wobbling.
    ("sad_trombone", 2.4, "0.3*(sin(2*PI*f*t)+0.5*sin(4*PI*f*t)+0.3*sin(6*PI*f*t)+0.2*sin(8*PI*f*t))*(1-exp(-40*mod(t,0.45)))*if(lt(t,1.35),exp(-1.5*mod(t,0.45)),exp(-1.2*(t-1.35)))", "lowpass=f=2500,volume=1.4"),
    // Awkward silence.
    ("crickets", 2.4, "0.25*sin(2*PI*4600*t)*gt(sin(2*PI*28*t),0)*lt(mod(t,0.6),0.18)*(1-0.4*lt(mod(t,1.2),0.6))", "highpass=f=3000,volume=1.2"),
    ("record_scratch", 0.55, "0.5*sin(2*PI*(300*t+250*sin(2*PI*5*t)))*exp(-3*t)+0.35*(random(0)*2-1)*exp(-6*t)", "bandpass=f=1400:width_type=o:w=3,volume=1.8"),
    // Little fanfare: C E G C.
    ("tada", 1.3, "0.3*(sin(2*PI*523*t)*gte(t,0)+sin(2*PI*659*t)*gte(t,0.08)+sin(2*PI*784*t)*gte(t,0.16)+sin(2*PI*1046*t)*gte(t,0.24))*exp(-2.2*t)", "volume=1.3"),
];

pub fn sounds_dir() -> PathBuf {
    util::app_data_dir().join("sfx")
}

pub fn sound_path(name: &str) -> PathBuf {
    sounds_dir().join(format!("{name}.wav"))
}

pub fn sound_length(name: &str) -> f64 {
    SOUNDS.iter().find(|s| s.0 == name).map(|s| s.1).unwrap_or(1.0)
}

/// Makes any missing sound-effect files.
pub async fn ensure_sounds() -> Result<()> {
    let ffmpeg = tools::ffmpeg()?;
    std::fs::create_dir_all(sounds_dir())?;
    for (name, dur, expr, filters) in SOUNDS {
        let out = sound_path(name);
        if out.exists() {
            continue;
        }
        // The trombone's pitch steps down note by note.
        let expr = expr.replace("f*", "(233-12*min(floor(t/0.45),3))*");
        let src = format!("aevalsrc='{expr}':s=48000:d={dur}");
        let af = format!("{filters},afade=t=out:st={:.3}:d=0.04,aformat=sample_fmts=s16:channel_layouts=stereo", (dur - 0.04).max(0.0));
        let tmp = out.with_extension("tmp.wav");
        proc::run_ok(
            &ffmpeg,
            &["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", &src, "-af", &af, "-ar", "48000", &tmp.to_string_lossy()],
            proc::RunOpts { keep_bytes: 16 * 1024, ..Default::default() },
        )
        .await?;
        std::fs::rename(&tmp, &out)?;
    }
    Ok(())
}

/// 2–4 photos on a blurred copy of the first one, each with a white border and a
/// slight tilt, like prints thrown on a table.
pub async fn collage(photos: &[String], out: &Path, w: u32, h: u32, cancel: &CancellationToken) -> Result<()> {
    if photos.is_empty() {
        bail!("no photos for the collage");
    }
    let ffmpeg = tools::ffmpeg()?;
    let n = photos.len().min(4);
    let (cols, rows) = match n {
        1 => (1, 1),
        2 => (2, 1),
        3 => (3, 1),
        _ => (2, 2),
    };
    let cell_w = w as f64 / cols as f64;
    let cell_h = h as f64 / rows as f64;
    let box_w = (cell_w * if n == 3 { 0.84 } else { 0.78 }) as u32 / 2 * 2;
    let box_h = (cell_h * if rows == 2 { 0.8 } else { 0.7 }) as u32 / 2 * 2;
    let border = (h / 120).max(6);
    let tilts = [-3.0_f64, 2.5, -2.0, 3.0];
    let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y"].map(String::from).to_vec();
    for p in photos.iter().take(n) {
        args.extend(["-i".into(), p.clone()]);
    }
    let mut g = format!(
        "[0:v]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},boxblur=40:3,eq=brightness=-0.12:saturation=0.8,format=rgba[bg];"
    );
    for i in 0..n {
        let a = tilts[i] * std::f64::consts::PI / 180.0;
        let _ = std::fmt::Write::write_fmt(
            &mut g,
            format_args!(
                "[{i}:v]scale={box_w}:{box_h}:force_original_aspect_ratio=decrease,pad=iw+{b2}:ih+{b2}:{border}:{border}:color=white,format=rgba,rotate={a:.4}:c=none:ow=rotw({a:.4}):oh=roth({a:.4})[p{i}];",
                b2 = border * 2
            ),
        );
    }
    let mut last = "bg".to_string();
    for i in 0..n {
        let (c, r) = (i % cols, i / cols);
        let cx = cell_w * (c as f64 + 0.5);
        let cy = cell_h * (r as f64 + 0.5);
        let _ = std::fmt::Write::write_fmt(&mut g, format_args!("[{last}][p{i}]overlay=x={cx:.0}-w/2:y={cy:.0}-h/2[o{i}];"));
        last = format!("o{i}");
    }
    let g = format!("{g}[{last}]format=yuv420p[out]");
    args.extend(["-filter_complex".into(), g, "-map".into(), "[out]".into(), "-frames:v".into(), "1".into(), "-update".into(), "1".into(), "-q:v".into(), "3".into()]);
    args.push(out.to_string_lossy().to_string());
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    proc::run_ok(&ffmpeg, &args, proc::RunOpts { cancel: Some(cancel.clone()), keep_bytes: 32 * 1024, ..Default::default() }).await?;
    if !out.exists() {
        bail!("ffmpeg made no collage");
    }
    Ok(())
}

/// End card: black, with the left side kept free for YouTube's end-screen
/// elements and a little sticky note bouncing around the right side, changing
/// colour on every bounce.
pub async fn end_card(out: &Path, text: &str, w: u32, h: u32, fps: (u32, u32), dur: f64, cancel: &CancellationToken) -> Result<()> {
    let ffmpeg = tools::ffmpeg()?;
    let work = out.with_extension("parts");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work)?;
    let scale = h as f64 / 1080.0;
    let (nw, nh) = ((176.0 * scale) as u32 / 2 * 2, (176.0 * scale) as u32 / 2 * 2);
    let font = crate::media::font_arg();
    std::fs::write(work.join("note.txt"), text)?;
    let colors = ["0xF7F3E8", "0x5EA8E0", "0xF29BB5", "0x7ED67E"];
    for (i, c) in colors.iter().enumerate() {
        let draw = match &font {
            Some(f) => format!(
                ",drawtext=fontfile='{f}':textfile=note.txt:expansion=none:fontsize={}:fontcolor=0x222222:line_spacing={}:x=(w-text_w)/2:y=(h-text_h)/2",
                (22.0 * scale) as u32,
                (4.0 * scale) as u32
            ),
            None => String::new(),
        };
        proc::run_ok(
            &ffmpeg,
            &[
                "-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", &format!("color=c={c}:s={nw}x{nh}"),
                "-vf", &format!("format=rgb24{draw}"), "-frames:v", "1", "-update", "1", &format!("note{i}.png"),
            ],
            proc::RunOpts { cwd: Some(work.clone()), cancel: Some(cancel.clone()), keep_bytes: 16 * 1024, ..Default::default() },
        )
        .await?;
    }
    // The note bounces around the whole frame (DVD-logo style), at different
    // speeds on x and y so its path wanders all over the screen.
    let (x0, x1) = (w / 60, w - nw - w / 60);
    let (y0, y1) = (h / 30, h - nh - h / 30);
    let (rw, rh) = ((x1 - x0) as f64, (y1 - y0) as f64);
    let (vx, vy) = (rw / 2.9, rh / 2.1);
    let x = format!("{x0}+abs(mod(t*{vx:.2}+{:.1},{:.1})-{rw:.1})", rw * 0.3, rw * 2.0);
    let y = format!("{y0}+abs(mod(t*{vy:.2}+{:.1},{:.1})-{rh:.1})", rh * 0.7, rh * 2.0);
    let bounce = format!("(floor((t*{vx:.2}+{:.1})/{rw:.1})+floor((t*{vy:.2}+{:.1})/{rh:.1}))", rw * 0.3, rh * 0.7);
    let rate = format!("{}/{}", fps.0, fps.1);
    let mut g = format!("color=c=black:s={w}x{h}:r={rate}:d={dur:.3}[b];");
    let mut last = "b".to_string();
    for i in 0..4 {
        let _ = std::fmt::Write::write_fmt(
            &mut g,
            format_args!("[{last}][{i}:v]overlay=x='{x}':y='{y}':eval=frame:enable='eq(mod({bounce},4),{i})'[o{i}];"),
        );
        last = format!("o{i}");
    }
    let g = format!("{g}[{last}]format=yuv420p[v]");
    let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y"].map(String::from).to_vec();
    for i in 0..4 {
        args.extend(["-loop".into(), "1".into(), "-i".into(), format!("note{i}.png")]);
    }
    args.extend(["-filter_complex".into(), g, "-map".into(), "[v]".into(), "-t".into(), format!("{dur:.3}"), "-r".into(), rate.clone()]);
    args.extend(["-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p"].map(String::from));
    args.push(out.to_string_lossy().to_string());
    proc::run_ok(&ffmpeg, &args, proc::RunOpts { cwd: Some(work.clone()), cancel: Some(cancel.clone()), keep_bytes: 32 * 1024, ..Default::default() }).await?;
    let _ = std::fs::remove_dir_all(&work);
    if !out.exists() {
        bail!("ffmpeg made no end card");
    }
    Ok(())
}

/// Beat times (seconds) of a song: onset strength → tempo by autocorrelation →
/// the phase that lines up best with the onsets.
pub async fn beats(song: &Path, cancel: &CancellationToken) -> Result<Vec<f64>> {
    const SR: usize = 22050;
    const HOP: usize = 441; // 20 ms
    let ffmpeg = tools::ffmpeg()?;
    let tmp = std::env::temp_dir().join(format!("cutpilot-beats-{}.f32", std::process::id()));
    proc::run_ok(
        &ffmpeg,
        &["-hide_banner", "-loglevel", "error", "-y", "-i", &song.to_string_lossy(), "-vn", "-ac", "1", "-ar", "22050", "-f", "f32le", &tmp.to_string_lossy()],
        proc::RunOpts { cancel: Some(cancel.clone()), keep_bytes: 16 * 1024, ..Default::default() },
    )
    .await?;
    let raw = std::fs::read(&tmp)?;
    let _ = std::fs::remove_file(&tmp);
    let samples: Vec<f32> = raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    Ok(beats_from_samples(&samples, SR, HOP))
}

pub fn beats_from_samples(samples: &[f32], sr: usize, hop: usize) -> Vec<f64> {
    if samples.len() < sr * 2 {
        return vec![];
    }
    // Log-energy rises per hop = onset strength.
    let frames = samples.len() / hop;
    let energy: Vec<f64> = (0..frames)
        .map(|i| {
            let s = &samples[i * hop..((i + 2) * hop).min(samples.len())];
            (s.iter().map(|x| (*x as f64) * (*x as f64)).sum::<f64>() / s.len() as f64 + 1e-9).ln()
        })
        .collect();
    let mut onset: Vec<f64> = vec![0.0; frames];
    for i in 1..frames {
        onset[i] = (energy[i] - energy[i - 1]).max(0.0);
    }
    let mean = onset.iter().sum::<f64>() / frames as f64;
    for o in onset.iter_mut() {
        *o = (*o - mean).max(0.0);
    }
    let fps = sr as f64 / hop as f64;
    // Tempo between 70 and 180 BPM, with a gentle preference for ~110.
    let (mut best_lag, mut best) = (0usize, f64::MIN);
    let lag_min = (fps * 60.0 / 180.0).floor() as usize;
    let lag_max = (fps * 60.0 / 70.0).ceil() as usize;
    for lag in lag_min..=lag_max.min(frames / 2) {
        let ac: f64 = (lag..frames).map(|i| onset[i] * onset[i - lag]).sum::<f64>() / (frames - lag) as f64;
        let bpm = 60.0 * fps / lag as f64;
        let weight = (-((bpm / 110.0).log2().powi(2)) / 0.8).exp();
        let score = ac * (0.6 + 0.4 * weight);
        if score > best {
            best = score;
            best_lag = lag;
        }
    }
    if best_lag == 0 {
        return vec![];
    }
    let period = best_lag as f64;
    let (mut best_phase, mut best_sum) = (0usize, f64::MIN);
    for phase in 0..best_lag {
        let mut sum = 0.0;
        let mut k = phase as f64;
        while (k as usize) < frames {
            sum += onset[k as usize];
            k += period;
        }
        if sum > best_sum {
            best_sum = sum;
            best_phase = phase;
        }
    }
    let mut out = vec![];
    let mut k = best_phase as f64;
    while (k as usize) < frames {
        out.push(k / fps);
        k += period;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_tempo_of_a_click_track() {
        let sr = 22050;
        let bpm = 120.0;
        let mut s = vec![0.0f32; sr * 12];
        let mut t = 0.25;
        while t < 11.9 {
            let i = (t * sr as f64) as usize;
            for j in 0..400 {
                s[i + j] = (1.0 - j as f32 / 400.0) * if j % 2 == 0 { 0.8 } else { -0.8 };
            }
            t += 60.0 / bpm;
        }
        let b = beats_from_samples(&s, sr, 441);
        assert!(b.len() > 15, "{b:?}");
        let gaps: Vec<f64> = b.windows(2).map(|w| w[1] - w[0]).collect();
        let avg = gaps.iter().sum::<f64>() / gaps.len() as f64;
        assert!((avg - 0.5).abs() < 0.03, "avg {avg}");
        assert!((b[0] - 0.25).abs() < 0.04 || ((b[0] - 0.25) % 0.5).abs() < 0.04, "{b:?}");
    }
}
