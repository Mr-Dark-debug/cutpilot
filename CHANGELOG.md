# Changelog

## 1.2.0

Vlogs and long, multi-clip shoots.

- **Fixed: "whisper JSON: invalid unicode code point".** Hindi and other non-Latin speech could make Whisper split a character across tokens, which broke transcription of the whole project. CutPilot now reads Whisper's output byte by byte, rejoins split characters, and drops Whisper's repetition loops ("ha ha ha ha…", "[music]").
- **CutPilot watches your footage.** Every clip gets fast contact sheets, and the AI writes notes on what each part shows (places, food, people, action, best moments, shaky shots) before planning, so scenery and action without talking can be used too.
- **Shots:** vlog, travel, cooking, fitness, review, story, promo, Shorts and gaming styles let the AI use footage without talking (establishing shots, montages, cut-aways) alongside the transcript.
- **Photos:** add photos (or a whole folder); the AI looks at them and uses them as quick cut-aways and in montages. Photos render over a blurred copy of themselves, so portrait shots don't get cropped or black bars.
- **Outro:** pick a clip every edit ends with (a song, an end card); the AI builds up to it.
- **Add a folder:** the Studio composer and the Footage tab take a whole folder (videos become footage, images become photos, in filename order). You can also drop a folder on the window.
- **Punch-ins:** talking-head, vlog, Shorts, reaction, review, gaming and travel styles alternate a subtle zoom on jump cuts. They render, show in the preview and carry over to Resolve/Premiere/FCP as a transform.
- **Faster with phone and action-cam footage:** no slow proxy copies for 4K HEVC when Windows can play it (HEVC Video Extension), no scene detection pass, and the preview loads only the clips it's about to play.
- A clip that can't be read is skipped (and listed) instead of stopping the whole edit.
- **Story-first editing:** the AI is told to set every scene up, let sentences, jokes and stories finish, keep questions with their answers and bridge jumps between places. Continuing sentences are marked in the transcript, and long first cuts get an automatic **review pass**: the AI reads its own cut (with what was dropped at every cut) and fixes context gaps.
- **Meme moments and sound design:** punch-in zooms, meme captions and a built-in sound-effect library (whoosh, swoosh, boom, bonk, pop, ding, riser, shutter, glitch, slide whistle, sad trombone, crickets, record scratch, tada), all generated locally.
- **Music tracks:** add your own tracks (e.g. from Google Flow Music) with a mood note; the AI places them under the scenes that fit, and they duck under talking.
- **A real ending:** the outro song fades in under the last lines and ends with the video; the AI picks a montage of the best shots that is cut to the song's beat; an end card (with a bouncing "see you all again" note and room for YouTube's end screen) closes the video.
- **Photo collages:** photos are used sparingly and shown as collages of 2–4 prints over a blurred background.
- **Hinglish captions:** Hindi speech is written in English letters (AI transliteration with a built-in fallback), for captions, SRT and the AI's transcript.
- **Titles** are plain white text with a soft shadow (no dark box) in renders, the preview and Resolve, where they stay editable text.
- **DaVinci Resolve import fixed:** Workspace ▸ Scripts ▸ CutPilot Import did nothing in Resolve 21 (the script couldn't reach Resolve). It now imports every version of the edit as its own timeline, with music, the ending song and sound effects on their own audio tracks, and writes a result file.
- **Fixed: wrong footage in Resolve** for cameras that record drop-frame timecode (DJI, many phones at 29.97/59.94 fps): clips were shifted by up to a minute or showed as offline.
- Music, sound effects and the ending song play in the in-app preview, and a new Music · FX lane shows them on the timeline.

## 1.1.0

A redesign of the workspace and a real editing timeline.

- **Timeline editor:** titles, B-roll, video and audio-waveform tracks with timecode ruler, chapter flags, zoom (Ctrl+wheel / slider / fit), snapping, ripple trim by dragging clip edges, drag clips to reorder, move and resize B-roll and titles, split at playhead (S), delete (Del) and undo/redo (Ctrl+Z / Ctrl+Y).
- **Resizable workspace:** player, timeline and details panels resize vertically; the AI chat resizes and collapses. Layouts are remembered.
- **AI chat:** choose the model and reasoning effort right in the chat, see what the AI is doing live (thinking, looking at frames, writing decisions), and "Thought for Xs" with the steps on every reply. Versions moved into the ⋯ menu, with "Switch to this version" on each reply.
- **New model picker** with Claude and OpenAI logos, favourites, search and Ctrl+1–9 shortcuts, plus a reasoning-effort picker.
- **15 detailed editing styles** for common video types (talking head, vlog, travel, tutorial, explainer, podcast, Shorts/Reels, review, gaming, cooking, fitness, course, documentary, reaction, promo), with a searchable, grouped style picker.
- **Spotlight search (Ctrl+K)** across projects, styles, B-roll clips, settings and actions.
- **Sidebar:** collapses to an icon rail (Ctrl+B); projects are listed under Projects like chats; AI engine status moved to Settings with proper logos.
- **DaVinci Resolve** is now found wherever it's installed (Start-menu shortcut or a path you choose) and shows its version; new Resolve card in Settings ▸ Tools.
- Cleaner Studio screen; no coloured focus rings on inputs.
- Fixed: B-roll thumbnails from projects made before 1.0.1 didn't show.

## 1.0.2

- If the chosen AI engine is signed out, missing or out of usage, the edit continues with the other signed-in engine, and new projects default to an engine that is ready.
- Titles with a % sign render correctly, and Hindi and other Indic-script titles and captions use a font that supports them (Nirmala UI).
- Installing the GPU build of whisper.cpp keeps GPU transcription switched on (it could be switched back off by a later settings change).
- The first-run setup screen also offers available updates.

## 1.0.1

- Retakes are transcribed correctly: when Whisper's word timing collapses on a repeated sentence, CutPilot re-aligns the words to the actual breath groups, so each take gets the right text (better AI decisions and captions).
- Renders hit the YouTube loudness target more precisely (two-pass loudness normalisation).
- Closing CutPilot now stops any FFmpeg, whisper or AI CLI processes it started.
- App data moved to its own folder (`%LOCALAPPDATA%\com.mrdarkdebug.cutpilot`), separate from the installed program. Existing settings, tools, models, styles and library are moved automatically.
- Shows a notice after an update is installed.

## 1.0.0

First release.

- Edits talking-head, vlog and YouTube footage with your own Claude Code or Codex CLI (headless, schema-validated), with automatic fallback to the other engine when one runs out of usage.
- Word-timed transcription (whisper.cpp with DTW), waveform-based speech detection and utterance segmentation, so cuts never clip words.
- AI plan → frame-accurate edit: retakes, stumbles, meta talk and dead air removed; hook, sections, B-roll, titles, chapters and YouTube metadata planned.
- Review screen: live preview without rendering, timeline with sections/B-roll/titles/chapters, story and cut lists with restore, edge nudging, titles editor, notes.
- Chat revisions with version history.
- B-roll from your own AI-described library, Pexels or Pixabay; empty slots become Resolve markers.
- Styles with house rules and reference-video analysis (local files or YouTube links).
- Batch editing with separate transcription and AI concurrency limits.
- DaVinci Resolve hand-off: FCPXML 1.10 (validated against Apple's DTD) and a Resolve menu script that imports media, timeline and captions.
- MP4 render (16:9 / 9:16) with B-roll, titles, burned-in captions, ducked music and loudness normalisation; NVENC when available.
- First-run setup that installs FFmpeg, whisper.cpp, Whisper models and yt-dlp, and opens Claude/Codex sign-in.
- Light and dark themes, drag-and-drop, desktop notifications, signed auto-updates.
