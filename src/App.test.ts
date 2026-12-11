import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import { bookFixture } from "./test/fixtures";
import { app } from "$lib/app.svelte";
import App from "./App.svelte";

const mockedInvoke = vi.mocked(invoke);

describe("App", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
    app.book = null;
    app.started = false;
  });

  it("starts on the library with the backend's version", async () => {
    mockedInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "app_info") return { name: "Arnora Publish", version: "0.1.0" };
      if (cmd === "get_open_book") return null;
      return [];
    });
    render(App);
    expect(await screen.findByRole("heading", { name: "Arnora Publish" })).toBeTruthy();
    expect(await screen.findByText("Version 0.1.0")).toBeTruthy();
  });

  it("goes straight to a book that is already open", async () => {
    mockedInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_open_book") return bookFixture();
      if (cmd === "app_info") return { name: "Arnora Publish", version: "0.1.0" };
      return [];
    });
    render(App);
    expect(await screen.findByRole("heading", { name: "The Lantern Ledger" })).toBeTruthy();
  });

  it("shows what a drop will do while a file is dragged over", async () => {
    mockedInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_open_book") return null;
      return [];
    });
    render(App);
    expect(screen.queryByTestId("drop-overlay")).toBeNull();
    app.dropHint = "Drop to open this book";
    app.dragging = true;
    expect((await screen.findByTestId("drop-overlay")).textContent).toContain(
      "Drop to open this book"
    );
    app.dragging = false;
  });
});
