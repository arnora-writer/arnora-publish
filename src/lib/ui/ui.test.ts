import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import {
  Badge,
  Button,
  Checkbox,
  Field,
  Notice,
  SegmentedControl,
  Select,
  StatGroup,
} from "./index";

const text = (t: string) => createRawSnippet(() => ({ render: () => `<span>${t}</span>` }));

describe("UI kit", () => {
  it("Button forwards clicks and is disabled while busy", async () => {
    const onclick = vi.fn();
    const { rerender } = render(Button, { children: text("Save"), onclick });
    const button = screen.getByRole("button", { name: "Save" });
    await fireEvent.click(button);
    expect(onclick).toHaveBeenCalledOnce();
    await rerender({ children: text("Save"), onclick, busy: true });
    expect(button.hasAttribute("disabled")).toBe(true);
    expect(button.getAttribute("aria-busy")).toBe("true");
  });

  it("Field labels its input, shows help and errors, and reports changes", async () => {
    const onChange = vi.fn();
    render(Field, { label: "Title", helper: "As on the cover", error: "Required", onChange });
    const input = screen.getByLabelText("Title") as HTMLInputElement;
    expect(input.getAttribute("aria-invalid")).toBe("true");
    expect(input.getAttribute("aria-describedby")).toContain("-error");
    expect(screen.getByText("As on the cover")).toBeTruthy();
    await fireEvent.input(input, { target: { value: "Ledger" } });
    await fireEvent.change(input);
    expect(onChange).toHaveBeenCalledWith("Ledger");
  });

  it("Field can be a multi-line text box", () => {
    render(Field, { label: "Blurb", multiline: true, required: true });
    expect(screen.getByLabelText(/Blurb/).tagName).toBe("TEXTAREA");
  });

  it("Select lists options and reports the chosen one", async () => {
    const onChange = vi.fn();
    render(Select, {
      label: "Trim",
      value: "6x9",
      helper: "Book size",
      options: [
        { value: "5x8", label: "5 × 8 in" },
        { value: "6x9", label: "6 × 9 in" },
      ],
      onChange,
    });
    const select = screen.getByLabelText("Trim") as HTMLSelectElement;
    expect(select.value).toBe("6x9");
    await fireEvent.change(select, { target: { value: "5x8" } });
    expect(onChange).toHaveBeenCalledWith("5x8");
  });

  it("Checkbox reports its new state", async () => {
    const onChange = vi.fn();
    render(Checkbox, { label: "Drop caps", helper: "First letter large", onChange });
    await fireEvent.click(screen.getByLabelText("Drop caps"));
    expect(onChange).toHaveBeenCalledWith(true);
  });

  it("SegmentedControl is a radio group", async () => {
    const onChange = vi.fn();
    render(SegmentedControl, {
      label: "Theme",
      value: "light",
      options: [
        { value: "light", label: "Light" },
        { value: "dark", label: "Dark" },
      ],
      onChange,
    });
    await fireEvent.click(screen.getByLabelText("Dark"));
    expect(onChange).toHaveBeenCalledWith("dark");
  });

  it("Notice uses alert for errors and status otherwise", () => {
    render(Notice, { title: "Failed", message: "No space", tone: "error" });
    expect(screen.getByRole("alert").textContent).toContain("No space");
    render(Notice, { title: "Saved" });
    expect(screen.getByRole("status").textContent).toContain("Saved");
  });

  it("Badge and StatGroup show their values", () => {
    render(Badge, { label: "Not found", tone: "warning" });
    expect(screen.getByText("Not found")).toBeTruthy();
    render(StatGroup, {
      items: [
        { label: "Words", value: 12345 },
        { label: "Trim", value: "6 × 9", unit: "in" },
      ],
    });
    expect(screen.getByText("Words")).toBeTruthy();
    expect(screen.getByText(/12.345/)).toBeTruthy();
    expect(screen.getByText(/in$/)).toBeTruthy();
  });
});
