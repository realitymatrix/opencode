// Read-aloud: replies spoken by a local OpenAI-style speech server (`POST <url>/v1/audio/speech`,
// such as teeny-api serving Piper voices).
//
// Only the answer is read: code blocks, the "Next:" line, markdown symbols and links' targets are
// dropped (thinking and tool output are separate parts and never reach here). Each sentence goes to
// the Russian voice if it has Cyrillic, else the English one, and the next sentence is fetched while
// the current one plays. Escape, or typing or dictating into a text field, stops it.
import { createRoot, createSignal } from "solid-js"

export type SpeechSettings = {
  url: string
  model: string
  voiceRu: string
  voiceEn: string
  speed: number
  autoRead: boolean
}

const STORAGE_KEY = "opencode.speech"

export const SPEECH_DEFAULTS: SpeechSettings = {
  url: "http://127.0.0.1:8880",
  model: "piper",
  voiceRu: "ru_RU-irina-medium",
  voiceEn: "en_US-lessac-medium",
  speed: 1,
  autoRead: false,
}

function load(): SpeechSettings {
  try {
    const raw = globalThis.localStorage?.getItem(STORAGE_KEY)
    return raw ? { ...SPEECH_DEFAULTS, ...JSON.parse(raw) } : { ...SPEECH_DEFAULTS }
  } catch {
    return { ...SPEECH_DEFAULTS }
  }
}

const state = createRoot(() => {
  const [settings, setSettingsSignal] = createSignal(load())
  // The text part being read (by the button or auto-read), or undefined.
  const [speaking, setSpeaking] = createSignal<string | undefined>()
  return { settings, setSettingsSignal, speaking, setSpeaking }
})

export const speechSettings = state.settings
export const speakingPart = state.speaking

export function setSpeechSettings(patch: Partial<SpeechSettings>) {
  const next = { ...state.settings(), ...patch }
  state.setSettingsSignal(next)
  try {
    globalThis.localStorage?.setItem(STORAGE_KEY, JSON.stringify(next))
  } catch {}
  if (patch.autoRead === false) stopSpeaking()
}

// ---- What gets read ----

const NEXT_LINE = /^[ \t]*[*_]*Next:?[*_]*:?[*_]*(?:[ \t].*)?$/gim

/** The words of a reply's markdown worth saying. An unclosed code block (still streaming) is dropped to the end. */
export function speakableText(markdown: string): string {
  return markdown
    .replace(/^[ \t]*(```|~~~)[^\n]*\n[\s\S]*?(?:^[ \t]*\1[ \t]*$|(?![\s\S]))/gm, "\n")
    .replace(NEXT_LINE, "")
    .replace(/<[^>\n]+>/g, " ")
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/https?:\/\/\S+/g, "")
    .replace(/`([^`\n]*)`/g, "$1")
    .replace(/^[ \t]*#{1,6}[ \t]+/gm, "")
    .replace(/^[ \t]*>[ \t]?/gm, "")
    .replace(/^[ \t]*(?:[-*+]|\d+[.)])[ \t]+/gm, "")
    .replace(/^[ \t]*\|?[ \t:|-]+\|[ \t:|-]*$/gm, "")
    .replace(/\|/g, ", ")
    .replace(/(\*\*|__|\*|_|~~)(?=\S)([^\n]*?\S)\1/g, "$2")
    .replace(/^[ \t]*(?:-{3,}|\*{3,}|_{3,})[ \t]*$/gm, "")
}

// A sentence longer than this is split again at , ; : or a dash: shorter clips start sooner, and
// none runs past what the voice was compiled for.
const LONG = 250

/** Sentences, in order: split at . ! ? … followed by a space, and at line breaks. */
export function sentences(text: string): string[] {
  return text
    .split(/\n+/)
    .flatMap((line) => line.split(/(?<=[.!?…])["»”')\]]*\s+/))
    .flatMap((s) => (s.length > LONG ? s.split(/(?<=[,;:])\s+|\s+(?=[—–]\s)/) : [s]))
    .map((s) => s.trim())
    .filter((s) => /[\p{L}\p{N}]/u.test(s))
}

export function voiceFor(sentence: string, settings: SpeechSettings) {
  return /[Ѐ-ӿ]/.test(sentence) ? settings.voiceRu : settings.voiceEn
}

// ---- Playback ----

type Clip = { text: string; audio?: Promise<Blob> }

let queue: Clip[] = []
let generation = 0
let playing: AudioBufferSourceNode | undefined
let context: AudioContext | undefined

function audioContext() {
  context ??= new AudioContext()
  if (context.state === "suspended") void context.resume()
  return context
}
let aborts: AbortController[] = []
// The generation whose playback loop is running.
let runningGen: number | undefined
// Parts auto-read is following: how many of their sentences are queued, and whether the user stopped them.
const followed = new Map<string, { queued: number; stopped: boolean }>()

function fetchClip(text: string): Promise<Blob> {
  const s = speechSettings()
  const abort = new AbortController()
  aborts.push(abort)
  return fetch(`${s.url.replace(/\/+$/, "")}/v1/audio/speech`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ model: s.model, voice: voiceFor(text, s), input: text, speed: s.speed, response_format: "wav" }),
    signal: abort.signal,
  }).then(async (r) => {
    if (!r.ok) throw new Error(`speech server: HTTP ${r.status} ${await r.text().catch(() => "")}`)
    return r.blob()
  })
}

// Keeps the clip after the one playing fetched, so sentences follow with no gap.
function prefetch() {
  for (const clip of queue.slice(0, 2)) clip.audio ??= fetchClip(clip.text)
}

async function run(gen: number) {
  if (runningGen === gen) return
  runningGen = gen
  try {
    while (gen === generation && queue.length > 0) {
      prefetch()
      const clip = queue[0]!
      let blob: Blob
      try {
        blob = await clip.audio!
      } catch (e) {
        if (gen === generation) console.warn("read aloud:", e)
        queue.shift()
        continue
      }
      if (gen !== generation) break
      queue.shift()
      prefetch()
      // Web Audio, not an <audio> element: the served app's CSP (media-src 'self' data:) blocks blob: media.
      let buffer: AudioBuffer
      try {
        buffer = await audioContext().decodeAudioData(await blob.arrayBuffer())
      } catch (e) {
        console.warn("read aloud: undecodable audio", e)
        continue
      }
      if (gen !== generation) break
      const source = audioContext().createBufferSource()
      source.buffer = buffer
      source.connect(audioContext().destination)
      playing = source
      await new Promise<void>((done) => {
        source.onended = () => done()
        source.start()
      })
      if (playing === source) playing = undefined
    }
  } finally {
    if (runningGen === gen) runningGen = undefined
    if (gen === generation && queue.length === 0 && !isFollowing()) state.setSpeaking(undefined)
  }
}

function isFollowing() {
  const id = state.speaking()
  return id !== undefined && followed.has(id) && !followed.get(id)!.stopped
}

function enqueue(texts: string[]) {
  queue.push(...texts.map((text) => ({ text })))
  void run(generation)
}

/** Stops whatever is being read. */
export function stopSpeaking() {
  generation++
  queue = []
  for (const a of aborts) a.abort()
  aborts = []
  try {
    playing?.stop()
  } catch {}
  playing = undefined
  const id = state.speaking()
  if (id && followed.has(id)) followed.get(id)!.stopped = true
  state.setSpeaking(undefined)
}

/** Reads a whole reply part (the 🔊 button); a second press on the same part stops it. */
export function toggleReadAloud(id: string, markdown: string) {
  const was = state.speaking()
  stopSpeaking()
  if (was === id) return
  const list = sentences(speakableText(markdown))
  if (list.length === 0) return
  state.setSpeaking(id)
  enqueue(list)
}

/**
 * Auto-read: called as a part streams. Queues each sentence once it is complete (the last one when
 * `done`). A part the user stopped is not resumed.
 */
export function followPart(id: string, markdown: string, done: boolean) {
  let entry = followed.get(id)
  if (!entry) {
    // Another part being read by its button keeps going; auto-read waits its turn behind it.
    entry = { queued: 0, stopped: false }
    followed.set(id, entry)
  }
  if (entry.stopped) return
  const list = sentences(speakableText(markdown))
  const ready = done ? list.length : Math.max(0, list.length - 1)
  if (ready <= entry.queued) {
    if (done) finish(id)
    return
  }
  const fresh = list.slice(entry.queued, ready)
  entry.queued = ready
  state.setSpeaking(id)
  enqueue(fresh)
  if (done) finish(id)
}

function finish(id: string) {
  followed.delete(id)
  if (queue.length === 0 && runningGen === undefined && state.speaking() === id) state.setSpeaking(undefined)
}

// Escape stops reading; so does typing or dictating into a text field.
if (typeof document !== "undefined") {
  const editable = (t: EventTarget | null) =>
    t instanceof HTMLElement && (t.isContentEditable || t instanceof HTMLTextAreaElement || t instanceof HTMLInputElement)
  document.addEventListener(
    "keydown",
    (e) => {
      if (state.speaking() === undefined) return
      if (e.key === "Escape" || (editable(e.target) && !e.ctrlKey && !e.metaKey && !e.altKey && e.key.length === 1)) {
        stopSpeaking()
      }
    },
    true,
  )
  document.addEventListener(
    "input",
    (e) => {
      if (state.speaking() !== undefined && editable(e.target)) stopSpeaking()
    },
    true,
  )
}
