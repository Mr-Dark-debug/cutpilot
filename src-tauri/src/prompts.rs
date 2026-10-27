//! Prompts for the AI editor.

use std::fmt::Write as _;

use crate::broll::LibraryItem;
use crate::edit::Plan;
use crate::media::Sheet;
use crate::project::{ChatMessage, Photo, Project, VisualNotes};
use crate::style::{RefAnalysis, Style};
use crate::transcribe::Utterance;
use crate::util::{clip_text, fmt_time};

pub struct PlanInput<'a> {
    pub project: &'a Project,
    pub style: &'a Style,
    pub utterances: &'a [Utterance],
    pub library: &'a [LibraryItem],
    /// (source id, sheets) – images the engine can look at.
    pub sheets: &'a [(String, Vec<Sheet>)],
    pub stock_available: bool,
    /// Photos from the shoot (usable as B-roll by id).
    pub photos: &'a [Photo],
    /// What the AI saw in each clip (source id → notes).
    pub visual: &'a [(String, VisualNotes)],
    /// For revisions: the current edit as a plan, and the request.
    pub current: Option<&'a Plan>,
    pub request: Option<&'a str>,
}

const ROLE: &str = "You are a senior video editor for YouTube creators. You edit by making decisions, not by touching pixels: \
you receive a time-coded transcript split into numbered utterances (U1, U2, …) plus shots (S1, S2, …) and return an edit plan as JSON. \
A program turns your plan into a frame-accurate timeline for DaVinci Resolve, so every decision must reference ids exactly as given.";

const RULES: &str = r#"## Storytelling comes first
The viewer only knows what you show them. Every scene must make sense to someone who wasn't there:
- **Set the scene.** When a new place or activity starts, open with an establishing shot (S id) or the line that says where we are / what we're doing, before the jokes about it.
- **Let moments finish.** Never cut a sentence, a story, a joke or an argument in the middle. If you keep an utterance, also keep the utterances that complete its thought. A `↳` before an utterance means it follows the previous one with almost no pause – it's the same sentence; keep or drop those runs together.
- **Setup and payoff stay together:** a question with its answer, a joke with its punchline *and* the reaction/laugh, "let's go to X" with arriving at X.
- **Fewer, fuller scenes beat many fragments.** Don't jump around inside a scene or between unrelated moments; keep the chronological order of the day.
- **Bridge time and place jumps** with a travel/walking/establishing shot or a short title, never a hard jump from one place to another mid-thought.
- Cut what's boring: dead air, repeated takes, logistics nobody cares about, long silences, technical fiddling (unless it's funny).

## How the plan works
- `segments` is the finished video in playback order. Each segment is a scene (e.g. "Hook", "Missing the bus", "The castle climb") with the ids to keep, in the order they should play.
- Anything you don't list is cut. Gaps between kept utterances are tightened automatically, so you never need to deal with silence yourself.
- Keep source order. Reorder only for the hook (one short strong moment at the very start) or when the brief asks for it.
- Never invent ids, never use an id twice, never split an utterance – keep or drop it whole.
- `[non-speech sound …]` utterances are breaths, fillers or noise: drop them unless they are meaningful (e.g. laughter that lands a joke).
- Ids starting with S are **shots**: footage without talking (scenery, action, food, walking, reactions), described from the frames. Use them to establish places, as transitions, and to give talking parts room to breathe. Prefer shots marked ★; avoid ones marked shaky/poor. Never pad with long runs of boring shots.
- Retakes: when the speaker repeats a sentence or restarts, keep only the best complete take and drop the stumbles.
- `montage`: set true only for a fast montage segment (every shot becomes a short flash cut to the music). Set false for normal scenes.
- `broll`: cut-aways over the speaker. `at` = id where it starts, `offset` = seconds into it, `duration` 2–6 s. `query` = a concrete, filmable stock search in English (3–6 words). If a library clip fits, put its id (e.g. "L3") in `library`. For photos, list 2–4 related photo ids in `photos` to show them as a collage (or one id in `library` for a single photo); otherwise `photos` is []. Don't cover the hook or the call to action.
- `titles`: short on-screen text (max 6 words). kind = "title" for scene titles/places, "lower_third" for names, "callout" for key facts, "meme" for a funny reaction caption.
- `fx`: meme moments and sound design. `at`/`offset` = the exact moment, `duration` = how long the zoom/caption lasts (0.8–2 s). `sound` = one sound effect (or "none"), `zoom` = "punch" for a sudden zoom-in on a reaction/punchline (or "none"), `caption` = a short meme caption in lowercase Hinglish/English (max 5 words, or "").
- `music`: background music from the start of `from` to the end of `to`, using a track id (M1…). Only use tracks listed below.
- `chapters`: only if the finished video is longer than ~2 minutes; the first chapter starts at the first kept id. Short titles (2–5 words).
- `youtube`: 3 title options (max 70 characters, curiosity + clarity, no clickbait lies), a description (2 short paragraphs, no chapter list – it is added automatically), 10–15 tags, and thumbnail text (max 4 words).
- `notes`: anything a human should check. Keep it short.
- `summary`: 1–2 sentences on what you did."#;

const FX_GUIDE: &str = r#"## Sound effects and memes
Available sounds: whoosh (transition between scenes/places), swoosh (fast cut, text popping in), boom (dramatic punchline, "bro what"), bonk (someone says something dumb), pop (text/photo appearing), ding (idea, correct answer, arrival), riser (build-up before a reveal), shutter (photo moment), glitch (sudden fail/awkward cut), slide_whistle (something falls or goes wrong), sad_trombone (disappointment, fail), crickets (awkward silence, nobody laughs), record_scratch (sudden stop, "wait what"), tada (success, finally made it).
Use them like a good meme editor: on real punchlines, fails, reactions and scene changes – roughly one every 30–60 s, never two within 5 s, and never over someone's important line. A meme moment usually combines a punch zoom + boom/bonk + a short caption right after the punchline lands. Keep captions short, lowercase, in the creator's Hinglish voice (e.g. "bro thought he could", "the audacity", "kya hi bolu"). Don't overdo it – a few great ones beat many weak ones."#;
fn style_block(out: &mut String, style: &Style) {
    let _ = writeln!(out, "## Style: {}\n{}\n", style.name, style.description);
    if !style.instructions.trim().is_empty() {
        let _ = writeln!(out, "### House rules\n{}\n", style.instructions.trim());
    }
    if style.broll_every > 0.0 {
        let _ = writeln!(out, "- Aim for roughly one B-roll shot every {:.0} seconds of the finished video where it fits the content.", style.broll_every);
    } else {
        let _ = writeln!(out, "- B-roll is optional for this style; only add it where it clearly helps.");
    }
    if !style.titles {
        let _ = writeln!(out, "- Don't add on-screen titles unless the brief asks for them.");
    }
    if style.target_length > 0.0 {
        let _ = writeln!(out, "- Target length: about {:.0} seconds. This is a hard limit.", style.target_length);
    }
    for r in &style.references {
        reference_block(out, r);
    }
}

pub fn reference_block(out: &mut String, r: &RefAnalysis) {
    let m = &r.metrics;
    let _ = writeln!(
        out,
        "\n### Reference video: {}\nMeasured: {:.1} cuts/min, average shot {:.1} s, {:.0} words/min, speech {:.0}% of the time, {:.1} long pauses/min.",
        r.name,
        m.cuts_per_min,
        m.avg_shot,
        m.words_per_min,
        m.speech_ratio * 100.0,
        m.long_pauses_per_min
    );
    let s = &r.style;
    if !s.summary.is_empty() {
        let _ = writeln!(out, "Style: {}\nPacing: {}\nHook: {}\nB-roll: {}\nOn-screen text: {}", s.summary, s.pacing, s.hook, s.broll, s.on_screen_text);
    }
    for rule in &s.rules {
        let _ = writeln!(out, "- {rule}");
    }
}

pub fn plan_prompt(input: &PlanInput) -> String {
    let p = input.project;
    let mut out = String::new();
    let _ = writeln!(out, "{ROLE}\n");
    let _ = writeln!(out, "{RULES}\n");
    style_block(&mut out, input.style);
    let project_refs: Vec<&RefAnalysis> = p.references.iter().filter_map(|r| r.analysis.as_ref()).collect();
    if !project_refs.is_empty() {
        let _ = writeln!(out, "\n## Reference videos for this project (match their feel)");
        for r in project_refs {
            reference_block(&mut out, r);
        }
    }

    let _ = writeln!(out, "\n## Brief from the creator");
    let brief = p.brief.trim();
    let _ = writeln!(out, "{}", if brief.is_empty() { "(none – use your judgement and the style above)" } else { brief });
    if p.aspect == "9:16" {
        let _ = writeln!(out, "Output is vertical 9:16 for Shorts/Reels.");
    }

    let _ = writeln!(out, "\n## Footage");
    for s in p.main_sources() {
        if let Some(i) = &s.info {
            let notes = input.visual.iter().find(|(id, _)| id == &s.id).map(|(_, v)| v.summary.as_str()).unwrap_or("");
            let _ = writeln!(
                out,
                "- {}: \"{}\", {} long, {}x{}{}",
                s.id,
                s.name,
                fmt_time(i.duration),
                i.width,
                i.height,
                if notes.is_empty() { String::new() } else { format!(" – {}", clip_text(notes, 260)) }
            );
        }
    }
    if let Some(o) = p.outro() {
        let len = o.info.as_ref().map(|i| i.duration).unwrap_or(0.0);
        let _ = writeln!(
            out,
            "\n## Ending\nThe video ends with the song \"{}\" ({:.0} s). It is placed automatically: it fades in under your last talking lines \
             and plays to the end. Structure the ending like this:\n\
             1. A complete wrap-up/goodbye scene (don't cut the creator mid-sentence – let the goodbye finish).\n\
             2. As the LAST segment, a montage (`montage`: true) of 12–20 of the best, most varied shots of the whole day (S ids marked ★, in story order, \
             different places/people/food/scenery). They are cut to the song's beat automatically – just list them.\n\
             3. An end card with space for YouTube's end screen is added automatically after the montage.\n\
             Don't put background `music` on the wrap-up or montage – the song covers it.",
            o.name, len
        );
    }

    if p.style_id == "vlog" || input.style.use_shots {
        let _ = writeln!(out, "\n{FX_GUIDE}");
    }
    if !p.music_tracks.is_empty() {
        let _ = writeln!(
            out,
            "\n## Music tracks (for `music`)\nPut music under scenes where it helps: travel/walking, montages, scenery and transitions; light under talking scenes or none. \
             Change track when the mood or place changes, and let a track run for a whole scene or more (at least ~20 s), not short snippets."
        );
        for t in &p.music_tracks {
            let _ = writeln!(out, "- {}: \"{}\" ({:.0} s) – {}", t.id, t.name, t.duration, clip_text(&t.description, 200));
        }
    }
    if !input.library.is_empty() {
        let _ = writeln!(out, "\n## B-roll library (prefer these when they fit)");
        for item in input.library.iter().take(150) {
            let desc = if item.description.is_empty() { item.name.clone() } else { format!("{} – {}", item.name, item.description) };
            let _ = writeln!(out, "- {}: {} ({:.1} s)", item.id, clip_text(&desc, 140), item.duration);
        }
    }
    if !input.photos.is_empty() {
        let _ = writeln!(
            out,
            "\n## Photos from the shoot\nUse photos sparingly – only where the footage doesn't show the moment (a group photo, a view the camera missed). \
             At most one photo moment every 2–3 minutes. Prefer a collage of 2–4 related photos (`photos`) over single photos."
        );
        for ph in input.photos.iter().take(300) {
            let d = if ph.description.is_empty() { ph.name.clone() } else { clip_text(&ph.description, 110) };
            let _ = writeln!(out, "- {}: {}", ph.id, d);
        }
    }
    if !input.stock_available {
        if input.library.is_empty() && input.photos.is_empty() {
            let _ = writeln!(out, "\n(No B-roll source is connected yet; still suggest B-roll – it becomes timeline markers the creator can fill.)");
        } else {
            let _ = writeln!(
                out,
                "\n(No stock-footage source is connected: use `broll` only for photo collages/photos or library clips. Don't add stock-only B-roll – \
                 for moments the footage doesn't show, use a shot (S id) or a title instead.)"
            );
        }
    }

    if !input.sheets.is_empty() {
        let _ = writeln!(
            out,
            "\n## What's on screen\nContact sheets (frame grids with timestamps) are attached. Use them to spot what the speaker shows, \
             where the framing changes, and moments that need no B-roll because something visual is already happening."
        );
        for (sid, sheets) in input.sheets {
            for sh in sheets {
                let _ = writeln!(out, "- {sid} {}–{}: one frame every {:.0} s", fmt_time(sh.start), fmt_time(sh.end), sh.step);
            }
        }
    }

    let _ = writeln!(
        out,
        "\n## Transcript and shots\nFormat: id [source start–end, length] (pause before) text. S ids are shots (no talking) with a description of what's on screen."
    );
    let mut prev: Option<&Utterance> = None;
    for u in input.utterances {
        if u.kind == "shot" {
            let _ = writeln!(out, "{} [{} {}–{}, {:.1}s] (shot) {}", u.id, u.source, fmt_time(u.start), fmt_time(u.end), u.end - u.start, u.text);
            prev = Some(u);
            continue;
        }
        let pause = match prev {
            Some(pu) if pu.source == u.source => u.start - pu.end,
            _ => u.start,
        };
        let pause_txt = if pause >= 0.8 { format!(" (+{pause:.1}s pause)") } else { String::new() };
        let cont = match prev {
            Some(pu) if pu.source == u.source && pu.kind == "speech" && u.kind == "speech" && pause < 0.35 => "↳ ",
            _ => "",
        };
        let _ = writeln!(
            out,
            "{cont}{} [{} {}–{}, {:.1}s]{} {}",
            u.id,
            u.source,
            fmt_time(u.start),
            fmt_time(u.end),
            u.end - u.start,
            pause_txt,
            u.text
        );
        prev = Some(u);
    }

    if let (Some(current), Some(request)) = (input.current, input.request) {
        let _ = writeln!(out, "\n## Current edit (what the creator is looking at now)");
        let _ = writeln!(out, "{}", serde_json::to_string(current).unwrap_or_default());
        let history: Vec<&ChatMessage> = p.chat.iter().filter(|m| m.role == "user").collect();
        if history.len() > 1 {
            let _ = writeln!(out, "\nEarlier requests (already applied):");
            for m in &history[..history.len() - 1] {
                let _ = writeln!(out, "- {}", clip_text(&m.text, 200));
            }
        }
        let _ = writeln!(
            out,
            "\n## Change request\n{request}\n\nApply this request to the current edit. Keep everything the request doesn't mention as it is \
             (including manual changes the creator made). Return the complete updated plan, and say what you changed in `summary`."
        );
    } else {
        let _ = writeln!(out, "\nNow return the complete edit plan as JSON.");
    }
    out
}

pub fn style_prompt(name: &str, metrics: &crate::style::RefMetrics, transcript_excerpt: &str, has_images: bool) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "You are a senior YouTube video editor. Study this reference video so another editor can match its editing style on new footage.\n"
    );
    let _ = writeln!(
        out,
        "## Reference: {name}\nMeasured over the first {:.0} s: {} scene cuts ({:.1}/min, average shot {:.1} s, median {:.1} s), {:.0} words/min, \
         speech present {:.0}% of the time, average pause between phrases {:.2} s, {:.1} pauses longer than 0.6 s per minute.",
        metrics.analyzed_seconds,
        metrics.cuts,
        metrics.cuts_per_min,
        metrics.avg_shot,
        metrics.median_shot,
        metrics.words_per_min,
        metrics.speech_ratio * 100.0,
        metrics.avg_pause,
        metrics.long_pauses_per_min
    );
    if has_images {
        let _ = writeln!(out, "Contact sheets of the video (timestamped frame grids) are attached – use them to judge framing, B-roll, on-screen text and graphics.");
    }
    let _ = writeln!(out, "\n## Transcript excerpt\n{}\n", clip_text(transcript_excerpt, 6000));
    let _ = writeln!(
        out,
        "Return JSON with: summary (2–3 sentences on the overall feel), pacing (how tight the cuts are and how pauses are handled), \
         hook (how the video opens), broll (how often and what kind of cut-aways), on_screen_text (titles/captions/graphics style), \
         rules (5–10 imperative rules an editor should follow to match this style, specific and measurable where possible), \
         pause_keep (the longest pause in seconds this style leaves inside speech, between 0.15 and 1.2)."
    );
    out
}

pub fn library_prompt(items: &[(String, String, f64)]) -> String {
    let mut out = String::from(
        "You are tagging a B-roll library for a video editor. For each image (one thumbnail per clip), write a short, concrete \
         description of what is visible (subject, action, setting, shot type) and 3–6 search tags.\n\nClips:\n",
    );
    for (id, file, dur) in items {
        let _ = writeln!(out, "- {id}: file \"{file}\", {dur:.1} s");
    }
    out.push_str("\nReturn JSON {\"items\": [{\"id\", \"description\", \"tags\"}]} with one entry per clip id above.");
    out
}

pub fn library_schema() -> serde_json::Value {
    serde_json::json!({
      "type": "object", "additionalProperties": false, "required": ["items"],
      "properties": {"items": {"type": "array", "items": {
        "type": "object", "additionalProperties": false, "required": ["id", "description", "tags"],
        "properties": {"id": {"type": "string"}, "description": {"type": "string"}, "tags": {"type": "array", "items": {"type": "string"}}}
      }}}
    })
}


pub fn visual_prompt(sources: &[(String, String, f64, Vec<(String, f64, f64)>, String)]) -> String {
    let mut out = String::from(
        "You are logging raw footage for a video editor. For each clip below, contact sheets are attached: grids of frames, each labelled with its time (mm:ss) in that clip.\n\
         For every clip write:\n\
         - summary: one or two sentences – where we are, what happens, who is in it, the mood.\n\
         - moments: consecutive time ranges (start/end in seconds, 3–30 s each) covering the whole clip, each with a concrete description of what is on screen \
         (place, action, people, food, scenery, signs, camera movement), kind (talking, scenery, action, food, people, travel, funny, other), \
         quality (great, ok or poor – poor = very shaky, blurry, dark or pointing at the ground) and highlight (true for the most watchable, \
         beautiful or funny moments).\n\
         The transcript excerpt shows what is being said (it may be Hindi, English or a mix).\n\nClips:\n",
    );
    for (id, name, dur, sheets, excerpt) in sources {
        let _ = writeln!(out, "\n### {id} – \"{name}\", {:.0} s", dur);
        for (file, a, b) in sheets {
            let _ = writeln!(out, "- sheet {file}: {}–{}", fmt_time(*a), fmt_time(*b));
        }
        if !excerpt.trim().is_empty() {
            let _ = writeln!(out, "- said: {}", clip_text(excerpt, 500));
        }
    }
    out.push_str("\nReturn JSON {\"clips\": [{\"id\", \"summary\", \"moments\": [...]}]} with one entry per clip id above.");
    out
}

pub fn visual_schema() -> serde_json::Value {
    serde_json::json!({
      "type": "object", "additionalProperties": false, "required": ["clips"],
      "properties": {"clips": {"type": "array", "items": {
        "type": "object", "additionalProperties": false, "required": ["id", "summary", "moments"],
        "properties": {
          "id": {"type": "string"},
          "summary": {"type": "string"},
          "moments": {"type": "array", "items": {
            "type": "object", "additionalProperties": false,
            "required": ["start", "end", "description", "kind", "quality", "highlight"],
            "properties": {
              "start": {"type": "number"},
              "end": {"type": "number"},
              "description": {"type": "string"},
              "kind": {"type": "string"},
              "quality": {"type": "string", "enum": ["great", "ok", "poor"]},
              "highlight": {"type": "boolean"}
            }}}
        }}}}
    })
}

pub fn photos_prompt(items: &[(String, String)]) -> String {
    let mut out = String::from(
        "You are tagging photos from a shoot for a video editor. Each attached image is a grid of photos; every photo is labelled with its id (P…). \
         For each id write a short, concrete description of what it shows (place, people, food, signs, mood) and whether it's a strong shot.\n\nPhotos in these grids:\n",
    );
    for (id, name) in items {
        let _ = writeln!(out, "- {id}: {name}");
    }
    out.push_str("\nReturn JSON {\"items\": [{\"id\", \"description\", \"tags\"}]} with one entry per photo id.");
    out
}


pub fn romanize_prompt(items: &[(String, Vec<String>)]) -> String {
    let mut out = String::from(
        "Transliterate this Hindi/Hinglish speech transcript into Hinglish written in English letters, the way Indian YouTubers write Hinglish subtitles.\n\
         Rules:\n\
         - One output word for every input word, in the same order (same count!). Keep punctuation attached to its word.\n\
         - Hindi words: write them in casual Roman Hinglish (मैं → main, क्या → kya, बहुत → bahut, अच्छा → accha, ठीक → theek, है → hai, नहीं → nahi, यार → yaar, चलो → chalo).\n\
         - English words that were written in Devanagari go back to normal English spelling (कैमरा → camera, ट्राइपॉड → tripod, स्टेशन → station, ओके → okay).\n\
         - Words already in English letters stay exactly as they are.\n\
         - Don't translate, don't correct grammar, don't merge or split words.\n\nUtterances (id: words separated by |):\n",
    );
    for (id, words) in items {
        let _ = writeln!(out, "{id}: {}", words.join(" | "));
    }
    out.push_str("\nReturn JSON {\"items\": [{\"id\", \"words\": [...]}]} with one entry per utterance id.");
    out
}

pub fn romanize_schema() -> serde_json::Value {
    serde_json::json!({
      "type": "object", "additionalProperties": false, "required": ["items"],
      "properties": {"items": {"type": "array", "items": {
        "type": "object", "additionalProperties": false, "required": ["id", "words"],
        "properties": {"id": {"type": "string"}, "words": {"type": "array", "items": {"type": "string"}}}
      }}}
    })
}

/// The automatic second pass: the editor watches its own cut.
pub fn review_request(cut_sheet: &str) -> String {
    format!(
        "REVIEW PASS – watch your cut as a first-time viewer, scene by scene. The cut sheet below shows exactly what is kept and, at every cut, \
         the lines that were dropped right there (✂). Fix every place where:\n\
         - a scene starts without telling the viewer where we are or what's happening (add the establishing shot or line);\n\
         - a sentence, joke, story or argument is cut before it ends, or starts in the middle (add back the missing utterances);\n\
         - a question is kept without its answer, or a reaction without what caused it;\n\
         - the edit jumps to another place or time with no bridge (add a travel/establishing shot or a title);\n\
         - something mentioned later was cut, so the viewer can't follow;\n\
         - meme moments or sound effects land on nothing funny, cover an important line, or come too often;\n\
         - photos are used where footage would be better, or single photos where a collage would look better.\n\
         Prefer adding back dropped lines over removing scenes; remove only what is genuinely boring or repetitive. \
         Return the complete corrected plan and say in `summary` what you fixed.\n\n## Cut sheet\n{cut_sheet}"
    )
}
