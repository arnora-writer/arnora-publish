import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PreviewLoader, type LoaderState } from "./previewLoader";
import { page, printPreview } from "../../test/publishFixtures";
import type { PrintPreview } from "./types";

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

let states: LoaderState[];
const last = () => states[states.length - 1];

beforeEach(() => {
  vi.useFakeTimers();
  states = [];
});
afterEach(() => vi.useRealTimers());

function answer(count: number) {
  return (_id: string, pages: number[]) =>
    Promise.resolve(
      printPreview({ pageCount: count, pages: pages.filter((n) => n <= count).map(page) })
    );
}

describe("PreviewLoader", () => {
  it("lays out after a pause and keeps the first pages", async () => {
    const fetch = vi.fn(answer(8));
    const loader = new PreviewLoader({ fetch, onState: (s) => states.push(s), firstPages: 2 });
    loader.refresh("e1");
    loader.refresh("e1");
    expect(last().loading).toBe(true);
    expect(fetch).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(600);
    expect(fetch).toHaveBeenCalledExactlyOnceWith("e1", [1, 2], 1.5);
    expect(last().loading).toBe(false);
    expect(last().facts?.pageCount).toBe(8);
    expect(last().facts?.pages).toEqual([]);
    expect([...last().pages.keys()]).toEqual([1, 2]);
    loader.dispose();
  });

  it("fetches pages that scroll into view, in batches", async () => {
    const fetch = vi.fn(answer(8));
    const loader = new PreviewLoader({ fetch, onState: (s) => states.push(s), firstPages: 1 });
    loader.refresh("e1", true);
    await vi.advanceTimersByTimeAsync(0);
    loader.want([5, 4, 99, 1]);
    loader.want([6]);
    loader.unwant([6]);
    await vi.advanceTimersByTimeAsync(120);
    expect(fetch).toHaveBeenLastCalledWith("e1", [4, 5], 1.5);
    expect([...last().pages.keys()].sort()).toEqual([1, 4, 5]);
    // Nothing left to fetch: no more calls.
    loader.want([4]);
    await vi.advanceTimersByTimeAsync(500);
    expect(fetch).toHaveBeenCalledTimes(2);
    loader.dispose();
  });

  it("asks again for wanted pages on the next refresh", async () => {
    const fetch = vi.fn(answer(8));
    const loader = new PreviewLoader({ fetch, onState: (s) => states.push(s), firstPages: 1 });
    loader.refresh("e1", true);
    await vi.advanceTimersByTimeAsync(0);
    loader.want([3]);
    await vi.advanceTimersByTimeAsync(120);
    loader.refresh("e1", true);
    await vi.advanceTimersByTimeAsync(0);
    expect(fetch).toHaveBeenLastCalledWith("e1", [1, 3], 1.5);
    loader.dispose();
  });

  it("drops answers from a superseded layout", async () => {
    const slow = deferred<PrintPreview>();
    const fetch = vi.fn().mockReturnValueOnce(slow.promise).mockImplementation(answer(4));
    const loader = new PreviewLoader({ fetch, onState: (s) => states.push(s), firstPages: 1 });
    loader.refresh("e1", true);
    loader.refresh("e2", true);
    await vi.advanceTimersByTimeAsync(0);
    expect(last().facts?.pageCount).toBe(4);
    slow.resolve(printPreview({ pageCount: 99 }));
    await vi.advanceTimersByTimeAsync(0);
    expect(last().facts?.pageCount).toBe(4);

    const failing = deferred<PrintPreview>();
    fetch.mockReturnValueOnce(failing.promise);
    loader.refresh("e2", true);
    loader.refresh("e2", true);
    failing.reject("old");
    await vi.advanceTimersByTimeAsync(0);
    expect(last().error).toBeNull();
    loader.dispose();
  });

  it("reports a layout error and clears the pages", async () => {
    const fetch = vi.fn().mockRejectedValue("Choose a trim size");
    const loader = new PreviewLoader({ fetch, onState: (s) => states.push(s) });
    loader.refresh("e1", true);
    await vi.advanceTimersByTimeAsync(0);
    expect(last()).toMatchObject({ error: "Choose a trim size", facts: null, loading: false });
    loader.want([1]);
    await vi.advanceTimersByTimeAsync(500);
    expect(fetch).toHaveBeenCalledTimes(1);
    loader.dispose();
  });

  it("reports a page error once, without retrying in a loop", async () => {
    const fetch = vi
      .fn()
      .mockImplementationOnce(answer(5))
      .mockRejectedValueOnce("render failed")
      .mockImplementation(answer(5));
    const loader = new PreviewLoader({ fetch, onState: (s) => states.push(s), firstPages: 1 });
    loader.refresh("e1", true);
    await vi.advanceTimersByTimeAsync(0);
    loader.want([2]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(last().error).toBe("render failed");
    expect(fetch).toHaveBeenCalledTimes(2);
    loader.dispose();
  });

  it("ignores page answers after a refresh started", async () => {
    const pageCall = deferred<PrintPreview>();
    const pageFail = deferred<PrintPreview>();
    const fetch = vi
      .fn()
      .mockImplementationOnce(answer(5))
      .mockReturnValueOnce(pageCall.promise)
      .mockImplementationOnce(answer(5))
      .mockReturnValueOnce(pageFail.promise)
      .mockImplementation(answer(5));
    const loader = new PreviewLoader({ fetch, onState: (s) => states.push(s), firstPages: 1 });
    loader.refresh("e1", true);
    await vi.advanceTimersByTimeAsync(0);
    loader.want([4]);
    await vi.advanceTimersByTimeAsync(120);
    loader.refresh("e1", true);
    pageCall.resolve(printPreview({ pageCount: 5, pages: [page(4)] }));
    await vi.advanceTimersByTimeAsync(0);
    expect(fetch).toHaveBeenCalledTimes(3);
    loader.want([5]);
    await vi.advanceTimersByTimeAsync(120);
    loader.refresh("e1");
    pageFail.reject("stale");
    await vi.advanceTimersByTimeAsync(0);
    expect(last().error).toBeNull();
    loader.dispose();
  });

  it("does nothing once disposed", async () => {
    const fetch = vi.fn(answer(3));
    const loader = new PreviewLoader({ fetch, onState: (s) => states.push(s) });
    loader.refresh("e1");
    loader.dispose();
    await vi.advanceTimersByTimeAsync(1000);
    expect(fetch).not.toHaveBeenCalled();
    loader.dispose();
  });
});
