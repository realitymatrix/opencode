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

/** Read-aloud: the local speech server, a voice per language, speed and auto-read. */
const SpeechSection: Component = () => {
  const language = useLanguage()
  const text = (key: "url" | "voiceRu" | "voiceEn") => (
    <TextInput
      appearance="small"
      value={speechSettings()[key]}
      spellcheck={false}
      onChange={(e) => setSpeechSettings({ [key]: e.currentTarget.value.trim() } as Partial<SpeechSettings>)}
    />
  )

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
          {text("voiceRu")}
        </SettingsRow>
        <SettingsRow title={language.t("speech.settings.voiceEn")} description={language.t("speech.settings.voice.description")}>
          {text("voiceEn")}
        </SettingsRow>
        <SettingsRow title={language.t("speech.settings.speed.title")} description={language.t("speech.settings.speed.description")}>
          <Select
            options={["0.6", "0.7", "0.75", "0.85", "1", "1.25", "1.5", "2"]}
            current={String(speechSettings().speed)}
            label={(v) => `${v}×`}
            onSelect={(v) => v && setSpeechSettings({ speed: Number(v) })}
            placement="bottom-end"
            gutter={6}
          />
        </SettingsRow>
      </SettingsList>
    </div>
  )
}
