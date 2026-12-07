import { describe, expect, test } from "bun:test"
import { repeatTracker, resultHash, stableKey } from "../src/tool"

describe("doom loop guard", () => {
  test("stableKey ignores key order", () => {
    expect(stableKey({ b: 1, a: { d: [1, 2], c: "x" } })).toBe(stableKey({ a: { c: "x", d: [1, 2] }, b: 1 }))
    expect(stableKey({ a: 1 })).not.toBe(stableKey({ a: 2 }))
    expect(stableKey(undefined)).toBe("null")
    expect(resultHash([{ type: "text", text: "a" }])).toBe(resultHash([{ text: "a", type: "text" }]))
  })

  test("the same call with the same result twice makes the third a loop", () => {
    const repeats = repeatTracker()
    expect(repeats.looping("s", "ls")).toBe(0)
    repeats.record("s", "c1", "ls", "r")
    expect(repeats.looping("s", "ls")).toBe(0)
    repeats.record("s", "c2", "ls", "r")
    expect(repeats.looping("s", "ls")).toBe(2)
    expect(repeats.looping("other", "ls")).toBe(0)
  })

  test("a repeat whose result changed is not a loop", () => {
    const repeats = repeatTracker()
    repeats.record("s", "c1", "bun test", "3 fail")
    repeats.record("s", "c2", "bun test", "1 fail")
    expect(repeats.looping("s", "bun test")).toBe(0)
  })

  test("interleaved repeats count, and old calls fall out of the window", () => {
    const repeats = repeatTracker(4)
    repeats.record("s", "c1", "a", "r")
    repeats.record("s", "c2", "b", "r")
    repeats.record("s", "c3", "a", "r")
    expect(repeats.looping("s", "a")).toBe(2)
    for (const call of ["c4", "c5", "c6"]) repeats.record("s", call, call, "r")
    expect(repeats.looping("s", "a")).toBe(0)
  })

  test("a call run again under its own ID counts once", () => {
    const repeats = repeatTracker()
    repeats.record("s", "c1", "ls", "r")
    repeats.record("s", "c1", "ls", "r")
    expect(repeats.looping("s", "ls")).toBe(0)
  })

  test("forget lets an allowed call start counting again", () => {
    const repeats = repeatTracker()
    repeats.record("s", "c1", "ls", "r")
    repeats.record("s", "c2", "ls", "r")
    repeats.forget("s", "ls")
    expect(repeats.looping("s", "ls")).toBe(0)
  })
})
