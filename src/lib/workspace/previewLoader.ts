/**
 * Loads print preview pages for one edition. A refresh lays the book out
 * again (debounced, so a burst of edits makes one layout) and replaces every
 * page; `want` asks for more pages as they scroll into view. Answers from a
 * superseded refresh are dropped, so a slow layout never overwrites a newer one.
 */
import type { PreviewPage, PrintPreview } from "./types";

export type FetchPreview = (
  editionId: string,
  pages: number[],
  pixelsPerPt: number
) => Promise<PrintPreview>;

export interface LoaderState {
  facts: PrintPreview | null;
  pages: Map<number, PreviewPage>;
  loading: boolean;
  error: string | null;
}

export interface LoaderOptions {
  fetch: FetchPreview;
  onState: (state: LoaderState) => void;
  /** Pages laid out on the first answer of each refresh. */
  firstPages?: number;
  pixelsPerPt?: number;
  refreshDelayMs?: number;
  batchDelayMs?: number;
}

export class PreviewLoader {
  private generation = 0;
  private editionId: string | null = null;
  private facts: PrintPreview | null = null;
  private pages = new Map<number, PreviewPage>();
  private loading = false;
  private error: string | null = null;
  private wanted = new Set<number>();
  private inFlight = new Set<number>();
  private refreshTimer: ReturnType<typeof setTimeout> | null = null;
  private batchTimer: ReturnType<typeof setTimeout> | null = null;
  private readonly opts: Required<LoaderOptions>;

  constructor(options: LoaderOptions) {
    this.opts = {
      firstPages: 6,
      pixelsPerPt: 1.5,
      refreshDelayMs: 600,
      batchDelayMs: 120,
      ...options,
    };
  }

  private emit() {
    this.opts.onState({
      facts: this.facts,
      pages: new Map(this.pages),
      loading: this.loading,
      error: this.error,
    });
  }

  /** Lay out again after a pause; `immediate` skips the pause. */
  refresh(editionId: string, immediate = false) {
    if (this.editionId !== editionId) {
      // Another edition: its old pages would mislead.
      this.editionId = editionId;
      this.facts = null;
      this.pages = new Map();
      this.wanted.clear();
    }
    this.generation++;
    this.loading = true;
    this.emit();
    if (this.refreshTimer) clearTimeout(this.refreshTimer);
    const run = () => {
      this.refreshTimer = null;
      void this.layout();
    };
    if (immediate) run();
    else this.refreshTimer = setTimeout(run, this.opts.refreshDelayMs);
  }

  private async layout() {
    const generation = this.generation;
    const editionId = this.editionId!;
    const first = Array.from({ length: this.opts.firstPages }, (_, i) => i + 1);
    const ask = [...new Set([...first, ...this.wanted])].sort((a, b) => a - b);
    this.inFlight = new Set(ask);
    try {
      const result = await this.opts.fetch(editionId, ask, this.opts.pixelsPerPt);
      if (generation !== this.generation) return;
      this.facts = { ...result, pages: [] };
      this.pages = new Map(result.pages.map((p) => [p.page, p]));
      this.error = null;
    } catch (error) {
      if (generation !== this.generation) return;
      this.error = String(error);
      this.facts = null;
      this.pages = new Map();
    }
    this.inFlight.clear();
    this.loading = false;
    this.emit();
    this.schedule();
  }

  /** Ask for pages that came into view. */
  want(pages: number[]) {
    for (const page of pages) this.wanted.add(page);
    this.schedule();
  }

  /** Pages scrolled out of view no longer need fetching. */
  unwant(pages: number[]) {
    for (const page of pages) this.wanted.delete(page);
  }

  private missing(): number[] {
    const count = this.facts?.pageCount ?? 0;
    return [...this.wanted]
      .filter((n) => n >= 1 && n <= count && !this.pages.has(n) && !this.inFlight.has(n))
      .sort((a, b) => a - b);
  }

  private schedule() {
    if (this.loading || this.batchTimer || !this.missing().length) return;
    this.batchTimer = setTimeout(() => {
      this.batchTimer = null;
      void this.fetchMissing();
    }, this.opts.batchDelayMs);
  }

  private async fetchMissing() {
    const ask = this.missing();
    if (!ask.length || this.loading || !this.editionId) return;
    const generation = this.generation;
    for (const page of ask) this.inFlight.add(page);
    try {
      const result = await this.opts.fetch(this.editionId, ask, this.opts.pixelsPerPt);
      if (generation !== this.generation) return;
      for (const page of result.pages) this.pages.set(page.page, page);
      for (const page of ask) this.inFlight.delete(page);
      this.emit();
      this.schedule();
    } catch (error) {
      if (generation !== this.generation) return;
      // Leave the pages marked in flight so a failing render isn't retried in
      // a loop; the next refresh starts clean.
      this.error = String(error);
      this.emit();
    }
  }

  dispose() {
    this.generation++;
    if (this.refreshTimer) clearTimeout(this.refreshTimer);
    if (this.batchTimer) clearTimeout(this.batchTimer);
    this.refreshTimer = null;
    this.batchTimer = null;
  }
}
