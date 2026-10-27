import { open } from "@tauri-apps/plugin-dialog";
import { AlertCircle, CheckCircle2, Clapperboard, Film, FolderOpen, Image, Link2, Loader2, Music2, Plus, RefreshCw, Trash2, Wand2, X } from "lucide-react";
import { useEffect, useState } from "react";
import { EffortPicker, ModelPicker } from "../../components/ModelPicker";
import { StylePicker } from "../../components/StylePicker";
import { Thumb } from "../../components/ProjectBits";
import { Badge, Button, Card, Field, IconButton, Input, Modal, Segmented, Textarea } from "../../components/ui";
import { api, errorText } from "../../lib/api";
import { AUDIO_EXT, IMAGE_EXT, VIDEO_EXT, fileName, fmtTime } from "../../lib/format";
import { useProjectJob, useStore } from "../../lib/store";
import type { Project } from "../../lib/types";

export function FootageTab({ project }: { project: Project }) {
  const toast = useStore((s) => s.toast);
  const refreshProject = useStore((s) => s.refreshProject);
  const job = useProjectJob(project.id);
  const [brief, setBrief] = useState(project.brief);
  const [refOpen, setRefOpen] = useState(false);
  const [refUrl, setRefUrl] = useState("");

  useEffect(() => setBrief(project.brief), [project.id, project.brief]);

  const main = project.sources.filter((s) => s.role !== "outro");
  const outro = project.sources.find((s) => s.role === "outro");
  const photos = project.photos ?? [];
  const guard = async (f: () => Promise<unknown>, done?: string) => {
    try {
      await f();
      refreshProject(project.id);
      if (done) toast(done);
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  const addFolder = async () => {
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir !== "string") return;
    const scan = await api.scanFolder([dir]);
    const have = new Set([...project.sources.map((s) => s.path), ...photos.map((p) => p.path)]);
    const vids = scan.videos.filter((v) => !have.has(v));
    const pics = scan.photos.filter((v) => !have.has(v));
    await guard(async () => {
      if (vids.length) await api.addSources(project.id, vids);
      if (pics.length) await api.addPhotos(project.id, pics);
    }, `Added ${vids.length} videos and ${pics.length} photos. Run the edit again to include them.`);
  };

  const patch = async (p: Parameters<typeof api.updateProject>[1]) => {
    try {
      await api.updateProject(project.id, p);
      refreshProject(project.id);
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  const run = async (reanalyze: boolean) => {
    try {
      await api.startPipeline(project.id, { reanalyze });
      toast(reanalyze ? "Re-transcribing and re-editing…" : "Making a fresh edit…");
      refreshProject(project.id);
    } catch (e) {
      toast(errorText(e), "error");
    }
  };

  return (
    <div className="mx-auto grid max-w-[1180px] grid-cols-[1fr_380px] gap-5 p-6">
      <div className="space-y-5">
        <Card className="p-5">
          <div className="mb-4 flex items-center justify-between">
            <div className="text-[14px] font-semibold">
              Footage <span className="font-normal text-muted">({main.length})</span>
            </div>
            <div className="flex-1" />
            <Button size="sm" className="mr-1.5" icon={<FolderOpen className="size-3.5" />} onClick={addFolder}>
              Add folder
            </Button>
            <Button
              size="sm"
              icon={<Plus className="size-3.5" />}
              onClick={async () => {
                const res = await open({ multiple: true, filters: [{ name: "Video", extensions: VIDEO_EXT }] });
                if (!res) return;
                await api.addSources(project.id, Array.isArray(res) ? res : [res]);
                refreshProject(project.id);
                toast("Added. Run the edit again to include the new footage.");
              }}
            >
              Add videos
            </Button>
          </div>
          <div className="max-h-[460px] space-y-2 overflow-auto">
            {main.map((s) => (
              <div key={s.id} className="flex items-center gap-3 rounded-xl border border-line p-2.5">
                <Thumb src={s.thumb} className="h-14 w-24 shrink-0 rounded-lg" />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <Badge>{s.id}</Badge>
                    <span className="truncate text-[13px] font-semibold">{s.name}</span>
                  </div>
                  <div className="mt-1 truncate text-[12px] text-muted">
                    {s.info
                      ? `${fmtTime(s.info.duration)} · ${s.info.width}×${s.info.height} · ${(s.info.fpsNum / Math.max(1, s.info.fpsDen)).toFixed(2)} fps${s.language ? ` · ${s.language}` : ""}`
                      : s.path}
                  </div>
                </div>
                {s.analyzed ? (
                  <Badge tone="ok">
                    <CheckCircle2 className="size-3" /> Transcribed
                  </Badge>
                ) : (
                  <Badge>Not analysed</Badge>
                )}
                {main.length > 1 && (
                  <IconButton
                    label="Remove from project"
                    onClick={async () => {
                      try {
                        await api.removeSource(project.id, s.id);
                        refreshProject(project.id);
                      } catch (e) {
                        toast(errorText(e), "error");
                      }
                    }}
                  >
                    <Trash2 className="size-3.5" />
                  </IconButton>
                )}
              </div>
            ))}
          </div>
          <div className="mt-3 flex items-center gap-3 rounded-xl border border-dashed border-line p-2.5">
            <Clapperboard className="ml-1 size-4 shrink-0 text-rose-500" />
            <div className="min-w-0 flex-1 text-[12.5px]">
              {outro ? (
                <>
                  <span className="font-semibold">Ends with</span> <span className="text-muted">{outro.name}</span>
                </>
              ) : (
                <span className="text-muted">No outro. Pick a clip (e.g. a song or end card) that every edit should end with.</span>
              )}
            </div>
            <Button
              size="sm"
              onClick={async () => {
                const res = await open({ multiple: false, filters: [{ name: "Video", extensions: VIDEO_EXT }] });
                if (typeof res === "string") guard(() => api.setOutro(project.id, res), "Outro set. It's added to the end of the next edit.");
              }}
            >
              {outro ? "Change" : "Choose outro"}
            </Button>
            {outro && (
              <IconButton label="Remove outro" onClick={() => guard(() => api.setOutro(project.id, null))}>
                <X className="size-3.5" />
              </IconButton>
            )}
          </div>
        </Card>

        <Card className="p-5">
          <div className="mb-1 flex items-center justify-between">
            <div className="text-[14px] font-semibold">
              Music tracks <span className="font-normal text-muted">({(project.musicTracks ?? []).length})</span>
            </div>
            <Button
              size="sm"
              icon={<Music2 className="size-3.5" />}
              onClick={async () => {
                const res = await open({ multiple: true, filters: [{ name: "Audio", extensions: AUDIO_EXT }] });
                if (res) guard(() => api.addTracks(project.id, Array.isArray(res) ? res : [res]), "Added. Describe the mood so the AI knows where to use it.");
              }}
            >
              Add music
            </Button>
          </div>
          <p className="mb-3 text-[12.5px] text-muted">The AI places these under scenes that fit (travel, montages, funny bits) and ducks them under talking. Describe each track's mood.</p>
          {(project.musicTracks ?? []).length === 0 ? (
            <div className="rounded-xl border border-dashed border-line p-4 text-center text-[12.5px] text-muted">No music tracks.</div>
          ) : (
            <div className="space-y-2">
              {(project.musicTracks ?? []).map((t) => (
                <div key={t.id} className="rounded-xl border border-line p-2.5">
                  <div className="flex items-center gap-2">
                    <Badge>{t.id}</Badge>
                    <span className="min-w-0 flex-1 truncate text-[13px] font-semibold">{t.name}</span>
                    <span className="text-[12px] text-muted">{fmtTime(t.duration)}</span>
                    <IconButton label="Remove track" onClick={() => guard(() => api.updateTrack(project.id, t.id, { remove: true }))}>
                      <X className="size-3.5" />
                    </IconButton>
                  </div>
                  <Input
                    className="mt-2"
                    defaultValue={t.description}
                    placeholder="Mood, instruments, where it fits (e.g. upbeat, for walking scenes)"
                    onBlur={(ev) => {
                      if (ev.target.value !== t.description) guard(() => api.updateTrack(project.id, t.id, { description: ev.target.value }));
                    }}
                  />
                </div>
              ))}
            </div>
          )}
        </Card>

        <Card className="p-5">
          <div className="mb-1 flex items-center justify-between">
            <div className="text-[14px] font-semibold">
              Photos <span className="font-normal text-muted">({photos.length})</span>
            </div>
            <Button
              size="sm"
              icon={<Image className="size-3.5" />}
              onClick={async () => {
                const res = await open({ multiple: true, filters: [{ name: "Photos", extensions: IMAGE_EXT }] });
                if (res) guard(() => api.addPhotos(project.id, Array.isArray(res) ? res : [res]), "Added. The AI uses them as cut-aways on the next edit.");
              }}
            >
              Add photos
            </Button>
          </div>
          <p className="mb-3 text-[12.5px] text-muted">The AI looks at these and drops them in as quick cut-aways where they fit.</p>
          {photos.length === 0 ? (
            <div className="rounded-xl border border-dashed border-line p-4 text-center text-[12.5px] text-muted">No photos.</div>
          ) : (
            <div className="grid max-h-[300px] grid-cols-6 gap-1.5 overflow-auto">
              {photos.map((ph) => (
                <div key={ph.id} className="group relative aspect-square overflow-hidden rounded-lg bg-surface-3" title={ph.description || ph.name}>
                  <Thumb src={ph.thumb} className="h-full w-full" />
                  <span className="absolute bottom-1 left-1 rounded bg-black/60 px-1 text-[10px] text-white">{ph.id}</span>
                  <button
                    onClick={() => guard(() => api.removePhoto(project.id, ph.id))}
                    className="absolute top-1 right-1 hidden rounded bg-black/60 p-0.5 text-white group-hover:block"
                    aria-label="Remove photo"
                  >
                    <X className="size-3" />
                  </button>
                </div>
              ))}
            </div>
          )}
        </Card>

        <Card className="p-5">
          <div className="mb-1 flex items-center justify-between">
            <div className="text-[14px] font-semibold">Reference videos</div>
            <Button size="sm" icon={<Link2 className="size-3.5" />} onClick={() => setRefOpen(true)}>
              Add reference
            </Button>
          </div>
          <p className="mb-4 text-[12.5px] text-muted">The AI matches the pacing and feel of these. They're analysed on the next edit run.</p>
          {project.references.length === 0 && <div className="rounded-xl border border-dashed border-line p-4 text-center text-[12.5px] text-muted">No references yet.</div>}
          <div className="space-y-2.5">
            {project.references.map((r) => (
              <div key={r.id} className="rounded-xl border border-line p-3">
                <div className="flex items-start gap-3">
                  <Thumb src={r.analysis?.thumb} className="h-12 w-20 shrink-0 rounded-lg" />
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[13px] font-semibold">{r.analysis?.name || r.name || fileName(r.input)}</div>
                    {r.analysis ? (
                      <div className="mt-1 flex flex-wrap gap-1">
                        <Badge>{r.analysis.metrics.cutsPerMin.toFixed(1)} cuts/min</Badge>
                        <Badge>{r.analysis.metrics.avgShot.toFixed(1)}s shots</Badge>
                        <Badge>{Math.round(r.analysis.metrics.wordsPerMin)} wpm</Badge>
                        <Badge>keeps pauses ≤ {r.analysis.style.pauseKeep.toFixed(2)}s</Badge>
                      </div>
                    ) : r.error ? (
                      <div className="mt-1 flex items-center gap-1 text-[12px] text-bad">
                        <AlertCircle className="size-3.5" /> {r.error}
                      </div>
                    ) : (
                      <div className="mt-1 text-[12px] text-muted">Waiting to be analysed</div>
                    )}
                  </div>
                  <IconButton
                    label="Remove reference"
                    onClick={async () => {
                      await api.removeReference(project.id, r.id);
                      refreshProject(project.id);
                    }}
                  >
                    <Trash2 className="size-3.5" />
                  </IconButton>
                </div>
                {r.analysis?.style.summary && <p className="mt-2.5 text-[12.5px] leading-relaxed text-text-2">{r.analysis.style.summary}</p>}
              </div>
            ))}
          </div>
        </Card>
      </div>

      <div className="space-y-5">
        <Card className="p-5">
          <div className="mb-4 text-[14px] font-semibold">How to edit</div>
          <div className="space-y-4">
            <Field label="Brief" hint="Saved when you click away. Re-run the edit to apply.">
              <Textarea rows={5} value={brief} onChange={(e) => setBrief(e.target.value)} onBlur={() => brief !== project.brief && patch({ brief })} placeholder="What should the video be? Length, tone, hook…" />
            </Field>
            <Field label="Style">
              <div className="rounded-xl border border-line px-1.5 py-1">
                <StylePicker placement="bottom" value={project.styleId} onChange={(styleId) => patch({ styleId })} />
              </div>
            </Field>
            <Field label="Output shape">
              <Segmented
                className="w-full"
                value={project.aspect || "16:9"}
                onChange={(aspect) => patch({ aspect })}
                options={[
                  { value: "16:9", label: "Landscape 16:9" },
                  { value: "9:16", label: "Vertical 9:16" },
                ]}
              />
            </Field>
            <Field label="AI editor">
              <div className="flex items-center gap-1 rounded-xl border border-line px-1.5 py-1">
                <ModelPicker placement="bottom" value={project.engine} onChange={(engine) => patch({ engine })} />
                <EffortPicker placement="bottom" value={project.engine} onChange={(engine) => patch({ engine })} />
              </div>
            </Field>
            <Field label="Background music" hint="Mixed under the voice and ducked automatically in renders.">
              <div className="flex gap-2">
                <div className="flex h-9 min-w-0 flex-1 items-center gap-2 rounded-xl border border-line px-3 text-[13px]">
                  <Music2 className="size-3.5 shrink-0 text-muted" />
                  <span className="truncate text-text-2">{project.music ? fileName(project.music) : "None"}</span>
                </div>
                <Button
                  onClick={async () => {
                    const f = await open({ multiple: false, filters: [{ name: "Audio", extensions: AUDIO_EXT }] });
                    if (typeof f === "string") patch({ music: f });
                  }}
                >
                  Choose
                </Button>
                {project.music && (
                  <IconButton label="Remove music" onClick={() => patch({ music: "" })}>
                    <Trash2 className="size-3.5" />
                  </IconButton>
                )}
              </div>
            </Field>
          </div>
        </Card>
        <Card className="p-5">
          <div className="mb-1 text-[14px] font-semibold">Run again</div>
          <p className="mb-4 text-[12.5px] leading-relaxed text-muted">
            A fresh edit keeps the transcript and makes a new version. Re-transcribe if you changed the Whisper model or language.
          </p>
          <div className="flex flex-col gap-2">
            <Button variant="primary" icon={job ? <Loader2 className="size-4 animate-spin" /> : <Wand2 className="size-4" />} disabled={!!job} onClick={() => run(false)}>
              {job ? "Working…" : "Make a fresh edit"}
            </Button>
            <Button icon={<RefreshCw className="size-4" />} disabled={!!job} onClick={() => run(true)}>
              Re-transcribe and edit
            </Button>
          </div>
        </Card>
      </div>

      <Modal
        open={refOpen}
        onClose={() => setRefOpen(false)}
        title="Add a reference video"
        width={500}
        footer={
          <>
            <Button
              icon={<Film className="size-4" />}
              onClick={async () => {
                const f = await open({ multiple: false, filters: [{ name: "Video", extensions: VIDEO_EXT }] });
                if (typeof f === "string") {
                  await api.addReference(project.id, f);
                  refreshProject(project.id);
                  setRefOpen(false);
                }
              }}
            >
              Choose a file…
            </Button>
            <Button
              variant="primary"
              disabled={!refUrl.trim().startsWith("http")}
              onClick={async () => {
                await api.addReference(project.id, refUrl.trim());
                setRefUrl("");
                refreshProject(project.id);
                setRefOpen(false);
              }}
            >
              Add link
            </Button>
          </>
        }
      >
        <Input value={refUrl} onChange={(e) => setRefUrl(e.target.value)} placeholder="https://www.youtube.com/watch?v=…" autoFocus />
      </Modal>
    </div>
  );
}
