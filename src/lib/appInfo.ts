import { invoke } from "@tauri-apps/api/core";

/** What the Rust side reports about itself. Mirrors `commands::AppInfo`. */
export interface AppInfo {
  name: string;
  version: string;
}

/**
 * Ask the backend for the app's name and version.
 *
 * Every `invoke` needs its own error handling, because a Rust `Err` arrives as a rejected
 * promise. This one never throws: it returns `null` and the caller shows a fallback.
 */
export async function loadAppInfo(): Promise<AppInfo | null> {
  try {
    return await invoke<AppInfo>("app_info");
  } catch (error) {
    console.error("app_info failed", error);
    return null;
  }
}
