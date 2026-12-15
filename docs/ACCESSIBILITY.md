# Accessibility

What the interface promises, what is tested, and what is not.

## The policy

- **Interactive means in the tree.** Every clickable or draggable target is a
  real AccessKit widget with a role, a name, and its state. Painting a rectangle
  and hit-testing the pointer is not enough: the right-panel Queue/Lyrics tab
  switcher was exactly that until it gained `WidgetInfo` for both halves.
- **A glyph is not a name.** A control whose visible content is `×`, `↑` or `↓`
  is announced by its sentence (`Remove`, `Move up`, `Move down`), never by the
  glyph. `components::glyph_button` exists so the glyph and the name cannot
  drift apart, and it attaches the same sentence as the tooltip.
- **Hover text is not a name.** egui only turns `on_hover_text` into the
  accessible name in some cases; controls that rely on it also set
  `WidgetInfo` explicitly.
- **A value is a button when it acts like one.** The EQ's numeric readouts open
  an inline editor, so they carry a button role and their value as the name.

## Keyboard

The keyboard is the most thoroughly exercised path. The shortcut table in the
README (checked against the in-app list by `docs_truth`) is the source of
truth, and the in-app Help page carries the same reference. Two conventions:

- `Escape` closes the topmost transient surface first: the info box dismisses
  before the layer behind it.
- Every menu action is also reachable through the `Ctrl+Space` / `Ctrl+K`
  command palette, so a control that is hard to reach by pointer has a
  keyboard route.

## What is tested

`cargo test -p ui --test accessibility` renders representative controls in a
headless, AccessKit-enabled egui context and asserts on the tree egui actually
produces:

- the icon-only info button is a `Button` node named after its content, and
  every button node in that frame has a non-empty name;
- the glyph button is named by its sentence, not by `×`.

The test is a harness, not a one-off: adding a control to it is how the
covered surface grows.

## Known gaps

- **No professional screen-reader audit.** AccessKit is enabled and the tree
  is tested, but no screen reader has been driven through the app by an
  expert. The keyboard path remains the certified-by-use one.
- **Pointer-only affordances stay pointer-only by design.** Dragging the mini
  player's empty space moves the window; window managers provide the keyboard
  route for that.
- **The test covers representative controls, not every screen.** A screen that
  is not in the harness has no tree assertion behind it yet.
