import { Show, type Component } from "solid-js"
import { Switch } from "@opencode/ui/switch"
import { Select } from "@opencode/ui/select"
import { useLanguage } from "@/runtime/i18n/language"
import { SettingsList } from "@/settings/list"
import { useSettings } from "@/settings/model"
import { SettingsRow } from "@/settings/row"
import { TextInput } from "@opencode/ui/text-input"
import { setSpeechSettings, speechSettings, type SpeechSettings } from "@opencode/session-ui/speech"
import "@/settings/settings.css"

export const experimentalSettingsAvailable = true

export const SettingsExperimental: Component = () => {
  const language = useLanguage()
  const settings = useSettings()

  return (
    <>
      <div class="settings-tab-header">
        <div class="settings-tab-header-row">
          <div class="flex flex-col gap-1">
            <h2 class="settings-tab-title">{language.t("settings.tab.experimental")}</h2>
            <span class="text-11-regular text-v2-text-text-muted">
              {language.t("settings.experimental.description")}
            </span>
          </div>
        </div>
      </div>

      <div class="settings-tab-body">
        <div class="settings-section">
          <SettingsList>
            <SettingsRow
              title={language.t("settings.experimental.row.tabGroups.title")}
              description={language.t("settings.experimental.row.tabGroups.description")}
            >
              <div data-action="settings-tab-groups">
                <Switch
                  checked={settings.general.tabGroups()}
                  onChange={(checked) => settings.general.setTabGroups(checked)}
                  hideLabel
                >
                  {language.t("settings.experimental.row.tabGroups.title")}
                </Switch>
              </div>
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.experimental.row.sidebarOrganize.title")}
              description={language.t("settings.experimental.row.sidebarOrganize.description")}
            >
              <Select
                data-action="settings-sidebar-organize"
                options={settings.general.sidebarOrganizeOptions}
                current={settings.general.sidebarOrganize()}
                label={(mode) => language.t(`settings.experimental.sidebarOrganize.${mode}`)}
                onSelect={(mode) => mode && settings.general.setSidebarOrganize(mode)}
                placement="bottom-end"
                gutter={6}
              />
            </SettingsRow>
            <SettingsRow
              title={language.t("settings.experimental.row.newTimeline.title")}
              description={language.t("settings.experimental.row.newTimeline.description")}
            >
              <div data-action="settings-new-timeline">
                <Switch
                  checked={settings.general.newTimeline()}
                  onChange={(checked) => settings.general.setNewTimeline(checked)}
                  hideLabel
                >
                  {language.t("settings.experimental.row.newTimeline.title")}
                </Switch>
              </div>
            </SettingsRow>
            <Show when={settings.general.questionComposerAvailable}>
              <SettingsRow
                title={language.t("settings.experimental.row.questionComposer.title")}
                description={language.t("settings.experimental.row.questionComposer.description")}
              >
                <div data-action="settings-question-composer">
                  <Switch
                    checked={settings.general.questionComposer()}
                    onChange={(checked) => settings.general.setQuestionComposer(checked)}
                    hideLabel
                  >
                    {language.t("settings.experimental.row.questionComposer.title")}
                  </Switch>
                </div>
              </SettingsRow>
            </Show>
          </SettingsList>
        </div>
        <SpeechSection />
      </div>
    </>
  )
}

// The voices serve.sh loads into the local speech server.
// Vosk's five speakers: 3 and 4 are male, 0 to 2 female.
const RU_VOICES = ["ru_RU-vosk-4", "ru_RU-vosk-3", "ru_RU-vosk-0", "ru_RU-vosk-1", "ru_RU-vosk-2"]
const MALE_VOSK = new Set(["ru_RU-vosk-3", "ru_RU-vosk-4"])
const EN_VOICES = [
  "en_US-ryan-high",
  "en_US-lessac-high",
  "en_US-ljspeech-high",
  "en_GB-cori-high",
  "en_US-lessac-medium",
  "en_US-amy-medium",
  "en_US-joe-medium",
  "en_GB-alan-medium",
  "en_GB-alba-medium",
]

/** Read-aloud: the local speech server, a voice per language, speed and auto-read. */
const SpeechSection: Component = () => {
  const language = useLanguage()
  const text = (key: "url") => (
    <TextInput
      appearance="small"
      value={speechSettings()[key]}
      spellcheck={false}
      onChange={(e) => setSpeechSettings({ [key]: e.currentTarget.value.trim() } as Partial<SpeechSettings>)}
    />
  )
  // The voices the local speech server loads; a voice saved from elsewhere stays listed.
  const voice = (key: "voiceRu" | "voiceEn", known: string[]) => (
    <Select
      options={known.includes(speechSettings()[key]) ? known : [...known, speechSettings()[key]]}
      current={speechSettings()[key]}
      label={(v) => {
        const vosk = /^ru_RU-vosk-(\d+)$/.exec(v)
        if (!vosk) return v
        const voice = MALE_VOSK.has(v) ? language.t("speech.settings.voiceMale") : language.t("speech.settings.voiceFemale")
        return `Vosk ${vosk[1]} · ${voice}`
      }}
      onSelect={(v) => v && setSpeechSettings({ [key]: v } as Partial<SpeechSettings>)}
      placement="bottom-end"
      gutter={6}
    />
  )

  // A number setting picked from a list; "default" stands for null (the voice's own).
  const pick = (
    key: "expressiveness" | "rhythm" | "wordPause" | "sentencePause",
    options: string[],
    label: (v: string) => string,
  ) => (
    <Select
      options={options}
      current={speechSettings()[key] === null ? "default" : String(speechSettings()[key])}
      label={(v) => (v === "default" ? language.t("speech.settings.voiceDefault") : label(v))}
      onSelect={(v) => v && setSpeechSettings({ [key]: v === "default" ? null : Number(v) } as Partial<SpeechSettings>)}
      placement="bottom-end"
      gutter={6}
    />
  )
  const seconds = (v: string) => `${v} ${language.t("speech.settings.seconds")}`

  return (
    <div class="settings-section">
      <h3 class="settings-section-title">{language.t("speech.settings.title")}</h3>
      <SettingsList>
        <SettingsRow title={language.t("speech.autoRead.title")} description={language.t("speech.autoRead.description")}>
          <div data-action="settings-speech-auto-read">
            <Switch
              checked={speechSettings().autoRead}
              onChange={(checked) => setSpeechSettings({ autoRead: checked })}
              hideLabel
            >
              {language.t("speech.autoRead.title")}
            </Switch>
          </div>
        </SettingsRow>
        <SettingsRow title={language.t("speech.settings.url.title")} description={language.t("speech.settings.url.description")}>
          {text("url")}
        </SettingsRow>
        <SettingsRow title={language.t("speech.settings.voiceRu")} description={language.t("speech.settings.voice.description")}>
          {voice("voiceRu", RU_VOICES)}
        </SettingsRow>
        <SettingsRow title={language.t("speech.settings.voiceEn")} description={language.t("speech.settings.voice.description")}>
          {voice("voiceEn", EN_VOICES)}
        </SettingsRow>
        <SettingsRow title={language.t("speech.settings.speed.title")} description={language.t("speech.settings.speed.description")}>
          <Select
            options={["0.75", "1", "1.25", "1.5", "2"]}
            current={String(speechSettings().speed)}
            label={(v) => `${v}×`}
            onSelect={(v) => v && setSpeechSettings({ speed: Number(v) })}
            placement="bottom-end"
            gutter={6}
          />
        </SettingsRow>
        <SettingsRow title={language.t("speech.settings.expressiveness.title")} description={language.t("speech.settings.expressiveness.description")}>
          {pick("expressiveness", ["default", "0.2", "0.4", "0.667", "0.8", "1"], (v) => v)}
        </SettingsRow>
        <SettingsRow title={language.t("speech.settings.rhythm.title")} description={language.t("speech.settings.rhythm.description")}>
          {pick("rhythm", ["default", "0.2", "0.5", "0.8", "1", "1.3"], (v) => v)}
        </SettingsRow>
        <SettingsRow title={language.t("speech.settings.wordPause.title")} description={language.t("speech.settings.wordPause.description")}>
          {pick("wordPause", ["default", "0", "0.05", "0.1", "0.2", "0.3"], seconds)}
        </SettingsRow>
        <SettingsRow title={language.t("speech.settings.sentencePause.title")} description={language.t("speech.settings.sentencePause.description")}>
          {pick("sentencePause", ["0", "0.2", "0.35", "0.5", "0.8", "1.2"], seconds)}
        </SettingsRow>
      </SettingsList>
    </div>
  )
}
