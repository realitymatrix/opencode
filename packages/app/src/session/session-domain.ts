import type { SessionMessageInfo, SessionMessageUser } from "@opencode/client/promise"

export function selectSessionUserMessages(messages: SessionMessageInfo[]) {
  return messages.filter((message): message is SessionMessageUser => message.type === "user")
}

/**
 * The latest prompt, unless the model has already answered it with text or a tool call, or something else has run
 * since: a shell command, a compaction and a synthetic prompt each start a run of their own.
 */
export function selectUnansweredPrompt(messages: SessionMessageInfo[]) {
  const index = messages.findLastIndex((message) => message.type === "user")
  const message = messages[index]

  if (message?.type !== "user") return

  const answered = messages.slice(index + 1).some((item) => {
    if (item.type === "shell" || item.type === "compaction" || item.type === "synthetic") return true

    return (
      item.type === "assistant" &&
      item.content.some((part) => part.type === "tool" || (part.type === "text" && part.text.trim() !== ""))
    )
  })

  return answered ? undefined : message
}

export function selectVisibleSessionUserMessages(messages: SessionMessageUser[], revertMessageID?: string) {
  if (!revertMessageID) return messages

  return messages.filter((message) => message.id < revertMessageID)
}

const NEXT_LINE = /^\s*[*_]*Next:?[*_]*:?[*_]*\s+(.+?)\s*$/gim

/**
 * The prompt the model suggested sending next: the last "Next: ..." line of the newest assistant reply, if that reply
 * is the end of the session so far. The idle marker that closes a run does not count as a message here.
 */
export function selectSuggestedNextPrompt(messages: SessionMessageInfo[]) {
  const message = messages.findLast((item) => item.type !== "idle")

  if (message?.type !== "assistant") return

  const text = message.content.flatMap((part) => (part.type === "text" ? [part.text] : [])).join("\n")
  const suggestion = [...text.matchAll(NEXT_LINE)].at(-1)?.[1]?.replace(/[*_`]+$/, "").trim().replace(/^<(.+)>$/, "$1").trim()

  return suggestion ? { messageID: message.id, text: suggestion } : undefined
}
