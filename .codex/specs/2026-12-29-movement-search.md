# Phase 5 — movement search in the offline preview

## M1: explain the selected month
- Extend MonthlyReview and summary.css only in the synthetic preview. Read rows
  from summary.json in their original order; no recalculation, storage, IPC, app
  startup, workbook, configuration, or changes to the presentation preferences.
- Search all movements or drill into one category or the three featured IDs.
  Match trimmed merchant text without case or accents; intersect with a category
  chosen from the scoped rows (including income). Never expand an evidence set.
- Show result and source counts, a recoverable empty state and a clear action
  that stays within scope. Suppress the source total when results are narrower.
- Preserve the summary drill-down, separate searches and scroll position across
  sidebar navigation. Reset both on period change. Respect amount privacy,
  compact and comfortable density, light/dark themes and keyboard access.
- Spanish copy. Editing, saved searches and original bank descriptions are deferred.

## Acceptance and rollback
- Test first with npm test -- src/preview: November and partial December, combined
  filters, privacy, exact IDs, clear, keyboard focus and returning to the same view.
- Run npm test and npm run build; inspect a standalone synthetic search in Chrome.
- Revert the preview search UI, styles and related tests as one unit. No backend
  or data migration. One frontend owner; no concurrent edits to preview files.
