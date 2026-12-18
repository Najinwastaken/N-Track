"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const appWindow = window.__TAURI__.window.getCurrentWindow();

const DEFAULT_LANGUAGE = "en";
const SUPPORTED_LANGUAGES = Object.freeze(["ru", "ua", "en"]);
const LANGUAGE_STORAGE_KEY = "n-track-language";
const DOCUMENT_LANGUAGES = Object.freeze({ ru: "ru", ua: "uk", en: "en" });
const COPY_FEEDBACK_DURATION_MS = 900;
const TRANSLATIONS = Object.freeze({
  en: {
    languageLabel: "Interface language",
    nothingPlaying: "Nothing is playing",
    startPlayer: "Start a media player or play a track",
    sourcePaused: "Source is paused or empty",
    untitled: "Untitled",
    noSources: "No sources",
    searchingSources: "Searching for sources…",
    noActiveSources: "No active sources",
    stop: "STOP",
    start: "START",
    copy: "COPY",
    copied: "COPIED ✓",
    statuses: {
      playing: "Playing",
      paused: "Paused",
      stopped: "Stopped",
      changing: "Changing",
      opened: "Opened",
      closed: "Closed",
    },
  },
  ru: {
    languageLabel: "Язык интерфейса",
    nothingPlaying: "Ничего не играет",
    startPlayer: "Запустите плеер или включите трек",
    sourcePaused: "Источник на паузе или пуст",
    untitled: "Без названия",
    noSources: "Нет источников",
    searchingSources: "Поиск источников…",
    noActiveSources: "Нет активных источников",
    stop: "СТОП",
    start: "СТАРТ",
    copy: "КОПИРОВАТЬ",
    copied: "СКОПИРОВАНО ✓",
    statuses: {
      playing: "Играет",
      paused: "Пауза",
      stopped: "Остановлено",
      changing: "Переключение",
      opened: "Открыто",
      closed: "Закрыто",
    },
  },
  ua: {
    languageLabel: "Мова інтерфейсу",
    nothingPlaying: "Нічого не відтворюється",
    startPlayer: "Запустіть медіаплеєр або увімкніть трек",
    sourcePaused: "Джерело на паузі або порожнє",
    untitled: "Без назви",
    noSources: "Немає джерел",
    searchingSources: "Пошук джерел…",
    noActiveSources: "Немає активних джерел",
    stop: "СТОП",
    start: "СТАРТ",
    copy: "КОПІЮВАТИ",
    copied: "СКОПІЙОВАНО ✓",
    statuses: {
      playing: "Відтворюється",
      paused: "Пауза",
      stopped: "Зупинено",
      changing: "Перемикання",
      opened: "Відкрито",
      closed: "Закрито",
    },
  },
});

const element = (id) => document.getElementById(id);
const sourcePicker = element("source-picker");
const languagePicker = element("language-picker");
const languageButton = element("language-button");

let currentLanguage = DEFAULT_LANGUAGE;
let isMonitoring = true;
let currentPayload = null;
let pendingPayload = null;
let selectedAumid = null;
let sessions = [];
let sessionsLoaded = false;
let copyFeedbackActive = false;
let copyFeedbackTimer = null;

function reportError(message, error) {
  console.error(message, error);
}

function translations() {
  return TRANSLATIONS[currentLanguage];
}

function storedLanguage() {
  try {
    const language = localStorage.getItem(LANGUAGE_STORAGE_KEY);
    return SUPPORTED_LANGUAGES.includes(language) ? language : DEFAULT_LANGUAGE;
  } catch {
    return DEFAULT_LANGUAGE;
  }
}

function formatTrack(payload) {
  if (!payload?.has_track) {
    return "";
  }

  return payload.artist ? `${payload.artist} — ${payload.title}` : payload.title;
}

function formatSourceStatus(name, status) {
  const statusLabel = translations().statuses[status];
  return statusLabel ? `${name} · ${statusLabel}` : name;
}

function setStatusDot(id, status) {
  element(id).className = `status-dot ${status || ""}`.trim();
}

function renderCover(thumbnail) {
  const cover = element("track-cover");
  cover.style.backgroundImage = thumbnail ? `url("${thumbnail}")` : "";
  cover.textContent = thumbnail ? "" : "🎵";
}

function updatePickerField() {
  const selectedSession = sessions.find((session) => session.aumid === selectedAumid);

  if (selectedSession) {
    element("source-picker-label").textContent = selectedSession.name;
    setStatusDot("source-picker-dot", selectedSession.status);
    return;
  }

  if (currentPayload?.source_name) {
    element("source-picker-label").textContent = currentPayload.source_name;
    setStatusDot("source-picker-dot", currentPayload.status);
    return;
  }

  element("source-picker-label").textContent = sessionsLoaded
    ? translations().noSources
    : translations().searchingSources;
  setStatusDot("source-picker-dot");
}

function renderTrack(payload) {
  currentPayload = payload;
  selectedAumid = payload.aumid || null;
  updatePickerField();

  const title = element("track-title");
  const artist = element("track-artist");
  const text = translations();

  if (!payload.has_track) {
    title.textContent = text.nothingPlaying;
    title.title = "";
    artist.textContent = payload.source_name ? text.sourcePaused : text.startPlayer;
    artist.title = "";
    element("source-name").textContent = payload.source_name || "—";
    setStatusDot("track-status-dot", payload.status);
    renderCover(null);
    return;
  }

  title.textContent = payload.title || text.untitled;
  title.title = payload.title || "";
  artist.textContent = payload.artist || payload.album || "";
  artist.title = payload.artist || "";
  element("source-name").textContent = formatSourceStatus(
    payload.source_name || "—",
    payload.status,
  );
  setStatusDot("track-status-dot", payload.status);
  renderCover(payload.thumbnail);
}

function closeSourcePicker() {
  sourcePicker.classList.remove("open");
}

function renderSourcePanel() {
  const panel = element("source-picker-panel");
  panel.replaceChildren();

  if (sessions.length === 0) {
    const emptyMessage = document.createElement("div");
    emptyMessage.className = "picker-empty";
    emptyMessage.textContent = translations().noActiveSources;
    panel.appendChild(emptyMessage);
    return;
  }

  for (const session of sessions) {
    const item = document.createElement("div");
    item.className = session.aumid === selectedAumid
      ? "picker-item selected"
      : "picker-item";

    const statusDot = document.createElement("span");
    statusDot.className = `status-dot ${session.status}`.trim();

    const name = document.createElement("span");
    name.className = "picker-item-name";
    name.textContent = formatSourceStatus(session.name, session.status);

    item.append(statusDot, name);

    if (session.aumid === selectedAumid) {
      const check = document.createElement("span");
      check.className = "picker-item-check";
      check.textContent = "✔";
      item.appendChild(check);
    }

    item.addEventListener("click", () => {
      selectedAumid = session.aumid;
      updatePickerField();
      closeSourcePicker();
      invoke("set_source", { aumid: session.aumid }).catch((error) => {
        reportError("Failed to select the media source:", error);
      });
    });

    panel.appendChild(item);
  }
}

async function refreshSessions() {
  try {
    sessions = await invoke("list_sessions");
  } catch (error) {
    reportError("Failed to list media sessions:", error);
  } finally {
    sessionsLoaded = true;
    updatePickerField();
  }
}

async function openSourcePicker() {
  closeLanguagePicker();
  await refreshSessions();
  renderSourcePanel();
  sourcePicker.classList.add("open");
}

function updateLanguageOptions() {
  document.querySelectorAll(".language-option").forEach((option) => {
    const isSelected = option.dataset.language === currentLanguage;
    option.classList.toggle("selected", isSelected);
    option.setAttribute("aria-selected", String(isSelected));
  });
}

function applyLanguage(language, persist = true) {
  currentLanguage = SUPPORTED_LANGUAGES.includes(language) ? language : DEFAULT_LANGUAGE;

  const text = translations();
  document.documentElement.lang = DOCUMENT_LANGUAGES[currentLanguage];
  element("language-code").textContent = currentLanguage.toUpperCase();
  languageButton.title = text.languageLabel;
  languageButton.setAttribute("aria-label", text.languageLabel);
  element("language-menu").setAttribute("aria-label", text.languageLabel);
  element("toggle-monitoring").textContent = isMonitoring ? text.stop : text.start;
  element("copy-track").textContent = copyFeedbackActive ? text.copied : text.copy;

  if (currentPayload) {
    renderTrack(currentPayload);
  } else {
    element("track-title").textContent = text.nothingPlaying;
    element("track-artist").textContent = text.startPlayer;
    updatePickerField();
  }

  if (sourcePicker.classList.contains("open")) {
    renderSourcePanel();
  }

  updateLanguageOptions();

  if (persist) {
    try {
      localStorage.setItem(LANGUAGE_STORAGE_KEY, currentLanguage);
    } catch {
      // The selected language still applies for the current session.
    }
  }
}

function closeLanguagePicker() {
  languagePicker.classList.remove("open");
  languageButton.setAttribute("aria-expanded", "false");
}

function openLanguagePicker() {
  closeSourcePicker();
  languagePicker.classList.add("open");
  languageButton.setAttribute("aria-expanded", "true");
}

element("minimize-window").addEventListener("click", () => appWindow.minimize());
element("close-window").addEventListener("click", () => appWindow.close());

element("source-picker-field").addEventListener("click", () => {
  if (sourcePicker.classList.contains("open")) {
    closeSourcePicker();
  } else {
    openSourcePicker();
  }
});

languageButton.addEventListener("click", () => {
  if (languagePicker.classList.contains("open")) {
    closeLanguagePicker();
  } else {
    openLanguagePicker();
  }
});

document.querySelectorAll(".language-option").forEach((option) => {
  option.addEventListener("click", () => {
    applyLanguage(option.dataset.language);
    closeLanguagePicker();
  });
});

document.addEventListener("click", (event) => {
  if (!sourcePicker.contains(event.target)) {
    closeSourcePicker();
  }
  if (!languagePicker.contains(event.target)) {
    closeLanguagePicker();
  }
});

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    closeSourcePicker();
    closeLanguagePicker();
  }
});

listen("sessions-update", (event) => {
  sessions = event.payload;
  sessionsLoaded = true;
  updatePickerField();
  if (sourcePicker.classList.contains("open")) {
    renderSourcePanel();
  }
}).catch((error) => reportError("Failed to subscribe to session updates:", error));

listen("track-update", (event) => {
  if (isMonitoring) {
    renderTrack(event.payload);
  } else {
    pendingPayload = event.payload;
  }
}).catch((error) => reportError("Failed to subscribe to track updates:", error));

element("toggle-monitoring").addEventListener("click", () => {
  isMonitoring = !isMonitoring;

  const button = element("toggle-monitoring");
  button.textContent = isMonitoring ? translations().stop : translations().start;
  button.classList.toggle("stopped", !isMonitoring);

  invoke("set_running", { running: isMonitoring }).catch((error) => {
    reportError("Failed to change the monitoring state:", error);
  });

  if (isMonitoring) {
    if (pendingPayload) {
      renderTrack(pendingPayload);
      pendingPayload = null;
    }

    invoke("request_refresh").catch((error) => {
      reportError("Failed to refresh the current track:", error);
    });
  }
});

element("copy-track").addEventListener("click", async () => {
  const text = formatTrack(currentPayload);
  if (!text) {
    return;
  }

  try {
    await invoke("copy_text", { text });

    const button = element("copy-track");
    copyFeedbackActive = true;
    button.classList.add("copied");
    button.textContent = translations().copied;

    clearTimeout(copyFeedbackTimer);
    copyFeedbackTimer = setTimeout(() => {
      copyFeedbackActive = false;
      button.classList.remove("copied");
      button.textContent = translations().copy;
    }, COPY_FEEDBACK_DURATION_MS);
  } catch (error) {
    reportError("Failed to copy the current track:", error);
  }
});

applyLanguage(storedLanguage(), false);
refreshSessions();
invoke("request_refresh").catch((error) => {
  reportError("Failed to request the initial track:", error);
});
