<script lang="ts">
  import { Badge } from "$lib/ui";
  import type { PreflightIssue } from "./types";
  import { errorCount, issueSummary, sortIssues } from "./model";

  let {
    issues,
    checking = false,
    onJump,
  }: {
    issues: PreflightIssue[];
    /** True while the layout behind these issues is being redone. */
    checking?: boolean;
    /** Show an issue's page in the preview; page numbers become links. */
    onJump?: (issue: PreflightIssue) => void;
  } = $props();

  const sorted = $derived(sortIssues(issues));
  const errors = $derived(errorCount(issues));
</script>

<div class="pf" role="status" aria-label="Preflight" data-testid="preflight">
  <p class="pf-head">
    <strong>Preflight</strong>
    <span class="pf-meta">
      {#if checking}
        Checking…
      {:else if issues.length === 0}
        No problems found.
      {:else}
        {issueSummary(issues)}{errors ? ". Errors stop the export." : "."}
      {/if}
    </span>
  </p>
  {#if sorted.length}
    <ul>
      {#each sorted as issue, i (i)}
        <li>
          <Badge
            label={issue.severity === "error" ? "Error" : "Warning"}
            tone={issue.severity === "error" ? "error" : "warning"}
          />
          <span
            >{issue.message}{#if issue.page !== null}{#if onJump}<span class="pf-meta">
                  ·
                </span><button type="button" class="pf-jump" onclick={() => onJump(issue)}
                  >page {issue.page}</button
                >{:else}<span class="pf-meta">{` · page ${issue.page}`}</span>{/if}{/if}</span
          >
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .pf {
    display: grid;
    gap: var(--space-3xs);
    max-height: 168px;
    overflow: auto;
  }
  .pf-head {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2xs);
    align-items: baseline;
    margin: 0;
    font: var(--text-small) / 1.5 var(--font-ui);
  }
  .pf-meta {
    color: var(--color-text-muted);
  }
  .pf-jump {
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    color: var(--color-accent);
    text-decoration: underline;
    cursor: pointer;
  }

  ul {
    display: grid;
    gap: var(--space-3xs);
    margin: 0;
    padding: 0;
    list-style: none;
    font: var(--text-small) / 1.5 var(--font-ui);
  }
  li {
    display: flex;
    gap: var(--space-2xs);
    align-items: baseline;
  }
</style>
