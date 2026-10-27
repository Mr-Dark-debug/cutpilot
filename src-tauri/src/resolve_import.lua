-- CutPilot Import
-- Imports the edit(s) CutPilot last sent to Resolve: media, one timeline per
-- version, sound effects, music and captions.
local base = (os.getenv("LOCALAPPDATA") or "") .. "/com.mrdarkdebug.cutpilot/"
local lines = {}
local function say(s)
  print("CutPilot: " .. s)
  lines[#lines + 1] = s
end
local function finish(ok)
  local f = io.open(base .. "resolve_import_result.txt", "w")
  if f then
    f:write((ok and "ok" or "failed") .. "\n" .. table.concat(lines, "\n") .. "\n")
    f:close()
  end
end

local loaded, h = pcall(dofile, base .. "resolve_handoff.lua")
if not loaded or type(h) ~= "table" then
  say("nothing to import yet. Click 'Send to Resolve' in CutPilot first.")
  finish(false)
  return
end

-- Menu scripts get the app as the global `resolve` (Resolve() returns nil there).
local rs = resolve
if not rs and fu then rs = fu:GetResolve() end
if not rs and Resolve then rs = Resolve() end
if not rs then
  say("can't reach DaVinci Resolve's scripting API.")
  finish(false)
  return
end

local pm = rs:GetProjectManager()
local project = pm:GetCurrentProject()

-- Empty = no media and no timelines with anything on them. A new project in
-- Resolve 21 may already hold an empty "Timeline 1"; that one is removed.
local function isEmpty(p)
  if p == nil then return false end
  local mp = p:GetMediaPool()
  local root = mp:GetRootFolder()
  local n = 0
  for _ in pairs(root:GetClipList() or {}) do n = n + 1 end
  for _ in pairs(root:GetSubFolderList() or {}) do n = n + 1 end
  if n > 0 then return false end
  local empties = {}
  for i = 1, p:GetTimelineCount() do
    local t = p:GetTimelineByIndex(i)
    for _, kind in ipairs({ "video", "audio", "subtitle" }) do
      for k = 1, t:GetTrackCount(kind) do
        if #(t:GetItemListInTrack(kind, k) or {}) > 0 then return false end
      end
    end
    empties[#empties + 1] = t
  end
  if #empties > 0 then mp:DeleteTimelines(empties) end
  return true
end

-- Frame rate can only be set on an empty project, so use a fresh one when needed.
if not isEmpty(project) then
  local name = h.projectName
  local existing = pm:LoadProject(name)
  if existing and isEmpty(existing) then
    project = existing
  else
    project = pm:CreateProject(name)
  end
  if not project then
    name = h.projectName .. " " .. os.date("%Y-%m-%d %H.%M")
    project = pm:CreateProject(name)
  end
  if project then
    project = pm:LoadProject(name) or project
  end
end
if not project then
  say("could not create a project. Close the current project and try again.")
  finish(false)
  return
end
project:SetSetting("timelineFrameRate", h.fps)
project:SetSetting("timelineResolutionWidth", h.width)
project:SetSetting("timelineResolutionHeight", h.height)

local mp = project:GetMediaPool()
local root = mp:GetRootFolder()
local bin = mp:AddSubFolder(root, h.bin) or root
mp:SetCurrentFolder(bin)
local imported = mp:ImportMedia(h.media) or {}
local n = 0
for _ in pairs(imported) do n = n + 1 end
say("imported " .. n .. " media files")

local timelines = h.timelines or { { name = h.timelineName, file = h.timeline, srt = h.srt } }
local first = nil
for _, t in ipairs(timelines) do
  mp:SetCurrentFolder(bin)
  local tl = mp:ImportTimelineFromFile(t.file, { timelineName = t.name, importSourceClips = false, sourceClipsFolders = { bin } })
  if not tl then
    tl = mp:ImportTimelineFromFile(t.file, { timelineName = t.name })
  end
  if tl then
    say("timeline '" .. t.name .. "' imported")
    first = first or tl
  else
    say("timeline '" .. t.name .. "' failed. Use File > Import > Timeline and pick: " .. t.file)
  end
  if t.srt then mp:ImportMedia({ t.srt }) end
end

if first then
  project:SetCurrentTimeline(first)
  rs:OpenPage("edit")
  pm:SaveProject()
  say("done. Captions (SRT) are in the '" .. h.bin .. "' bin: drag them onto the timeline.")
  finish(true)
else
  finish(false)
end
