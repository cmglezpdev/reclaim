import { getCurrentWindow } from "@tauri-apps/api/window";
import { type LucideIcon, MonitorIcon, MoonIcon, SunIcon } from "lucide-react";

export const themes = {
  light: { label: "Light", icon: SunIcon },
  dark: { label: "Dark", icon: MoonIcon },
  system: { label: "System", icon: MonitorIcon },
} satisfies Record<string, { label: string; icon: LucideIcon }>;

export type Theme = keyof typeof themes;

const storageKey = "reclaim.theme";

export function storedTheme(): Theme {
  const value = localStorage.getItem(storageKey);
  return value !== null && Object.keys(themes).includes(value)
    ? (value as Theme)
    : "system";
}

/** The webview's `prefers-color-scheme` follows the macOS appearance, so the listener in `main.tsx` toggles `.dark`. */
export function applyTheme(theme: Theme) {
  return getCurrentWindow().setTheme(theme === "system" ? null : theme);
}

export function chooseTheme(theme: Theme) {
  localStorage.setItem(storageKey, theme);
  return applyTheme(theme);
}
