/**
 * Native full screen for the app window, used by the expanded book preview.
 * Needs `core:window:allow-set-fullscreen` in `src-tauri/capabilities/default.json`.
 */
import { getCurrentWindow } from "@tauri-apps/api/window";

export async function setFullScreen(on: boolean): Promise<void> {
  await getCurrentWindow().setFullscreen(on);
}
