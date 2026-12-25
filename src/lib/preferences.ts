import type { TranscriptionLanguage } from "./contracts";

export const TRANSCRIPTION_LANGUAGES: Array<{ id: TranscriptionLanguage; label: string }> = [
  { id: "auto", label: "Auto detect" },
  { id: "en", label: "English" },
  { id: "es", label: "Spanish" },
  { id: "fr", label: "French" },
  { id: "de", label: "German" },
  { id: "pt", label: "Portuguese" },
  { id: "it", label: "Italian" },
  { id: "hi", label: "Hindi" },
  { id: "ja", label: "Japanese" },
  { id: "zh", label: "Chinese" },
  { id: "ko", label: "Korean" },
  { id: "ru", label: "Russian" },
  { id: "ar", label: "Arabic" },
];

const STORAGE_KEY = "sonder-tide.transcriptionLanguage";

export function loadTranscriptionLanguage(): TranscriptionLanguage {
  try {
    const stored = window.localStorage.getItem(STORAGE_KEY);
    if (TRANSCRIPTION_LANGUAGES.some((item) => item.id === stored)) {
      return stored as TranscriptionLanguage;
    }
  } catch {
    // Storage can be unavailable in hardened WebViews; fall back to auto.
  }
  return "auto";
}

export function saveTranscriptionLanguage(language: TranscriptionLanguage) {
  try {
    window.localStorage.setItem(STORAGE_KEY, language);
  } catch {
    // Best effort only.
  }
}
