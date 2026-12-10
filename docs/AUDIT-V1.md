# Audit — v1 UI vs the research (Dec 10 2026)

User verdict: "worst ui". The research agrees on the causes; none of them is a
Reactor API wall — all are composition failures, fixable with the controls we have.

## Flaws, in order of visual damage
1. **No surface hierarchy.** Opaque-feeling flat grey: page Grid with no Mica showing
   through (no window backdrop set at all), no cards, no strokes. Everything sits on
   one grey plane.
2. **Filters stacked vertically.** Two vertical StackPanels of ComboBoxes + buttons
   running down the page instead of one 32px horizontal toolbar row. This alone makes
   the app read as a prototype.
3. **Rows are a spreadsheet.** CheckBox + a text Button wrapping id + description +
   plain-text badge "Recommended · Enabled". No icon, no friendly name, no colour,
   no pill badge, no visible selected state (row click selects, but nothing shows it
   except the detail pane changing).
4. **Detail pane is six unstyled TextBlocks** in a 360px column on Mica — no card,
   no padding, no chips, no primary action in the pane at all (the only action is the
   tiny row button).
5. **No device identity.** No device card (model / Android version / serial / user),
   no tier summary, no "safe to remove: n" headline. The user lands on a list of
   cryptic ids with no answer to "what can I do here?"
6. **No page title, no CommandBar, no empty state.** First run with no device = a
   blank list area with a TextBlock buried in the detail column. Loading = a bare
   indeterminate bar. No icons anywhere (nav icons exist, nothing else does).
7. **Batch action is a stray button** in the filter stack, labelled from the
   disable-mode flag ("Disable 3 selected") instead of the action, and there is no
   batch bar, no "Select all Recommended", no restore home.
8. **Typography is all default.** Every TextBlock is the same size/weight; no 28/20/
   14/12 scale, no semibold titles, no secondary text via opacity — so nothing has
   hierarchy and the eye has nowhere to land.
9. **Status area is a raw StackPanel** — InfoBar + ProgressBar + plain status text
   stacked, instead of an InfoBar strip under the title and a determinate progress
   line with "Uninstalling 4 of 12 — com.example.app".

## What v2 changes (all verified as possible in Reactor 0.101)
- Mica window backdrop + 1280x800 client size via window_visuals; content on
  SolidBackground layer; cards as Border(CardBackground, CardStroke, radius 8).
- One hand-rolled type scale (28/20/14/12 + opacity 0.6/0.7 for secondary).
- Device header card (Phone icon, model, SDK/user/serial) + tier-count headline strip.
- One horizontal toolbar row: List / State / Safety ComboBoxes + Clear filters.
- Rows: 56px, monogram icon, friendly display name (Body Strong) + id (Caption),
  pill safety badge (icon + word + colour), state caption, verb button; selected row
  = CardBackground fill (task-manager pattern), checkbox = batch mark.
- Detail = card with Subtitle name, chips, consequence, description, dependencies,
  ONE Accent primary action.
- Batch bar at the bottom when something is selected + "Select all Recommended".
- Real empty states (no device / no results) with one primary action; loading with
  a sentence; errors as a persistent InfoBar.
- Icons: SymbolIcon (List/Document/Setting/Phone/Refresh/Important/Copy/World) and
  FontIcon only where verified; no emoji, no guessed glyph codepoints.
