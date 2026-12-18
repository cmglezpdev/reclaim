import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyTheme, storedTheme } from "./lib/theme";
import "./index.css";

// `applyTheme` sets the app's appearance, and the webview's color scheme
// follows it. Until it does, the scheme is the system's, so the first paint
// takes the saved choice directly.
const theme = storedTheme();
const darkScheme = window.matchMedia("(prefers-color-scheme: dark)");
const applyScheme = () =>
  document.documentElement.classList.toggle("dark", darkScheme.matches);
document.documentElement.classList.toggle(
  "dark",
  theme === "system" ? darkScheme.matches : theme === "dark",
);
darkScheme.addEventListener("change", applyScheme);
void applyTheme(theme);

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
