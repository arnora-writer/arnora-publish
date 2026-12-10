import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { loadAppInfo } from "./appInfo";

const mockedInvoke = vi.mocked(invoke);

describe("loadAppInfo", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("returns what the backend reports", async () => {
    mockedInvoke.mockResolvedValue({ name: "Arnora Publish", version: "0.1.0" });
    await expect(loadAppInfo()).resolves.toEqual({ name: "Arnora Publish", version: "0.1.0" });
    expect(mockedInvoke).toHaveBeenCalledWith("app_info");
  });

  it("returns null instead of throwing when the backend fails", async () => {
    const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
    mockedInvoke.mockRejectedValue("no backend");
    await expect(loadAppInfo()).resolves.toBeNull();
    expect(quiet).toHaveBeenCalled();
    quiet.mockRestore();
  });
});
