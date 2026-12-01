import { createSignal } from "solid-js"

// The prompt the last reply suggested sending next. The empty composer shows it greyed out, and Tab makes it real text.
const [nextPromptSuggestion, setNextPromptSuggestion] = createSignal<string | undefined>()

export { nextPromptSuggestion, setNextPromptSuggestion }
