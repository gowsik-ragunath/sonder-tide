# Library Feature

The library page at `/library` displays finished and in-progress takes as a card deck or a grid.
It owns sorting, selection, rename, and delete for the library view.

## Public surface

- `LibraryPage` is the route element. `useLibrary` is exported for any future local subviews, but
  currently only used here.

## Files

| File | Responsibility |
|---|---|
| `LibraryPage.tsx` | Header, view toggle, deck with neighbors and filmstrip, grid, sort menu, rename/delete modals, empty and loading states |
| `useLibrary.ts` | Loads `list_recordings`, subscribes to `library://changed`, refreshes on window focus, exposes local setter for optimistic updates |
| `README.md` | This file |

## Behavior

- `useLibrary` starts with `recordings = null` (loading). Errors set the error banner and fall
  back to an empty array so the page can still render a retry.
- Sort keys: newest (default), oldest, longest, shortest. Selection is preserved across sorts by
  id; if the selected id disappears, the first sorted item is selected.
- Deck: the selected card is centered and animated with Motion keyed by recording id. Prev/next
  neighbors peek from behind and are clickable. With only one take, decorative ghost cards fill
  the edges. Left/right arrow keys move selection when no modal or sort menu is open and focus is
  not in a form field.
- Each card requests its poster via `useMediaUrl(id, "poster.jpg")`. Mock URLs render a seeded
  abstract `MockPoster`; real URLs render the JPEG returned by the local media server; missing
  posters fall back to a branded gradient.
- Status badge comes from `StatusBadge`/`recordingBadge`: error, recording, finalizing,
  transcribing, captions attention, or ready. `hasMicrophone` (camelCase) is required on the
  `Recording` contract; a typo here fails TypeScript.
- **Open folder** in the action pill calls `reveal_recording` to open the recording's folder in
  the system file manager (on Windows/macOS the finished video is selected; on Linux the folder
  opens via `xdg-open`). It is available in deck, grid, and preview views. In the browser mock a
  notice explains that folder reveal requires the desktop app.
- The action pill: Open (primary), Rename, Open folder, Sort (popover menu), Delete (danger
  styling). Delete and rename both use the shared `Modal` with busy and error states. Deletion
  updates the local list immediately and refreshes in the background; if the deleted take was
  selected, the selection resets.
- Grid view adds a "New recording" tile as the last item and opens cards to `/recordings/:id`.
  Rename and delete are available on each grid card as well.
- Document-level keyboard handling is intentionally limited to arrow navigation and only in deck
  view with no overlay open.

## Gotchas

- Recording titles are trimmed and limited to 160 characters by the backend. Empty names are
  rejected client-side first.
- Deleting a take while its transcription job is still running is allowed; the in-flight worker
  will fail harmlessly. A cancel registry is a pending backend hardening item.
- The filmstrip only appears with two or more recordings. Keep new card layouts in sync with
  `RecordingPoster` so mock and real modes both render.

## Tests

No component tests yet. Backend CRUD and path safety are covered by `sonder-core` library tests;
manual UI checks are in `docs/testing.md` section D.
