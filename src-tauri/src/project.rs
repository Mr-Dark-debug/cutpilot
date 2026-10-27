//! Projects on disk: `<projects_dir>/<slug>-<id>/project.json` plus work/, edits/,
//! broll/ and exports/ folders. Source media is referenced in place, never copied.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};

use crate::media::MediaInfo;
use crate::style::RefAnalysis;
use crate::transcribe::Utterance;
use crate::{settings, util};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Source {
    pub id: String,
    pub path: String,
    pub name: String,
    pub info: Option<MediaInfo>,
    /// Playback proxy (only when the original can't play in the app).
    pub proxy: Option<String>,
    pub thumb: Option<String>,
    pub analyzed: bool,
    pub language: String,
    /// "" (main footage), "outro" (the closing song) or "endcard".
    pub role: String,
    /// Fields from newer versions, kept as-is so an older CutPilot can't drop them.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Source {
    pub fn is_outro(&self) -> bool {
        self.role == "outro"
    }
}

/// A still photo from the shoot, usable as B-roll (id "P1", "P2", …).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Photo {
    pub id: String,
    pub path: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub thumb: Option<String>,
    pub description: String,
}

/// What the AI saw in a clip (from its contact sheets).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Moment {
    pub start: f64,
    pub end: f64,
    pub description: String,
    pub kind: String,
    pub quality: String,
    pub highlight: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VisualNotes {
    pub summary: String,
    pub moments: Vec<Moment>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Reference {
    pub id: String,
    /// File path or URL as given by the user.
    pub input: String,
    pub name: String,
    pub analysis: Option<RefAnalysis>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct EngineChoice {
    pub provider: String,
    pub model: String,
    pub effort: String,
}

impl Default for EngineChoice {
    fn default() -> Self {
        let s = settings::get().engine;
        if s.provider == "codex" {
            Self { provider: "codex".into(), model: s.codex_model, effort: s.codex_effort }
        } else {
            Self { provider: "claude".into(), model: s.claude_model, effort: s.claude_effort }
        }
    }
}

impl EngineChoice {
    pub fn label(&self) -> String {
        let name = if self.provider == "codex" { "Codex" } else { "Claude" };
        if self.model.is_empty() {
            name.into()
        } else {
            format!("{name} · {}", self.model)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Status {
    /// new | queued | running | ready | error | cancelled
    pub state: String,
    pub stage: String,
    pub progress: f64,
    pub message: String,
    pub job_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EditMeta {
    pub version: u32,
    pub created: String,
    /// ai | revision | manual
    pub kind: String,
    pub note: String,
    pub engine: String,
    pub duration: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportItem {
    pub kind: String,
    pub path: String,
    pub created: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatMessage {
    /// user | assistant
    pub role: String,
    pub text: String,
    pub created: String,
    pub version: Option<u32>,
    /// What the AI did while answering (thinking, actions), shown collapsed in the chat.
    pub steps: Vec<String>,
    pub seconds: f64,
    pub engine: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub created: String,
    pub updated: String,
    #[serde(skip_deserializing)]
    pub dir: String,
    pub sources: Vec<Source>,
    pub references: Vec<Reference>,
    pub brief: String,
    pub style_id: String,
    pub engine: EngineChoice,
    pub music: Option<String>,
    /// "16:9" or "9:16"
    pub aspect: String,
    pub status: Status,
    pub current_edit: Option<u32>,
    pub edits: Vec<EditMeta>,
    pub exports: Vec<ExportItem>,
    pub chat: Vec<ChatMessage>,
    pub batch_id: Option<String>,
    pub photos: Vec<Photo>,
    /// Background music the AI can place (M1, M2, …).
    pub music_tracks: Vec<Track>,
    /// Fields from newer versions, kept as-is so an older CutPilot can't drop them.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// A music track the AI can use under parts of the video.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Track {
    pub id: String,
    pub path: String,
    pub name: String,
    /// Mood / instruments, used by the AI to pick the right track.
    pub description: String,
    pub duration: f64,
}

impl Project {
    pub fn dir(&self) -> PathBuf {
        PathBuf::from(&self.dir)
    }
    pub fn work_dir(&self, source_id: &str) -> PathBuf {
        self.dir().join("work").join(source_id)
    }
    pub fn ref_dir(&self, ref_id: &str) -> PathBuf {
        self.dir().join("refs").join(ref_id)
    }
    pub fn edits_dir(&self) -> PathBuf {
        self.dir().join("edits")
    }
    pub fn exports_dir(&self) -> PathBuf {
        self.dir().join("exports")
    }
    pub fn broll_dir(&self) -> PathBuf {
        self.dir().join("broll")
    }
    pub fn source(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }
    pub fn next_source_id(&self) -> String {
        let n = self.sources.iter().filter_map(|s| s.id.trim_start_matches('A').parse::<u32>().ok()).max().unwrap_or(0);
        format!("A{}", n + 1)
    }
    pub fn next_photo_id(&self) -> String {
        let n = self.photos.iter().filter_map(|s| s.id.trim_start_matches('P').parse::<u32>().ok()).max().unwrap_or(0);
        format!("P{}", n + 1)
    }
    pub fn outro(&self) -> Option<&Source> {
        self.sources.iter().find(|s| s.is_outro())
    }
    pub fn main_sources(&self) -> impl Iterator<Item = &Source> {
        // Outro song and end card are added by CutPilot, not footage to edit.
        self.sources.iter().filter(|s| s.role.is_empty())
    }
    pub fn next_ref_id(&self) -> String {
        let n = self.references.iter().filter_map(|s| s.id.trim_start_matches('R').parse::<u32>().ok()).max().unwrap_or(0);
        format!("R{}", n + 1)
    }
    pub fn next_edit_version(&self) -> u32 {
        self.edits.iter().map(|e| e.version).max().unwrap_or(0) + 1
    }
}

fn locks() -> &'static Mutex<HashMap<String, Arc<Mutex<()>>>> {
    static L: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_for(id: &str) -> Arc<Mutex<()>> {
    locks().lock().unwrap().entry(id.to_string()).or_default().clone()
}

/// Map of project id → directory, rebuilt on each listing.
fn index() -> &'static Mutex<HashMap<String, PathBuf>> {
    static I: OnceLock<Mutex<HashMap<String, PathBuf>>> = OnceLock::new();
    I.get_or_init(|| Mutex::new(HashMap::new()))
}

fn load_from(dir: &Path) -> Result<Project> {
    let mut p: Project = util::read_json(&dir.join("project.json"))?;
    p.dir = dir.to_string_lossy().to_string();
    Ok(p)
}

pub fn list() -> Vec<Project> {
    let root = settings::projects_dir();
    let mut out = vec![];
    let mut idx = HashMap::new();
    if let Ok(rd) = std::fs::read_dir(&root) {
        for entry in rd.flatten() {
            let dir = entry.path();
            if dir.join("project.json").exists() {
                if let Ok(p) = load_from(&dir) {
                    idx.insert(p.id.clone(), dir.clone());
                    out.push(p);
                }
            }
        }
    }
    *index().lock().unwrap() = idx;
    out.sort_by(|a, b| b.updated.cmp(&a.updated));
    out
}

fn dir_of(id: &str) -> Result<PathBuf> {
    if let Some(d) = index().lock().unwrap().get(id).cloned() {
        if d.join("project.json").exists() {
            return Ok(d);
        }
    }
    list();
    index().lock().unwrap().get(id).cloned().ok_or_else(|| anyhow!("project {id} not found"))
}

pub fn get(id: &str) -> Result<Project> {
    let dir = dir_of(id)?;
    let lock = lock_for(id);
    let _g = lock.lock().unwrap();
    load_from(&dir)
}

/// Read-modify-write under the project's lock.
pub fn update<F: FnOnce(&mut Project) -> Result<()>>(id: &str, f: F) -> Result<Project> {
    let dir = dir_of(id)?;
    let lock = lock_for(id);
    let _g = lock.lock().unwrap();
    let mut p = load_from(&dir)?;
    f(&mut p)?;
    p.updated = util::now_iso();
    util::write_json(&dir.join("project.json"), &p)?;
    Ok(p)
}

pub struct NewProject {
    pub name: String,
    pub sources: Vec<String>,
    pub references: Vec<String>,
    pub brief: String,
    pub style_id: String,
    pub engine: Option<EngineChoice>,
    pub aspect: String,
    pub batch_id: Option<String>,
    pub photos: Vec<String>,
    pub outro: Option<String>,
}

pub fn create(np: NewProject) -> Result<Project> {
    if np.sources.is_empty() {
        bail!("add at least one video");
    }
    for s in &np.sources {
        if !Path::new(s).exists() {
            bail!("file not found: {s}");
        }
    }
    let id = util::new_id();
    let name = if np.name.trim().is_empty() { util::file_stem(&np.sources[0]) } else { np.name.trim().to_string() };
    let root = settings::projects_dir();
    let dir = root.join(format!("{}-{}", util::slugify(&name), &id[..6]));
    std::fs::create_dir_all(&dir)?;
    let mut p = Project {
        id: id.clone(),
        name,
        created: util::now_iso(),
        updated: util::now_iso(),
        dir: dir.to_string_lossy().to_string(),
        brief: np.brief,
        style_id: if np.style_id.is_empty() { settings::get().default_style_id } else { np.style_id },
        engine: np.engine.unwrap_or_default(),
        aspect: if np.aspect.is_empty() { "16:9".into() } else { np.aspect },
        status: Status { state: "new".into(), ..Default::default() },
        batch_id: np.batch_id,
        ..Default::default()
    };
    for path in np.sources {
        let sid = p.next_source_id();
        p.sources.push(Source { id: sid, name: util::file_stem(&path), path, ..Default::default() });
    }
    add_photos_to(&mut p, &np.photos);
    if let Some(o) = np.outro.filter(|o| !o.trim().is_empty()) {
        set_outro_on(&mut p, Some(o));
    }
    for input in np.references {
        add_reference_to(&mut p, &input);
    }
    util::write_json(&dir.join("project.json"), &p)?;
    index().lock().unwrap().insert(id, dir);
    Ok(p)
}

pub fn add_reference_to(p: &mut Project, input: &str) {
    let input = input.trim();
    if input.is_empty() || p.references.iter().any(|r| r.input == input) {
        return;
    }
    let name = if input.starts_with("http") { input.to_string() } else { util::file_stem(input) };
    let id = p.next_ref_id();
    p.references.push(Reference { id, input: input.to_string(), name, ..Default::default() });
}

/// Moves the project folder to the Recycle Bin (source media is untouched).
pub fn delete(id: &str) -> Result<()> {
    let dir = dir_of(id)?;
    trash::delete(&dir).map_err(|e| anyhow!("could not move project to the Recycle Bin: {e}"))?;
    index().lock().unwrap().remove(id);
    Ok(())
}

// ------------------------------------------------------------ analysis files

pub fn read_utterances(p: &Project, source_id: &str) -> Vec<Utterance> {
    util::read_json(&p.work_dir(source_id).join("utterances.json")).unwrap_or_default()
}

pub fn add_photos_to(p: &mut Project, paths: &[String]) {
    for path in paths {
        if !Path::new(path).exists() || p.photos.iter().any(|x| &x.path == path) {
            continue;
        }
        let id = p.next_photo_id();
        p.photos.push(Photo { id, name: util::file_stem(path), path: path.clone(), ..Default::default() });
    }
}

/// Sets (or clears) the clip that every edit ends with.
pub fn set_outro_on(p: &mut Project, path: Option<String>) {
    p.sources.retain(|s| !s.is_outro());
    if let Some(path) = path {
        p.sources.push(Source { id: "OUT".into(), name: util::file_stem(&path), path, role: "outro".into(), ..Default::default() });
    }
}

pub fn read_visual(p: &Project, source_id: &str) -> Option<VisualNotes> {
    util::read_json(&p.work_dir(source_id).join("visual.json")).ok()
}

/// Footage without speech, as selectable shots: whole clips with no talking, and
/// (when `gaps` is on) the longer stretches between spoken parts.
fn shots_for(p: &Project, s: &Source, speech: &[Utterance], gaps: bool) -> Vec<Utterance> {
    let Some(info) = &s.info else { return vec![] };
    if !info.has_video || info.duration <= 0.5 {
        return vec![];
    }
    let real: Vec<&Utterance> = speech.iter().filter(|u| u.kind == "speech").collect();
    if !gaps && !real.is_empty() {
        return vec![];
    }
    let mut free: Vec<(f64, f64)> = vec![];
    let mut cursor = 0.0;
    for u in &real {
        if u.start - 0.25 > cursor {
            free.push((cursor, u.start - 0.25));
        }
        cursor = u.end + 0.25;
    }
    if info.duration > cursor {
        free.push((cursor, info.duration));
    }
    let visual = read_visual(p, &s.id);
    let mut out = vec![];
    for (a, b) in free {
        let len = b - a;
        if len < 2.0 {
            continue;
        }
        let pieces = (len / 6.0).ceil().max(1.0) as usize;
        let step = len / pieces as f64;
        for k in 0..pieces {
            let (st, en) = (a + k as f64 * step, a + (k + 1) as f64 * step);
            let mid = (st + en) / 2.0;
            let text = visual
                .as_ref()
                .and_then(|v| v.moments.iter().find(|m| mid >= m.start && mid <= m.end).or_else(|| v.moments.iter().min_by(|x, y| ((x.start + x.end) / 2.0 - mid).abs().partial_cmp(&((y.start + y.end) / 2.0 - mid).abs()).unwrap())))
                .map(|m| {
                    let mut t = m.description.clone();
                    if m.highlight {
                        t.push_str(" ★");
                    }
                    if m.quality == "poor" {
                        t.push_str(" (shaky/poor)");
                    }
                    t
                })
                .unwrap_or_else(|| "visual footage, no speech".into());
            out.push(Utterance {
                id: String::new(),
                source: s.id.clone(),
                start: st,
                end: en,
                text,
                word_start: 0,
                word_end: 0,
                kind: "shot".into(),
            });
        }
    }
    out
}

/// All utterances (U1…) across the main footage, in source order.
pub fn all_utterances(p: &Project) -> Vec<Utterance> {
    all_units(p, false)
}

/// All utterances (U1…) and, for vlog-type styles, shots (S1…) across the main
/// footage, in source order, renumbered globally.
pub fn all_units(p: &Project, with_shots: bool) -> Vec<Utterance> {
    let mut out = vec![];
    let (mut n, mut k) = (1, 1);
    for s in p.main_sources() {
        let mut speech = read_utterances(p, &s.id);
        let words = display_words(p, &s.id);
        for u in speech.iter_mut().filter(|u| u.kind == "speech" && u.word_end <= words.len() && u.word_start < u.word_end) {
            u.text = words[u.word_start..u.word_end].iter().map(|w| w.text.trim()).collect::<Vec<_>>().join(" ");
        }
        let mut units = speech.clone();
        units.extend(shots_for(p, s, &speech, with_shots));
        units.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
        for mut u in units {
            if u.kind == "shot" {
                u.id = format!("S{k}");
                k += 1;
            } else {
                u.id = format!("U{n}");
                n += 1;
            }
            out.push(u);
        }
    }
    out
}

pub fn read_words(p: &Project, source_id: &str) -> Vec<crate::transcribe::Word> {
    util::read_json(&p.work_dir(source_id).join("words.json")).unwrap_or_default()
}

/// Words as they should be shown: Hindi in Devanagari is written out in
/// English letters (Hinglish) once `words_latin.json` exists.
pub fn display_words(p: &Project, source_id: &str) -> Vec<crate::transcribe::Word> {
    let mut words = read_words(p, source_id);
    let latin: Vec<String> = util::read_json(&p.work_dir(source_id).join("words_latin.json")).unwrap_or_default();
    if latin.len() == words.len() {
        for (w, l) in words.iter_mut().zip(latin) {
            if !l.trim().is_empty() {
                w.text = l;
            }
        }
    }
    words
}

pub fn add_tracks_to(p: &mut Project, tracks: Vec<Track>) {
    for mut t in tracks {
        if p.music_tracks.iter().any(|x| x.path == t.path) {
            continue;
        }
        let n = p.music_tracks.iter().filter_map(|x| x.id.trim_start_matches('M').parse::<u32>().ok()).max().unwrap_or(0);
        t.id = format!("M{}", n + 1);
        if t.name.is_empty() {
            t.name = util::file_stem(&t.path);
        }
        p.music_tracks.push(t);
    }
}
