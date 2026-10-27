//! Edit decisions.
//!
//! `Plan` is what the AI returns: it only references utterance ids, never raw
//! timestamps. `resolve_plan` turns it into an `Edit` (clips with exact source
//! times, B-roll/titles anchored to source time). `timeline` lays the edit out
//! on a frame grid for export, render and preview.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::media::{standard_rate, MediaInfo};
use crate::transcribe::{Utterance, Word};

// ------------------------------------------------------------------ plan (AI)

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlanSegment {
    pub ids: Vec<String>,
    pub label: String,
    pub reason: String,
    /// Fast montage: every shot is trimmed to a beat-length flash, muted under music.
    pub montage: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlanBroll {
    pub at: String,
    pub offset: f64,
    pub duration: f64,
    pub query: String,
    pub library: Option<String>,
    /// 2–4 photo ids shown together as a collage.
    pub photos: Vec<String>,
    pub reason: String,
}

/// A meme moment: a sound effect, an optional punch-in and an optional caption.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlanFx {
    pub at: String,
    pub offset: f64,
    pub duration: f64,
    pub sound: String,
    pub zoom: String,
    pub caption: String,
}

/// Background music from `from` (start of that utterance/shot) to `to` (its end).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlanMusic {
    pub from: String,
    pub to: String,
    pub track: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlanTitle {
    pub at: String,
    pub offset: f64,
    pub duration: f64,
    pub text: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlanChapter {
    pub at: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Youtube {
    pub titles: Vec<String>,
    pub description: String,
    pub tags: Vec<String>,
    pub thumbnail_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Plan {
    pub title: String,
    pub summary: String,
    pub segments: Vec<PlanSegment>,
    pub broll: Vec<PlanBroll>,
    pub titles: Vec<PlanTitle>,
    pub chapters: Vec<PlanChapter>,
    pub fx: Vec<PlanFx>,
    pub music: Vec<PlanMusic>,
    pub youtube: Youtube,
    pub notes: String,
}

/// Sound effects the AI can use (see `fx::SOUNDS`).
pub const SOUNDS: &[&str] = &[
    "none", "whoosh", "swoosh", "boom", "bonk", "pop", "ding", "riser", "shutter", "glitch", "slide_whistle", "sad_trombone", "crickets", "record_scratch", "tada",
];

/// JSON schema for `Plan` (strict mode compatible: all keys required, no extras).
pub fn plan_schema() -> serde_json::Value {
    serde_json::json!({
      "type": "object",
      "additionalProperties": false,
      "required": ["title", "summary", "segments", "broll", "titles", "chapters", "fx", "music", "youtube", "notes"],
      "properties": {
        "title": {"type": "string"},
        "summary": {"type": "string"},
        "segments": {"type": "array", "items": {
          "type": "object", "additionalProperties": false,
          "required": ["ids", "label", "reason", "montage"],
          "properties": {
            "ids": {"type": "array", "items": {"type": "string"}},
            "label": {"type": "string"},
            "reason": {"type": "string"},
            "montage": {"type": "boolean"}
          }}},
        "broll": {"type": "array", "items": {
          "type": "object", "additionalProperties": false,
          "required": ["at", "offset", "duration", "query", "library", "photos", "reason"],
          "properties": {
            "at": {"type": "string"},
            "offset": {"type": "number"},
            "duration": {"type": "number"},
            "query": {"type": "string"},
            "library": {"type": ["string", "null"]},
            "photos": {"type": "array", "items": {"type": "string"}},
            "reason": {"type": "string"}
          }}},
        "titles": {"type": "array", "items": {
          "type": "object", "additionalProperties": false,
          "required": ["at", "offset", "duration", "text", "kind"],
          "properties": {
            "at": {"type": "string"},
            "offset": {"type": "number"},
            "duration": {"type": "number"},
            "text": {"type": "string"},
            "kind": {"type": "string", "enum": ["title", "lower_third", "callout", "meme"]}
          }}},
        "chapters": {"type": "array", "items": {
          "type": "object", "additionalProperties": false,
          "required": ["at", "title"],
          "properties": {"at": {"type": "string"}, "title": {"type": "string"}}}},
        "fx": {"type": "array", "items": {
          "type": "object", "additionalProperties": false,
          "required": ["at", "offset", "duration", "sound", "zoom", "caption"],
          "properties": {
            "at": {"type": "string"},
            "offset": {"type": "number"},
            "duration": {"type": "number"},
            "sound": {"type": "string", "enum": SOUNDS},
            "zoom": {"type": "string", "enum": ["none", "punch"]},
            "caption": {"type": "string"}
          }}},
        "music": {"type": "array", "items": {
          "type": "object", "additionalProperties": false,
          "required": ["from", "to", "track"],
          "properties": {"from": {"type": "string"}, "to": {"type": "string"}, "track": {"type": "string"}}}},
        "youtube": {
          "type": "object", "additionalProperties": false,
          "required": ["titles", "description", "tags", "thumbnail_text"],
          "properties": {
            "titles": {"type": "array", "items": {"type": "string"}},
            "description": {"type": "string"},
            "tags": {"type": "array", "items": {"type": "string"}},
            "thumbnail_text": {"type": "string"}
          }},
        "notes": {"type": "string"}
      }
    })
}

// ------------------------------------------------------------------ edit

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Segment {
    pub label: String,
    pub reason: String,
    pub montage: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Clip {
    pub id: String,
    pub source: String,
    pub start: f64,
    pub end: f64,
    pub segment: usize,
    pub enabled: bool,
    pub text: String,
    /// Punch-in zoom (1.0 = none; 0 in older edits also means none).
    pub zoom: f64,
    /// Volume change of the clip's own sound in dB (montage shots are muted).
    pub gain_db: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Asset {
    /// library | pexels | pixabay | file
    pub kind: String,
    pub id: String,
    pub path: String,
    pub thumb: String,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub credit: String,
    pub url: String,
    pub is_image: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Broll {
    pub id: String,
    pub source: String,
    pub anchor: f64,
    pub duration: f64,
    pub query: String,
    pub reason: String,
    pub library: Option<String>,
    /// Photo ids shown as a collage (the asset is the rendered collage image).
    pub photos: Vec<String>,
    pub asset: Option<Asset>,
    pub enabled: bool,
}

/// A sound effect at a source moment.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SfxItem {
    pub id: String,
    pub source: String,
    pub anchor: f64,
    pub sound: String,
    pub gain_db: f64,
    pub enabled: bool,
}

/// A punch-in (zoom) over a stretch of source time.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EffectItem {
    pub id: String,
    pub source: String,
    pub anchor: f64,
    pub duration: f64,
    pub zoom: f64,
    pub enabled: bool,
}

/// Background music between two source moments.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MusicCue {
    pub id: String,
    /// Track id (M1…) and its file.
    pub track: String,
    pub path: String,
    pub name: String,
    pub track_duration: f64,
    pub source_from: String,
    pub anchor_from: f64,
    pub source_to: String,
    pub anchor_to: f64,
    pub gain_db: f64,
    pub enabled: bool,
}

/// The closing song: it ends exactly with the video and fades in under the last lines.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Ending {
    pub song: String,
    pub name: String,
    pub duration: f64,
    pub gain_db: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TitleItem {
    pub id: String,
    pub source: String,
    pub anchor: f64,
    pub duration: f64,
    pub text: String,
    pub kind: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Chapter {
    pub source: String,
    pub anchor: f64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Edit {
    pub version: u32,
    pub created: String,
    pub kind: String,
    pub engine: String,
    pub request: String,
    pub title: String,
    pub summary: String,
    pub notes: String,
    pub segments: Vec<Segment>,
    pub clips: Vec<Clip>,
    pub broll: Vec<Broll>,
    pub titles: Vec<TitleItem>,
    pub chapters: Vec<Chapter>,
    pub sfx: Vec<SfxItem>,
    pub effects: Vec<EffectItem>,
    pub music: Vec<MusicCue>,
    pub ending: Option<Ending>,
    pub youtube: Youtube,
    pub warnings: Vec<String>,
    /// Fields from newer versions, kept as-is.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Copy)]
pub struct CutParams {
    /// Pauses up to this length inside kept speech are left alone.
    pub pause_keep: f64,
    pub pre_pad: f64,
    pub post_pad: f64,
}

impl Default for CutParams {
    fn default() -> Self {
        Self { pause_keep: 0.45, pre_pad: 0.10, post_pad: 0.18 }
    }
}

/// Turns an AI plan into an edit. `durations` maps source id → duration.
pub fn resolve_plan(plan: &Plan, utts: &[Utterance], durations: &HashMap<String, f64>, library_ids: &HashSet<String>, params: CutParams) -> Edit {
    let mut warnings = vec![];
    let by_id: HashMap<&str, usize> = utts.iter().enumerate().map(|(i, u)| (u.id.as_str(), i)).collect();
    let mut used: HashSet<usize> = HashSet::new();
    let mut segments = vec![];
    let mut clips: Vec<Clip> = vec![];

    for seg in &plan.segments {
        let mut idxs = vec![];
        for id in &seg.ids {
            let key = id.trim().trim_start_matches('[').trim_end_matches(']');
            match by_id.get(key) {
                Some(&i) if used.insert(i) => idxs.push(i),
                Some(_) => warnings.push(format!("{key} was used twice; kept the first use")),
                None => warnings.push(format!("unknown utterance id {key} ignored")),
            }
        }
        if idxs.is_empty() {
            continue;
        }
        let seg_idx = segments.len();
        segments.push(Segment { label: seg.label.clone(), reason: seg.reason.clone(), montage: seg.montage });

        let mut run: Vec<usize> = vec![];
        let flush = |run: &mut Vec<usize>, clips: &mut Vec<Clip>| {
            if run.is_empty() {
                return;
            }
            let first = &utts[run[0]];
            let last = &utts[*run.last().unwrap()];
            let dur = durations.get(&first.source).copied().unwrap_or(f64::MAX);
            // Neighbours in the source (kept or not) bound the handles.
            let prev_end = run[0]
                .checked_sub(1)
                .map(|i| &utts[i])
                .filter(|u| u.source == first.source)
                .map(|u| u.end)
                .unwrap_or(0.0);
            let next_start = utts
                .get(run.last().unwrap() + 1)
                .filter(|u| u.source == first.source)
                .map(|u| u.start)
                .unwrap_or(dur);
            let pre = params.pre_pad.min(((first.start - prev_end) / 2.0).max(0.0));
            let post = params.post_pad.min(((next_start - last.end) / 2.0).max(0.0));
            let start = (first.start - pre).max(0.0);
            let end = (last.end + post).min(dur);
            let text = run.iter().map(|&i| utts[i].text.as_str()).collect::<Vec<_>>().join(" ");
            clips.push(Clip {
                id: String::new(),
                source: first.source.clone(),
                start,
                end,
                segment: seg_idx,
                enabled: true,
                text,
                zoom: 1.0,
                gain_db: 0.0,
            });
            run.clear();
        };
        for &i in &idxs {
            // Montage shots are separate flashes, never merged.
            if seg.montage && !run.is_empty() {
                flush(&mut run, &mut clips);
            }
            if let Some(&prev) = run.last() {
                let a = &utts[prev];
                let b = &utts[i];
                let contiguous = i == prev + 1 && a.source == b.source && b.start - a.end <= params.pause_keep;
                if !contiguous {
                    flush(&mut run, &mut clips);
                }
            }
            run.push(i);
        }
        flush(&mut run, &mut clips);
    }
    for (n, c) in clips.iter_mut().enumerate() {
        c.id = format!("c{}", n + 1);
    }

    let anchor = |at: &str, offset: f64, warnings: &mut Vec<String>, what: &str| -> Option<(String, f64)> {
        let key = at.trim();
        match by_id.get(key) {
            Some(&i) => {
                let u = &utts[i];
                let t = (u.start + offset.max(0.0)).min(u.end.max(u.start));
                Some((u.source.clone(), t))
            }
            None => {
                warnings.push(format!("{what} anchored to unknown id {key} ignored"));
                None
            }
        }
    };

    let mut broll = vec![];
    for (n, b) in plan.broll.iter().enumerate() {
        let Some((source, t)) = anchor(&b.at, b.offset, &mut warnings, "B-roll") else { continue };
        let library = b.library.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && s != "null");
        let library = match library {
            Some(l) if library_ids.contains(&l) => Some(l),
            Some(l) => {
                warnings.push(format!("library clip {l} doesn't exist; will search stock instead"));
                None
            }
            None => None,
        };
        let mut photos: Vec<String> = b.photos.iter().map(|x| x.trim().to_string()).filter(|x| library_ids.contains(x)).collect();
        photos.dedup();
        photos.truncate(4);
        // A one-photo "collage" is just that photo.
        let (library, photos) = match (library, photos.len()) {
            (None, 1) => (Some(photos[0].clone()), vec![]),
            (l, _) => (l, photos),
        };
        broll.push(Broll {
            id: format!("b{}", n + 1),
            source,
            anchor: t,
            duration: b.duration.clamp(1.0, 12.0),
            query: b.query.trim().to_string(),
            reason: b.reason.clone(),
            library,
            photos,
            asset: None,
            enabled: true,
        });
    }
    let mut titles = vec![];
    for (n, t) in plan.titles.iter().enumerate() {
        let Some((source, a)) = anchor(&t.at, t.offset, &mut warnings, "Title") else { continue };
        if t.text.trim().is_empty() {
            continue;
        }
        titles.push(TitleItem {
            id: format!("t{}", n + 1),
            source,
            anchor: a,
            duration: t.duration.clamp(1.0, 8.0),
            text: t.text.trim().to_string(),
            kind: if t.kind.is_empty() { "title".into() } else { t.kind.clone() },
            enabled: true,
        });
    }
    let mut chapters = vec![];
    for c in &plan.chapters {
        if let Some((source, a)) = anchor(&c.at, 0.0, &mut warnings, "Chapter") {
            chapters.push(Chapter { source, anchor: a, title: c.title.trim().to_string() });
        }
    }
    let (mut sfx, mut effects) = (vec![], vec![]);
    for (n, f) in plan.fx.iter().enumerate() {
        let Some((source, a)) = anchor(&f.at, f.offset, &mut warnings, "Effect") else { continue };
        let sound = f.sound.trim().to_lowercase();
        if !sound.is_empty() && sound != "none" && SOUNDS.contains(&sound.as_str()) {
            sfx.push(SfxItem { id: format!("s{}", n + 1), source: source.clone(), anchor: a, sound, gain_db: 0.0, enabled: true });
        }
        let dur = f.duration.clamp(0.6, 4.0);
        if f.zoom == "punch" {
            effects.push(EffectItem { id: format!("z{}", n + 1), source: source.clone(), anchor: a, duration: dur, zoom: 1.3, enabled: true });
        }
        if !f.caption.trim().is_empty() {
            titles.push(TitleItem {
                id: format!("m{}", n + 1),
                source,
                anchor: a,
                duration: dur.max(1.2),
                text: f.caption.trim().to_string(),
                kind: "meme".into(),
                enabled: true,
            });
        }
    }
    let mut music = vec![];
    for (n, m) in plan.music.iter().enumerate() {
        let (Some(&i), Some(&j)) = (by_id.get(m.from.trim()), by_id.get(m.to.trim())) else {
            warnings.push(format!("music {} {}–{} has unknown ids", m.track, m.from, m.to));
            continue;
        };
        let (a, b) = (&utts[i], &utts[j]);
        music.push(MusicCue {
            id: format!("mu{}", n + 1),
            track: m.track.trim().to_string(),
            source_from: a.source.clone(),
            anchor_from: a.start,
            source_to: b.source.clone(),
            anchor_to: b.end,
            gain_db: 0.0,
            enabled: true,
            ..Default::default()
        });
    }

    Edit {
        title: plan.title.clone(),
        summary: plan.summary.clone(),
        notes: plan.notes.clone(),
        segments,
        clips,
        broll,
        titles,
        chapters,
        sfx,
        effects,
        music,
        youtube: plan.youtube.clone(),
        warnings,
        ..Default::default()
    }
}

/// Re-expresses an edit as a plan (utterance ids) so the AI can revise it,
/// including any manual changes made in the app.
pub fn edit_to_plan(edit: &Edit, utts: &[Utterance]) -> Plan {
    let mut segments: Vec<PlanSegment> = vec![];
    let mut last_seg: Option<usize> = None;
    for c in edit.clips.iter().filter(|c| c.enabled) {
        let ids: Vec<String> = utts
            .iter()
            .filter(|u| u.source == c.source)
            .filter(|u| {
                let overlap = u.end.min(c.end) - u.start.max(c.start);
                overlap > 0.5 * (u.end - u.start).max(0.01)
            })
            .map(|u| u.id.clone())
            .collect();
        if ids.is_empty() {
            continue;
        }
        if last_seg == Some(c.segment) {
            segments.last_mut().unwrap().ids.extend(ids);
        } else {
            let s = edit.segments.get(c.segment).cloned().unwrap_or_default();
            segments.push(PlanSegment { ids, label: s.label, reason: s.reason, montage: s.montage });
            last_seg = Some(c.segment);
        }
    }
    let locate = |source: &str, t: f64| -> Option<(String, f64)> {
        let u = utts
            .iter()
            .filter(|u| u.source == source && u.start <= t + 0.01)
            .last()
            .or_else(|| utts.iter().find(|u| u.source == source))?;
        Some((u.id.clone(), (t - u.start).max(0.0)))
    };
    let broll = edit
        .broll
        .iter()
        .filter(|b| b.enabled)
        .filter_map(|b| {
            let (at, offset) = locate(&b.source, b.anchor)?;
            Some(PlanBroll {
                at,
                offset: (offset * 100.0).round() / 100.0,
                duration: b.duration,
                query: b.query.clone(),
                library: b.library.clone(),
                photos: b.photos.clone(),
                reason: b.reason.clone(),
            })
        })
        .collect();
    let titles = edit
        .titles
        .iter()
        .filter(|t| t.enabled && t.kind != "meme")
        .filter_map(|t| {
            let (at, offset) = locate(&t.source, t.anchor)?;
            Some(PlanTitle { at, offset: (offset * 100.0).round() / 100.0, duration: t.duration, text: t.text.clone(), kind: t.kind.clone() })
        })
        .collect();
    let chapters = edit
        .chapters
        .iter()
        .filter_map(|c| Some(PlanChapter { at: locate(&c.source, c.anchor)?.0, title: c.title.clone() }))
        .collect();
    // Meme moments: sound, zoom and caption that share a moment become one fx item.
    let mut fx: Vec<PlanFx> = vec![];
    let mut push_fx = |source: &str, t: f64, f: &dyn Fn(&mut PlanFx)| {
        let Some((at, offset)) = locate(source, t) else { return };
        let offset = (offset * 100.0).round() / 100.0;
        let item = match fx.iter_mut().find(|x| x.at == at && (x.offset - offset).abs() < 0.3) {
            Some(x) => x,
            None => {
                fx.push(PlanFx { at, offset, duration: 1.5, sound: "none".into(), zoom: "none".into(), caption: String::new() });
                fx.last_mut().unwrap()
            }
        };
        f(item);
    };
    for s in edit.sfx.iter().filter(|s| s.enabled) {
        push_fx(&s.source, s.anchor, &|x| x.sound = s.sound.clone());
    }
    for z in edit.effects.iter().filter(|z| z.enabled) {
        push_fx(&z.source, z.anchor, &|x| {
            x.zoom = "punch".into();
            x.duration = z.duration;
        });
    }
    for t in edit.titles.iter().filter(|t| t.enabled && t.kind == "meme") {
        push_fx(&t.source, t.anchor, &|x| x.caption = t.text.clone());
    }
    let id_at = |source: &str, t: f64, end: bool| -> Option<String> {
        utts.iter()
            .filter(|u| u.source == source)
            .find(|u| if end { (u.end - t).abs() < 0.05 } else { (u.start - t).abs() < 0.05 })
            .map(|u| u.id.clone())
    };
    let music = edit
        .music
        .iter()
        .filter(|m| m.enabled)
        .filter_map(|m| Some(PlanMusic { from: id_at(&m.source_from, m.anchor_from, false)?, to: id_at(&m.source_to, m.anchor_to, true)?, track: m.track.clone() }))
        .collect();
    Plan {
        title: edit.title.clone(),
        summary: edit.summary.clone(),
        segments,
        broll,
        titles,
        chapters,
        fx,
        music,
        youtube: edit.youtube.clone(),
        notes: edit.notes.clone(),
    }
}

// ------------------------------------------------------------------ timeline

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TlClip {
    pub clip_id: String,
    pub source: String,
    pub segment: usize,
    /// Source in/out (seconds, frame aligned).
    pub src_in: f64,
    pub src_out: f64,
    /// Timeline position (seconds, frame aligned).
    pub start: f64,
    pub end: f64,
    pub frames_in: i64,
    pub frames_len: i64,
    pub frames_start: i64,
    pub zoom: f64,
    pub gain_db: f64,
}

/// A sound on the timeline that isn't the clips' own audio: music, the ending song, effects.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TlAudio {
    pub id: String,
    /// music | song | sfx
    pub kind: String,
    pub name: String,
    pub path: String,
    pub start: f64,
    pub end: f64,
    /// Where in the file playback starts.
    pub src_in: f64,
    /// Length of the file (music loops when the cue is longer).
    pub file_duration: f64,
    pub fade_in: f64,
    pub fade_out: f64,
    pub gain_db: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TlBroll {
    pub id: String,
    pub start: f64,
    pub end: f64,
    pub query: String,
    pub asset: Option<Asset>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TlTitle {
    pub id: String,
    pub start: f64,
    pub end: f64,
    pub text: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TlMarker {
    pub start: f64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Caption {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    pub duration: f64,
    pub fps_num: u32,
    pub fps_den: u32,
    pub width: u32,
    pub height: u32,
    pub clips: Vec<TlClip>,
    pub broll: Vec<TlBroll>,
    pub titles: Vec<TlTitle>,
    pub chapters: Vec<TlMarker>,
    pub captions: Vec<Caption>,
    pub audio: Vec<TlAudio>,
    pub warnings: Vec<String>,
    /// Total source duration, for "removed X%" stats.
    pub source_duration: f64,
}

impl Timeline {
    pub fn fps(&self) -> f64 {
        self.fps_num as f64 / self.fps_den.max(1) as f64
    }
    /// Maps a source time to the timeline, if that moment is kept.
    pub fn map(&self, source: &str, t: f64) -> Option<f64> {
        self.clips
            .iter()
            .find(|c| c.source == source && t >= c.src_in - 1e-6 && t < c.src_out)
            .map(|c| c.start + (t - c.src_in))
    }
}

pub struct SourceRef<'a> {
    pub id: &'a str,
    pub info: &'a MediaInfo,
    pub words: &'a [Word],
}

pub fn timeline(edit: &Edit, sources: &[SourceRef]) -> Timeline {
    let first_video = sources.iter().find(|s| s.info.has_video).or(sources.first());
    let (fps_num, fps_den) = first_video.map(|s| standard_rate(s.info.fps())).unwrap_or((30, 1));
    let fps = fps_num as f64 / fps_den as f64;
    let (width, height) = first_video
        .filter(|s| s.info.width > 0)
        .map(|s| (s.info.width, s.info.height))
        .unwrap_or((1920, 1080));
    let mut tl = Timeline {
        fps_num,
        fps_den,
        width,
        height,
        source_duration: sources.iter().map(|s| s.info.duration).sum(),
        ..Default::default()
    };
    let to_f = |t: f64| (t * fps).round() as i64;
    let to_s = |f: i64| f as f64 / fps;

    let mut cursor: i64 = 0;
    for c in edit.clips.iter().filter(|c| c.enabled) {
        let fin = to_f(c.start);
        let fout = to_f(c.end);
        let len = fout - fin;
        if len < 2 {
            continue;
        }
        tl.clips.push(TlClip {
            clip_id: c.id.clone(),
            source: c.source.clone(),
            segment: c.segment,
            src_in: to_s(fin),
            src_out: to_s(fout),
            start: to_s(cursor),
            end: to_s(cursor + len),
            frames_in: fin,
            frames_len: len,
            frames_start: cursor,
            zoom: if c.zoom > 1.0 { c.zoom } else { 1.0 },
            gain_db: c.gain_db,
        });
        cursor += len;
    }
    tl.duration = to_s(cursor);

    let clips = tl.clips.clone();
    let place = |source: &str, t: f64| -> Option<f64> {
        clips
            .iter()
            .find(|c| c.source == source && t >= c.src_in - 1e-6 && t < c.src_out)
            .map(|c| c.start + (t - c.src_in))
            .or_else(|| {
                // Anchor fell in a removed part: use the next kept moment within 3 s.
                clips.iter().filter(|c| c.source == source && c.src_in > t && c.src_in - t < 3.0).map(|c| c.start).next()
            })
    };

    let mut broll: Vec<TlBroll> = vec![];
    let mut warnings = vec![];
    for b in edit.broll.iter().filter(|b| b.enabled) {
        match place(&b.source, b.anchor) {
            Some(s) => {
                let s = to_s(to_f(s));
                let e = to_s(to_f((s + b.duration).min(tl.duration)));
                broll.push(TlBroll { id: b.id.clone(), start: s, end: e, query: b.query.clone(), asset: b.asset.clone() });
            }
            None => warnings.push(format!("B-roll \"{}\" sits in a removed part and was skipped", b.query)),
        }
    }
    broll.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
    let mut last_end = 0.0;
    for b in broll.iter_mut() {
        if b.start < last_end {
            b.start = last_end;
        }
        if b.end > last_end {
            last_end = b.end;
        }
    }
    tl.broll = broll.into_iter().filter(|b| b.end - b.start >= 0.75).collect();

    for t in edit.titles.iter().filter(|t| t.enabled) {
        if let Some(s) = place(&t.source, t.anchor) {
            let s = to_s(to_f(s));
            tl.titles.push(TlTitle {
                id: t.id.clone(),
                start: s,
                end: to_s(to_f((s + t.duration).min(tl.duration))),
                text: t.text.clone(),
                kind: t.kind.clone(),
            });
        }
    }
    tl.titles.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());

    let mut chapters: Vec<TlMarker> = edit
        .chapters
        .iter()
        .filter_map(|c| place(&c.source, c.anchor).map(|s| TlMarker { start: to_s(to_f(s)), title: c.title.clone() }))
        .collect();
    chapters.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
    tl.chapters = youtube_chapters(chapters, tl.duration);

    // Punch-ins: split the clip under each effect so the zoomed part is its own clip.
    let fr_fps = fps;
    for z in edit.effects.iter().filter(|z| z.enabled && z.zoom > 1.0) {
        let Some(t) = place(&z.source, z.anchor) else { continue };
        let (a, b) = (to_f(t), to_f((t + z.duration).min(tl.duration)));
        let mut out: Vec<TlClip> = Vec::with_capacity(tl.clips.len() + 2);
        for c in tl.clips.drain(..) {
            let (cs, ce) = (c.frames_start, c.frames_start + c.frames_len);
            if b <= cs || a >= ce || b - a < 2 {
                out.push(c);
                continue;
            }
            let cut = |c: &TlClip, from: i64, to: i64, zoom: f64| {
                let mut n = c.clone();
                n.frames_in = c.frames_in + (from - cs);
                n.frames_len = to - from;
                n.frames_start = from;
                n.src_in = n.frames_in as f64 / fr_fps;
                n.src_out = (n.frames_in + n.frames_len) as f64 / fr_fps;
                n.start = from as f64 / fr_fps;
                n.end = to as f64 / fr_fps;
                n.zoom = zoom;
                n
            };
            let (za, zb) = (a.max(cs), b.min(ce));
            if za > cs {
                out.push(cut(&c, cs, za, c.zoom));
            }
            out.push(cut(&c, za, zb, z.zoom));
            if zb < ce {
                out.push(cut(&c, zb, ce, c.zoom));
            }
        }
        tl.clips = out;
    }

    let mut audio: Vec<TlAudio> = vec![];
    for m in edit.music.iter().filter(|m| m.enabled && !m.path.is_empty()) {
        let (Some(a), Some(b)) = (place(&m.source_from, m.anchor_from), place(&m.source_to, (m.anchor_to - 0.05).max(m.anchor_to - 0.05))) else {
            warnings.push(format!("music {} starts or ends in a removed part and was skipped", m.name));
            continue;
        };
        if b - a < 2.0 {
            continue;
        }
        audio.push(TlAudio {
            id: m.id.clone(),
            kind: "music".into(),
            name: m.name.clone(),
            path: m.path.clone(),
            start: to_s(to_f(a)),
            end: to_s(to_f(b + 0.05)),
            src_in: 0.0,
            file_duration: m.track_duration,
            fade_in: 1.5,
            fade_out: 2.0,
            gain_db: m.gain_db,
        });
    }
    if let Some(en) = edit.ending.as_ref().filter(|e| e.duration > 1.0 && !e.song.is_empty()) {
        let start = (tl.duration - en.duration).max(0.0);
        // Earlier music makes way for the song.
        for m in audio.iter_mut() {
            if m.end > start {
                m.end = start.max(m.start);
            }
        }
        audio.retain(|m| m.end - m.start >= 1.0);
        audio.push(TlAudio {
            id: "song".into(),
            kind: "song".into(),
            name: en.name.clone(),
            path: en.song.clone(),
            start: to_s(to_f(start)),
            end: tl.duration,
            src_in: (en.duration - (tl.duration - start)).max(0.0),
            file_duration: en.duration,
            fade_in: 4.0,
            fade_out: 1.0,
            gain_db: en.gain_db,
        });
    }
    for s in edit.sfx.iter().filter(|s| s.enabled) {
        let Some(t) = place(&s.source, s.anchor) else { continue };
        let path = crate::fx::sound_path(&s.sound);
        let len = crate::fx::sound_length(&s.sound);
        audio.push(TlAudio {
            id: s.id.clone(),
            kind: "sfx".into(),
            name: s.sound.clone(),
            path: path.to_string_lossy().to_string(),
            start: to_s(to_f(t)),
            end: to_s(to_f((t + len).min(tl.duration))),
            src_in: 0.0,
            file_duration: len,
            fade_in: 0.0,
            fade_out: 0.0,
            gain_db: s.gain_db,
        });
    }
    audio.retain(|a| a.end > a.start);
    tl.audio = audio;

    tl.captions = captions(&tl, sources);
    tl.warnings = warnings;
    tl
}

/// YouTube rules: first chapter at 0:00, each at least 10 s long.
fn youtube_chapters(chapters: Vec<TlMarker>, duration: f64) -> Vec<TlMarker> {
    const MIN: f64 = 10.0;
    let mut out: Vec<TlMarker> = vec![];
    for c in chapters {
        let n = out.len();
        match out.last_mut() {
            // A too-short first chapter (e.g. a hook) gives way to the next one at 0:00.
            Some(last) if n == 1 && c.start - last.start < MIN => {
                last.title = c.title;
            }
            Some(last) if c.start - last.start < MIN => {}
            _ => out.push(c),
        }
        if let Some(first) = out.first_mut() {
            first.start = 0.0;
        }
    }
    if let Some(last) = out.last() {
        if duration - last.start < MIN && out.len() > 1 {
            out.pop();
        }
    }
    out
}

fn captions(tl: &Timeline, sources: &[SourceRef]) -> Vec<Caption> {
    const MAX_CHARS: usize = 38;
    const MAX_DUR: f64 = 3.2;
    let mut words: Vec<(f64, f64, String)> = vec![];
    for c in &tl.clips {
        let Some(src) = sources.iter().find(|s| s.id == c.source) else { continue };
        for w in src.words {
            let mid = (w.start + w.end) / 2.0;
            if mid >= c.src_in && mid < c.src_out {
                let s = c.start + (w.start.max(c.src_in) - c.src_in);
                let e = c.start + (w.end.min(c.src_out) - c.src_in);
                words.push((s, e.max(s + 0.05), w.text.clone()));
            }
        }
    }
    let mut out: Vec<Caption> = vec![];
    let mut cur: Option<Caption> = None;
    for (s, e, text) in words {
        if let Some(c) = cur.as_mut() {
            let len = c.text.chars().count() + 1 + text.chars().count();
            // Let a sentence's last word overflow a little rather than sit alone on screen.
            let ends = text.ends_with('.') || text.ends_with('?') || text.ends_with('!');
            let too_long = len > MAX_CHARS && !(ends && len <= MAX_CHARS + 12);
            let too_slow = e - c.start > MAX_DUR;
            let gap = s - c.end > 0.6;
            let sentence = c.text.ends_with('.') || c.text.ends_with('?') || c.text.ends_with('!');
            if too_long || too_slow || gap || sentence {
                out.push(cur.take().unwrap());
            }
        }
        match cur.as_mut() {
            Some(c) => {
                c.text.push(' ');
                c.text.push_str(&text);
                c.end = e;
            }
            None => cur = Some(Caption { start: s, end: e, text }),
        }
    }
    if let Some(c) = cur {
        out.push(c);
    }
    // Hold each caption until the next one (max +0.5 s) so they don't flicker.
    for i in 0..out.len() {
        let next = out.get(i + 1).map(|c| c.start).unwrap_or(tl.duration);
        out[i].end = (out[i].end + 0.5).min(next).max(out[i].start + 0.3);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(id: &str, s: f64, e: f64) -> Utterance {
        Utterance {
            id: id.into(),
            source: "A1".into(),
            start: s,
            end: e,
            text: id.into(),
            word_start: 0,
            word_end: 0,
            kind: "speech".into(),
        }
    }

    fn utts() -> Vec<Utterance> {
        vec![u("U1", 1.0, 3.0), u("U2", 3.3, 5.0), u("U3", 7.0, 9.0), u("U4", 12.0, 14.0)]
    }

    #[test]
    fn jump_cuts_alternate_punch_ins_and_shots_reset() {
        let mut shot = u("S1", 20.0, 24.0);
        shot.kind = "shot".into();
        let all = vec![u("U1", 1.0, 3.0), u("U2", 5.0, 7.0), u("U3", 9.0, 11.0), shot.clone(), u("U4", 30.0, 32.0)];
        let clip = |id: &str, s: f64, e: f64| Clip { id: id.into(), source: "A1".into(), start: s, end: e, enabled: true, ..Default::default() };
        let mut e = Edit {
            clips: vec![clip("c1", 0.9, 3.1), clip("c2", 4.9, 7.1), clip("c3", 8.9, 11.1), clip("c4", 20.0, 24.0), clip("c5", 29.9, 32.1)],
            ..Default::default()
        };
        apply_punch_ins(&mut e, &all, 1.12);
        let z: Vec<f64> = e.clips.iter().map(|c| c.zoom).collect();
        assert_eq!(z, vec![1.0, 1.12, 1.0, 1.0, 1.0], "{z:?}");
        let info = MediaInfo { duration: 40.0, fps_num: 30, fps_den: 1, has_video: true, ..Default::default() };
        let tl = timeline(&e, &[SourceRef { id: "A1", info: &info, words: &[] }]);
        assert_eq!(tl.clips[1].zoom, 1.12);
    }

    #[test]
    fn effects_split_clips_and_audio_is_placed() {
        let clip = |id: &str, s: f64, e: f64| Clip { id: id.into(), source: "A1".into(), start: s, end: e, enabled: true, ..Default::default() };
        let e = Edit {
            clips: vec![clip("c1", 0.0, 10.0), clip("c2", 20.0, 30.0)],
            effects: vec![EffectItem { id: "z1".into(), source: "A1".into(), anchor: 4.0, duration: 2.0, zoom: 1.3, enabled: true }],
            sfx: vec![SfxItem { id: "s1".into(), source: "A1".into(), anchor: 22.0, sound: "boom".into(), gain_db: 0.0, enabled: true }],
            ending: Some(Ending { song: "song.mp3".into(), name: "song".into(), duration: 8.0, gain_db: 0.0 }),
            ..Default::default()
        };
        let info = MediaInfo { duration: 40.0, fps_num: 30, fps_den: 1, has_video: true, ..Default::default() };
        let tl = timeline(&e, &[SourceRef { id: "A1", info: &info, words: &[] }]);
        // c1 → [0,4) [4,6) zoomed [6,10), then c2.
        assert_eq!(tl.clips.len(), 4, "{:?}", tl.clips);
        assert_eq!(tl.clips[1].zoom, 1.3);
        assert!((tl.clips[1].start - 4.0).abs() < 0.04 && (tl.clips[1].end - 6.0).abs() < 0.04);
        assert!((tl.clips[2].src_in - 6.0).abs() < 0.04);
        let sfx = tl.audio.iter().find(|a| a.kind == "sfx").unwrap();
        assert!((sfx.start - 12.0).abs() < 0.04, "{sfx:?}");
        let song = tl.audio.iter().find(|a| a.kind == "song").unwrap();
        assert!((song.end - tl.duration).abs() < 1e-6 && (song.start - (tl.duration - 8.0)).abs() < 0.04, "{song:?}");
    }

    #[test]
    fn contiguous_utterances_merge_and_gaps_are_cut() {
        let plan = Plan {
            segments: vec![PlanSegment { ids: vec!["U1".into(), "U2".into(), "U3".into()], label: "Intro".into(), ..Default::default() }],
            ..Default::default()
        };
        let d = HashMap::from([("A1".to_string(), 20.0)]);
        let e = resolve_plan(&plan, &utts(), &d, &HashSet::new(), CutParams::default());
        assert_eq!(e.clips.len(), 2, "{:?}", e.clips);
        assert!((e.clips[0].start - 0.9).abs() < 1e-9);
        assert!((e.clips[0].end - 5.18).abs() < 1e-9);
        assert!((e.clips[1].start - 6.9).abs() < 1e-9);
    }

    #[test]
    fn unknown_and_duplicate_ids_warn() {
        let plan = Plan {
            segments: vec![PlanSegment { ids: vec!["U9".into(), "U4".into(), "U4".into()], ..Default::default() }],
            broll: vec![PlanBroll { at: "U4".into(), offset: 0.5, duration: 30.0, query: "teeth".into(), library: Some("L1".into()), ..Default::default() }],
            ..Default::default()
        };
        let d = HashMap::from([("A1".to_string(), 20.0)]);
        let e = resolve_plan(&plan, &utts(), &d, &HashSet::new(), CutParams::default());
        assert_eq!(e.clips.len(), 1);
        assert_eq!(e.warnings.len(), 3);
        assert_eq!(e.broll[0].duration, 12.0);
        assert_eq!(e.broll[0].library, None);
    }

    #[test]
    fn timeline_maps_anchors_and_round_trips_to_plan() {
        let plan = Plan {
            segments: vec![
                PlanSegment { ids: vec!["U3".into()], label: "Hook".into(), ..Default::default() },
                PlanSegment { ids: vec!["U1".into(), "U2".into()], label: "Body".into(), ..Default::default() },
            ],
            broll: vec![PlanBroll { at: "U1".into(), offset: 0.5, duration: 3.0, query: "x".into(), ..Default::default() }],
            chapters: vec![PlanChapter { at: "U3".into(), title: "Start".into() }],
            ..Default::default()
        };
        let d = HashMap::from([("A1".to_string(), 20.0)]);
        let e = resolve_plan(&plan, &utts(), &d, &HashSet::new(), CutParams::default());
        let info = MediaInfo { duration: 20.0, has_video: true, width: 1280, height: 720, fps_num: 30, fps_den: 1, ..Default::default() };
        let words = vec![];
        let tl = timeline(&e, &[SourceRef { id: "A1", info: &info, words: &words }]);
        assert_eq!(tl.clips.len(), 2);
        assert_eq!(tl.clips[0].frames_start, 0);
        // Hook clip is 6.9..9.18 → 2.28 s; B-roll anchored at U1+0.5 = 1.5 s source.
        let b = &tl.broll[0];
        assert!((b.start - (tl.clips[1].start + 0.6)).abs() < 0.05, "{b:?} {:?}", tl.clips);
        let ch = youtube_chapters(
            vec![
                TlMarker { start: 0.0, title: "Hook".into() },
                TlMarker { start: 1.0, title: "Why".into() },
                TlMarker { start: 30.0, title: "How".into() },
                TlMarker { start: 35.0, title: "Too close".into() },
                TlMarker { start: 95.0, title: "End".into() },
            ],
            100.0,
        );
        assert_eq!(ch.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), vec!["Why", "How"]);
        assert_eq!(ch[0].start, 0.0);
        let back = edit_to_plan(&e, &utts());
        assert_eq!(back.segments.len(), 2);
        assert_eq!(back.segments[0].ids, vec!["U3"]);
        assert_eq!(back.segments[1].ids, vec!["U1", "U2"]);
        assert_eq!(back.broll[0].at, "U1");
    }
}

#[cfg(test)]
mod schema_tests {
    /// OpenAI strict structured outputs (used by `codex exec --output-schema`): every
    /// object must list all its properties as required and forbid extras.
    fn check_strict(v: &serde_json::Value, path: &str) {
        if let Some(props) = v.get("properties").and_then(|p| p.as_object()) {
            assert_eq!(v["additionalProperties"], serde_json::json!(false), "{path}: additionalProperties must be false");
            let req: Vec<&str> = v["required"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
            for k in props.keys() {
                assert!(req.contains(&k.as_str()), "{path}.{k} must be required");
            }
            for (k, p) in props {
                check_strict(p, &format!("{path}.{k}"));
            }
        }
        if let Some(items) = v.get("items") {
            check_strict(items, &format!("{path}[]"));
        }
    }

    #[test]
    fn schemas_are_strict_mode_compatible() {
        check_strict(&super::plan_schema(), "plan");
        check_strict(&crate::style::style_summary_schema(), "style");
        check_strict(&crate::prompts::library_schema(), "library");
        check_strict(&crate::prompts::visual_schema(), "visual");
    }
}


/// Instagram/YouTube-style punch-ins: on a jump cut (two consecutive spoken
/// clips from the same take), alternate between the normal frame and a slight
/// zoom so the cut reads as intentional.
pub fn apply_punch_ins(edit: &mut Edit, utts: &[Utterance], amount: f64) {
    let is_shot = |c: &Clip| utts.iter().any(|u| u.kind == "shot" && u.source == c.source && c.start < u.end && c.end > u.start && (u.end - u.start) * 0.5 < (c.end.min(u.end) - c.start.max(u.start)));
    let mut zoomed = false;
    let mut prev: Option<(String, f64)> = None;
    for c in edit.clips.iter_mut() {
        c.zoom = 1.0;
        if !c.enabled {
            continue;
        }
        let shot = is_shot(c);
        let jump = !shot && matches!(&prev, Some((src, end)) if *src == c.source && c.start >= *end - 0.05 && c.start - *end < 20.0);
        if jump {
            zoomed = !zoomed;
            if zoomed {
                c.zoom = amount;
            }
        } else {
            zoomed = false;
        }
        prev = if shot { None } else { Some((c.source.clone(), c.end)) };
    }
}
