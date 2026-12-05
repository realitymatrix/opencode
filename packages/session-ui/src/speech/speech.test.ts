import { describe, expect, test } from "bun:test"
import { SPEECH_DEFAULTS, sentences, speakableText, voiceFor } from "./speech"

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
