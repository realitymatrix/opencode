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
  /** Intonation variation (Piper's noise_scale); null keeps the voice's own. */
  expressiveness: number | null
  /** Rhythm variation (noise_w); null keeps the voice's own. */
  rhythm: number | null
  /** Extra silence after each word, in seconds; null lets the server pick (more when slower). */
  wordPause: number | null
  /** Silence before each sentence after the first, in seconds at speed 1. */
  sentencePause: number
  autoRead: boolean
}

const STORAGE_KEY = "opencode.speech"

export const SPEECH_DEFAULTS: SpeechSettings = {
  url: "http://127.0.0.1:8880",
  model: "piper",
  voiceRu: "ru_RU-vosk-4",
  voiceEn: "en_US-ryan-high",
  speed: 1,
  expressiveness: null,
  rhythm: null,
  wordPause: null,
  sentencePause: 0.35,
  autoRead: false,
}

// Voices earlier builds defaulted to: saved settings that still hold them move to the current defaults.
const OLD_DEFAULTS: Partial<Record<keyof SpeechSettings, string | number>> = {
  speed: 0.85,
  voiceRu: "ru_RU-irina-medium",
  voiceEn: "en_US-lessac-medium",
}

// Piper's Russian voices, replaced by Vosk's speakers: a saved one moves to the default.
const RETIRED_RU = /^ru_RU-(dmitri|denis|ruslan|irina)-/

/** The speech server's model for a voice: Vosk's speakers are served as `vosk`, the rest by `s.model`. */
export function modelFor(voice: string, s: Pick<SpeechSettings, "model">): string {
  return voice.startsWith("ru_RU-vosk-") ? "vosk" : s.model
}

function load(): SpeechSettings {
  try {
    const raw = globalThis.localStorage?.getItem(STORAGE_KEY)
    if (!raw) return { ...SPEECH_DEFAULTS }
    const saved = JSON.parse(raw) as Partial<SpeechSettings>
    for (const [key, old] of Object.entries(OLD_DEFAULTS) as [keyof SpeechSettings, string | number][])
      if (saved[key] === old) delete saved[key]
    if (typeof saved.voiceRu === "string" && RETIRED_RU.test(saved.voiceRu)) delete saved.voiceRu
    return { ...SPEECH_DEFAULTS, ...saved }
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

/**
 * Sent to the model with each prompt while auto-read is on (not shown in the message): replies meant to be heard
 * read better as plain conversation than as markdown.
 */
export const SPOKEN_REPLY_INSTRUCTION = [
  "<system-reminder>",
  "The user listens to your replies through text-to-speech. Write the reply to them as natural spoken conversation:",
  "plain sentences in the user's language, no markdown headings, bullet lists, tables or bold, no emoji, and no raw",
  "URLs, file paths, command-line flags or code in the prose, and no symbols a speech engine would spell out (double",
  "dashes, slashes, arrows, underscores, backticks). Say numbers and symbols the way a person would say them aloud. Keep it",
  "concise. If code or a command is truly needed, put it in a fenced code block after the spoken part (it is not read",
  "aloud) and mention it in words. This changes only how you write, not what you do.",
  "</system-reminder>",
].join("\n")

/** Sent with every prompt: a reply in one language reads cleanly and is read aloud by one voice. */
export const SAME_LANGUAGE_INSTRUCTION = [
  "<system-reminder>",
  "Write the whole reply in the language of the user's latest message, and only that language; don't mix languages in",
  "one reply. Translate foreign titles and terms, or write foreign names in that language's script (in Russian: Канье",
  "Уэст, Бордс оф Канада), rather than leaving words in another language. Code, commands and file paths stay as they are.",
  "</system-reminder>",
].join("\n")

/** The instructions to append to a prompt's model text: the language rule always, spoken style while auto-read is on. */
export function spokenReplyInstruction() {
  return state.settings().autoRead
    ? `${SAME_LANGUAGE_INSTRUCTION}\n\n${SPOKEN_REPLY_INSTRUCTION}`
    : SAME_LANGUAGE_INSTRUCTION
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
    .replace(/`([^`\n]*)`/g, (_, code: string) => (isCodeLike(code) ? " " : code))
    .replace(/^[ \t]*#{1,6}[ \t]+/gm, "")
    .replace(/^[ \t]*>[ \t]?/gm, "")
    .replace(/^[ \t]*(?:[-*+]|\d+[.)])[ \t]+/gm, "")
    .replace(/^[ \t]*\|?[ \t:|-]+\|[ \t:|-]*$/gm, "")
    .replace(/\|/g, ", ")
    .replace(/(\*\*|__|\*|_|~~)(?=\S)([^\n]*?\S)\1/g, "$2")
    .replace(/^[ \t]*(?:-{3,}|\*{3,}|_{3,})[ \t]*$/gm, "")
    .split("\n")
    .map(unsymbol)
    .join("\n")
}

// Inline code that is a command, flag, path or expression rather than a word or name: said aloud it is
// a string of "dash dash", "slash" and "dot".
function isCodeLike(code: string) {
  return /(^|\s)--?\w|[\/\\=<>{}()\[\];$|&]|\.\w+\(|^\S+\.\w{1,5}$/.test(code.trim())
}

// The symbols a speech engine would spell out, in prose: flags lose their dashes, arrows become "to", a
// dash between words is a pause, and stray symbols and lone punctuation go.
function unsymbol(line: string) {
  return line
    .replace(/(^|\s)--?(?=[\p{L}\d])/gu, "$1")
    .replace(/\s*(?:->|=>|→)\s*/g, " to ")
    .replace(/\s+(?:-{1,3}|[—–])\s+/g, ", ")
    .replace(/-{2,}|[—–]/g, ", ")
    .replace(/(?<!\p{L})(and|и)\/(or|или)(?!\p{L})/giu, "$1 $2")
    .replace(/(\p{L})\/(?=\p{L})/gu, (_, a: string) => `${a} ${/[Ѐ-ӿ]/.test(a) ? "или" : "or"} `)
    .replace(/(\d)\/(?=\d)/g, "$1 of ")
    .replace(/\//g, " ")
    .replace(/[`#*_~^=<>{}[\]\\@$]+/g, " ")
    .replace(/\s+([.,;:!?]+)(?=\s|$)/g, "$1")
    .replace(/(^|\s)[.,;:!?/]+(?=\s|$)/g, "$1")
    .replace(/,(\s*,)+/g, ",")
    .replace(/[ \t]{2,}/g, " ")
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

let playedOne = false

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
    body: JSON.stringify({
      model: modelFor(voiceFor(text, s), s),
      voice: voiceFor(text, s),
      input: text,
      speed: s.speed,
      response_format: "wav",
      // teeny-api's extensions; left out, the voice keeps its own. Vosk takes noise_scale as its
      // noise level and has no counterpart for the other two.
      ...(s.expressiveness !== null && { noise_scale: s.expressiveness }),
      ...(s.rhythm !== null && { noise_w: s.rhythm }),
      ...(s.wordPause !== null && { word_pause: s.wordPause }),
    }),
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
        // A pause after each sentence, longer when speaking slower.
        source.start(audioContext().currentTime + (playedOne ? speechSettings().sentencePause / speechSettings().speed : 0))
        playedOne = true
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
  playedOne = false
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

// ---- Saving a reply ----

// Silence between sentences in a saved reply, in seconds.
const GAP = 0.25

type Wav = { fmt: Uint8Array; rate: number; blockAlign: number; data: Uint8Array }

function parseWav(bytes: Uint8Array): Wav {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const tag = (at: number) => String.fromCharCode(...bytes.subarray(at, at + 4))
  if (tag(0) !== "RIFF" || tag(8) !== "WAVE") throw new Error("speech server: not a WAV file")
  let fmt: Uint8Array | undefined
  let data: Uint8Array | undefined
  for (let at = 12; at + 8 <= bytes.length; ) {
    const size = view.getUint32(at + 4, true)
    const body = bytes.subarray(at + 8, Math.min(at + 8 + size, bytes.length))
    if (tag(at) === "fmt ") fmt = body
    if (tag(at) === "data") data = body
    at += 8 + size + (size & 1)
  }
  if (!fmt || !data) throw new Error("speech server: WAV without fmt or data")
  const f = new DataView(fmt.buffer, fmt.byteOffset, fmt.byteLength)
  return { fmt, rate: f.getUint32(4, true), blockAlign: f.getUint16(12, true), data }
}

/** Joins WAV clips of one format into one WAV, with a short silence between them. */
export function joinWavs(clips: Uint8Array[]): Uint8Array<ArrayBuffer> {
  const wavs = clips.map(parseWav)
  const first = wavs[0]
  if (!first) throw new Error("nothing to join")
  const same = (w: Wav) => w.fmt.length === first.fmt.length && w.fmt.every((b, i) => b === first.fmt[i])
  if (!wavs.every(same)) throw new Error("the voices' audio formats differ")
  const gap = Math.round(first.rate * GAP) * first.blockAlign
  const dataSize = wavs.reduce((n, w) => n + w.data.length, 0) + gap * (wavs.length - 1)
  const out = new Uint8Array(12 + 8 + first.fmt.length + 8 + dataSize)
  const view = new DataView(out.buffer)
  const put = (at: number, s: string) => [...s].forEach((c, i) => (out[at + i] = c.charCodeAt(0)))
  put(0, "RIFF")
  view.setUint32(4, out.length - 8, true)
  put(8, "WAVE")
  put(12, "fmt ")
  view.setUint32(16, first.fmt.length, true)
  out.set(first.fmt, 20)
  let at = 20 + first.fmt.length
  put(at, "data")
  view.setUint32(at + 4, dataSize, true)
  at += 8
  wavs.forEach((w, i) => {
    if (i > 0) at += gap // zeros: silence for PCM
    out.set(w.data, at)
    at += w.data.length
  })
  return out
}

/** Speaks a whole reply part and saves it as a WAV file. */
export async function downloadReply(markdown: string, name = "reply") {
  const list = sentences(speakableText(markdown))
  if (list.length === 0) return
  const clips = await Promise.all(list.map((text) => fetchClip(text).then((b) => b.arrayBuffer())))
  const wav = joinWavs(clips.map((b) => new Uint8Array(b)))
  const url = URL.createObjectURL(new Blob([wav], { type: "audio/wav" }))
  const link = document.createElement("a")
  link.href = url
  link.download = `${name}.wav`
  document.body.append(link)
  link.click()
  link.remove()
  setTimeout(() => URL.revokeObjectURL(url), 60_000)
}
