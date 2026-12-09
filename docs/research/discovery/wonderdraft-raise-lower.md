# Discovery: Wonderdraft Raise / Lower Landmass (issue #975)

Observed in Wonderdraft (macOS), Land tool, on a new unsaved "Tabula Rasa" map, 2026-12-09.
Operated with computer use from the orchestrator session. Screenshots were inspected live but
not saved; numbers below are read off zoomed captures and are approximate (±10%).

## Settings

- Raise Landmass and Lower Landmass show only **Brush Size** and **Roughness**. There is **no
  Strength setting** and no separate noise/irregularity control. (Q9)
- Brush size used: 128 (circle ≈ 78 px on screen at the map's zoom); Roughness at its default.
- Because there is no Strength, the "10% / default / 100%" columns asked for could not be taken.
  Everything below is at Wonderdraft's one fixed rate.

## Raise, clicks on open water (Q1, Q2)

| Clicks on one spot | Result |
| --- | --- |
| 1 | Nothing visible. |
| 3 | One small irregular islet, ≈ 0.2 × brush diameter, off-center, not round. |
| 6 | ≈ 0.35 × diameter, irregular. |
| 10 | ≈ 0.5 × diameter, ragged lobed outline. |
| 15 | ≈ 0.6 × diameter. |
| 25 | ≈ 0.65 × diameter; growth has nearly stopped. A few specks/pits near the edge. |

- Growth per click **slows down** as the blob grows and **stops short of the footprint** (about
  two-thirds of the brush diameter after ~20–25 clicks).
- The outline is irregular from the first visible islet and **keeps changing** as it grows
  (lobes appear, small inner pits come and go); it is not a scaled-up copy of the first shape.

## Raise, drags over open water (Q5, Q6, Q8)

Same straight path, each pass a separate stroke, back and forth:

| Passes | Result |
| --- | --- |
| 1 (fast drag, < 1 s) | Two or three tiny specks only. |
| 2 | A row of **separate islets**, each ≈ 0.1–0.25 × diameter, gaps between them; band ≈ 0.25 × diameter wide. |
| 4 | Islets **merge into a ragged chain**, a few gaps left; ≈ 0.4 × diameter wide. |
| 8 | One **solid ragged strip** ≈ 0.5–0.6 × diameter wide, with small lakes inside and specks along the edges. |

- A fast drag lays down far less than slow clicking: growth looks **time-based** (per frame
  while pressed) rather than strictly distance-spaced. Holding still while pressed was not
  checked (needs full-screen mouse-down control). (Q8: partial)

## Lower (Q4, Q7)

- **On the 25-click islet:** click 1 cuts a ragged lake in its middle; 3 clicks break it into
  several islets; 6 clicks leave three small islets; 10 clicks leave only specks. Lower removes
  land faster than Raise built it (≈ 10 clicks to clear what took 25 to build).
- **One drag across a large landmass (wider than the brush):**
  - pass 1 (fast): nothing visible;
  - pass 2: a row of **scattered small pits / ponds**;
  - pass 4: a **ragged chain of lakes** ≈ 0.3 × diameter wide, still bridged in places, not a
    clean channel and not through to the far coast.
- Lower on a coast and on a strip narrower than the brush: not run separately. (Q4: partial)

## Raise on an existing coast (Q3)

Not run separately. (partial)

## Randomness (Q10)

Every islet, pit and outline was irregular and none repeated a shape, so the scatter is noisy
per dab; whether it is seeded (the same on an identical replay) was not checked.

## What this means for StarScript

- A click should change very little; visible land comes after a few clicks (≈ 3).
- Repeated clicks grow with diminishing returns and stop at about **0.6–0.7 × brush diameter**,
  inside the footprint.
- One drag pass scatters: separate islets (Raise) or pits (Lower). Passes 2–4 join them into a
  ragged chain and ~8 into a solid ragged strip about half the brush wide.
- Lower is the mirror of Raise and somewhat stronger per click.
- Wonderdraft has no Strength: StarScript's Strength can set the rate, with its default chosen
  so the counts above roughly hold.
