import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import App from "./App.svelte";

const mockedInvoke = vi.mocked(invoke);

describe("App start screen", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("names the app and shows the backend's version", async () => {
    mockedInvoke.mockResolvedValue({ name: "Arnora Publish", version: "0.1.0" });
    render(App);
    expect(screen.getByRole("heading", { name: "Arnora Publish" })).toBeTruthy();
    expect(await screen.findByText("Version 0.1.0")).toBeTruthy();
  });

  it("says so when the backend can't be reached", async () => {
    const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
    mockedInvoke.mockRejectedValue("no backend");
    render(App);
    expect(await screen.findByText("Couldn't reach the app backend.")).toBeTruthy();
    quiet.mockRestore();
  });
});
