import { Show } from "solid-js"
import { Button } from "@opencode/ui/button"
import { Tooltip } from "@opencode/ui/tooltip"
import { setSpeechSettings, speakingPart, speechSettings, stopSpeaking } from "@opencode/session-ui/speech"
import { useLanguage } from "@/runtime/i18n/language"

/** Under the composer: auto-read on or off, and Stop while a reply is being read. */
export function ReadAloudBar() {
  const language = useLanguage()
  const on = () => speechSettings().autoRead

  return (
    <div class="read-aloud-bar" data-action="read-aloud-bar">
      <Show when={speakingPart()}>
        <Button size="small" variant="ghost-muted" icon="stop" onMouseDown={(e: MouseEvent) => e.preventDefault()} onClick={stopSpeaking}>
          {language.t("speech.stop")}
        </Button>
      </Show>
      <Tooltip placement="top" value={language.t("speech.autoRead.description")}>
        <Button
          size="small"
          variant={on() ? "outline" : "ghost-muted"}
          icon="outline-audio"
          aria-pressed={on()}
          onMouseDown={(e: MouseEvent) => e.preventDefault()}
          onClick={() => setSpeechSettings({ autoRead: !on() })}
        >
          {language.t(on() ? "speech.autoRead.on" : "speech.autoRead.off")}
        </Button>
      </Tooltip>
    </div>
  )
}
