import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";

const controlsWidth = 92;

async function measure() {
  const appWindow = getCurrentWindow();
  const [fullscreen, size, scale] = await Promise.all([
    appWindow.isFullscreen(),
    appWindow.innerSize(),
    appWindow.scaleFactor(),
  ]);
  if (fullscreen) return 0;
  // WKWebView reports `outerWidth` as 0, so the page zoom comes from Tauri's size.
  const zoom = size.width / scale / window.innerWidth;
  return Math.round(controlsWidth / zoom);
}

/**
 * The CSS pixels to leave free, from the window's left edge, for the macOS
 * close, minimize and zoom buttons. They float over the header, keep their size
 * when the page zooms, and hide in full screen.
 */
export function useWindowControls() {
  const [width, setWidth] = useState(controlsWidth);

  useEffect(() => {
    let latest = 0;
    const check = () => {
      const mine = ++latest;
      measure()
        .then((next) => {
          if (mine === latest) setWidth(next);
        })
        .catch(() => {});
    };
    check();
    window.addEventListener("resize", check);
    // Full screen ends after the page's own last `resize`, and only Tauri tells.
    const listening = getCurrentWindow().onResized(check);
    return () => {
      latest = -1;
      window.removeEventListener("resize", check);
      void listening.then((stop) => stop());
    };
  }, []);

  return width;
}
