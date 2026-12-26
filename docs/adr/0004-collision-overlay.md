# One collision overlay: hue for the type, brightness for the steepness

Floor types and steepness are shown by one overlay in the 3D view. Hue is the type of the floor, in the colors of the Collision Map, where types with the same effect have related hues. Brightness is what the slope does to Mario, in three steps: stand, steep jump, slide. One legend, that of the Collision Map, lists the types in the current area and the three steps, and hovering a floor shows its exact type and angle.

Saturation is hardness: the hard slippery types `35` to `37` have half the saturation of their normal versions. The Collision Map uses the same colors for the same effects, and there related types differ by hue, so that dark always means steep and pale always means hard.

Hues per raw type cannot all be told apart: retail has 121 floor types, up to 35 in one area. So types with the same effect get related hues, and the hover text names the type. Grouped by effect, a prototype count found a median of 4 and at most 8 per area in retail, and 3 and 6 in a large hack.

Steps are used instead of the angle because the angle alone does not say what happens. The limits depend on how slippery the floor is:

| Floor | Steep jump from | Slide from |
|---|---|---|
| Not slippery | 30° | never |
| Default | 30° | 38° |
| Slippery | 20° | 20° |
| Very slippery | 15° | 10° |
| Super slippery (HackerSM64 only) | always | always |

These limits were read from the retail code (`8025177C`, `80251BD4` and `80251E24` in the US version). Retail has no super slippery floors: type `07` is a default floor there. HackerSM64 has them, and with its `JUMP_KICK_FIX` a floor of type `15` never causes a steep jump. The rules therefore depend on the dialect.

In areas with the slide terrain type, default floors count as very slippery and every floor from 1° slides. They keep the color of default floors, so only their steepness and the hover text show it.

The overlay is only available while the Collision Map is shown, and covers only floors Mario can walk on. The Collision Map already tells lava, quicksand, death planes, warps and vertical wind apart, and their slope does not matter. `FloorEffect::is_walkable` decides.

Floors of the level are not a second layer: the colors are in the vertices of a second version of the collision model, which is drawn in place of the first. Only the floors of solid objects are separate geometry, as they are not in the Collision Map.

**Considered options**

- *Two separate overlays*: rejected, the use case needs both at once. If the result is too busy, steepness becomes a color mode of its own.
- *Continuous brightness*: rejected, hard to read against many hues.

**Consequences**

- A steep jump only happens when Mario is not facing downhill, so the legend must not promise that a floor always causes one.
- A floor that slides is drawn as "slide" even if it also causes steep jumps; hovering tells both.
- `Area` has to keep the terrain type, which is parsed but dropped today.
- The limits are those of the retail game or of HackerSM64. Hacks can change them. For example, smmm uses type `3A` for super slippery floors, which is shown as a default floor.
- Solid objects such as platforms are included, as in the invisible wall search.
