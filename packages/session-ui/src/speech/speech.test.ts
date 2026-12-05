import { describe, expect, test } from "bun:test"
import {
  SAME_LANGUAGE_INSTRUCTION,
  SPEECH_DEFAULTS,
  SPOKEN_REPLY_INSTRUCTION,
  joinWavs,
  modelFor,
  sentences,
  setSpeechSettings,
  speakableText,
  spokenReplyInstruction,
  voiceFor,
} from "./speech"

describe("speakableText", () => {
  test("drops code blocks, the Next line and markdown symbols", () => {
    const md = [
      "## Result",
      "",
      "The **build** passed, see [the log](https://example.com/log).",
      "",
      "```ts",
      "const x = 1",
      "```",
      "",
      "- Run `bun test` again.",
      "",
      "**Next:** deploy it",
    ].join("\n")
    expect(sentences(speakableText(md))).toEqual(["Result", "The build passed, see the log.", "Run bun test again."])
  })

  test("drops an unclosed code block while it streams", () => {
    expect(sentences(speakableText("Here it is:\n```py\nprint(1)\n"))).toEqual(["Here it is:"])
  })

  test("keeps a table's cells as words", () => {
    const md = "| Name | Size |\n| --- | --- |\n| piper | 63 MB |"
    expect(sentences(speakableText(md)).join(" ")).toContain("piper")
    expect(speakableText(md)).not.toContain("---")
  })
})

describe("sentences", () => {
  test("splits at sentence ends and lines, skipping empty ones", () => {
    expect(sentences("Привет! Как дела? Хорошо.\n\nNext one… done")).toEqual([
      "Привет!",
      "Как дела?",
      "Хорошо.",
      "Next one…",
      "done",
    ])
  })
})

test("splits a very long sentence at commas", () => {
  const long = Array.from({ length: 30 }, (_, i) => `part ${i} of the list`).join(", ") + "."
  const got = sentences(long)
  expect(got.length).toBe(30)
  expect(got.every((s) => s.length < 250)).toBe(true)
})

describe("voiceFor", () => {
  test("Cyrillic goes to the Russian voice", () => {
    expect(voiceFor("Сервер работает.", SPEECH_DEFAULTS)).toBe(SPEECH_DEFAULTS.voiceRu)
    expect(voiceFor("The server runs.", SPEECH_DEFAULTS)).toBe(SPEECH_DEFAULTS.voiceEn)
  })
})

function wav(samples: number[], rate = 22050) {
  const out = new Uint8Array(44 + samples.length * 2)
  const v = new DataView(out.buffer)
  const put = (at: number, s: string) => [...s].forEach((c, i) => (out[at + i] = c.charCodeAt(0)))
  put(0, "RIFF")
  v.setUint32(4, out.length - 8, true)
  put(8, "WAVE")
  put(12, "fmt ")
  v.setUint32(16, 16, true)
  v.setUint16(20, 1, true)
  v.setUint16(22, 1, true)
  v.setUint32(24, rate, true)
  v.setUint32(28, rate * 2, true)
  v.setUint16(32, 2, true)
  v.setUint16(34, 16, true)
  put(36, "data")
  v.setUint32(40, samples.length * 2, true)
  samples.forEach((s, i) => v.setInt16(44 + i * 2, s, true))
  return out
}

describe("joinWavs", () => {
  test("concatenates the data with a quarter second of silence between clips", () => {
    const out = joinWavs([wav([1, 2]), wav([3])])
    const v = new DataView(out.buffer)
    const gap = Math.round(22050 * 0.25)
    expect(v.getUint32(40, true)).toBe((3 + gap) * 2)
    expect(v.getUint32(4, true)).toBe(out.length - 8)
    expect(v.getInt16(44, true)).toBe(1)
    expect(v.getInt16(46, true)).toBe(2)
    expect(v.getInt16(48, true)).toBe(0)
    expect(v.getInt16(48 + gap * 2, true)).toBe(3)
  })

  test("refuses clips of different formats", () => {
    expect(() => joinWavs([wav([1]), wav([1], 16000)])).toThrow()
  })
})

test("the language rule always goes, the spoken style only with auto-read", () => {
  setSpeechSettings({ autoRead: false })
  expect(spokenReplyInstruction()).toBe(SAME_LANGUAGE_INSTRUCTION)
  setSpeechSettings({ autoRead: true })
  expect(spokenReplyInstruction()).toContain(SAME_LANGUAGE_INSTRUCTION)
  expect(spokenReplyInstruction()).toContain(SPOKEN_REPLY_INSTRUCTION)
  setSpeechSettings({ autoRead: false })
})

test("male voices are the defaults", () => {
  expect(SPEECH_DEFAULTS.voiceRu).toBe("ru_RU-vosk-4") // Vosk speaker 4, male
  expect(SPEECH_DEFAULTS.voiceEn).toBe("en_US-ryan-high")
  expect(SPEECH_DEFAULTS.speed).toBe(1)
})

describe("symbols a voice would spell out", () => {
  test("drops command-like inline code and keeps plain names", () => {
    expect(speakableText("Run `nsh init my-app --template ts`, then open `Settings`.")).toBe("Run, then open Settings.")
  })

  test("flags, double dashes and arrows in prose", () => {
    expect(speakableText("Use --release -- it is faster -> done.")).toBe("Use release, it is faster to done.")
  })

  test("lone punctuation and stray symbols go", () => {
    expect(speakableText("It works . Really * fine ~ ok")).toBe("It works. Really fine ok")
  })
})

test("slashes are read as words, not spelled out", () => {
  expect(speakableText("Use it and/or keep it, read/write access, step 2/3.")).toBe(
    "Use it and or keep it, read or write access, step 2 of 3.",
  )
  expect(speakableText("Чтение/запись и/или нет.")).toBe("Чтение или запись и или нет.")
})

describe("modelFor", () => {
  test("routes Vosk speakers to the vosk model and the rest to the setting", () => {
    expect(modelFor("ru_RU-vosk-4", { model: "piper" })).toBe("vosk")
    expect(modelFor("en_US-ryan-high", { model: "piper" })).toBe("piper")
    expect(SPEECH_DEFAULTS.voiceRu).toBe("ru_RU-vosk-4")
  })
})
