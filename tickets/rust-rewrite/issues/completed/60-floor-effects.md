# 60: Floor effects

**What to build:** "Floor effects", an overlay in the 3D view shows what each floor does to Mario: hue is the effect, brightness is the steepness. See ADR 0004.

**Blocked by:** 57 — Selected act

**Status:** completed

- [x] `quad64-sm64` gives the effect and steepness (stand, steep jump, slide) of every floor of an area. It uses the surfaces of `invisible_walls`, so floors are told from walls the same way
- [x] `Area` keeps the terrain type. With the slide terrain, default floors are very slippery and every floor from 1° slides
- [x] The slope limits and slipperiness of each type are checked against the code in the retail ROM; the ADR has them from HackerSM64, with differences such as `JUMP_KICK_FIX`. The ADR is corrected if they differ
- [x] The table of effects in the handoff is reviewed type by type. Types with two effects, such as the hard slippery `35` to `37` and vertical wind, name both when hovered
- [x] Solid objects are included for the selected act, with one "Object collision" checkbox shared with the invisible wall search
- [x] Its checkbox is in the row of "Invisible walls" and is called "Floor effects", because Settings already has a "Collision Map"
- [x] The legend is in a corner of the 3D view, not in the controls below it. It lists only the effects in the area, and says that a steep jump depends on the direction Mario faces and that the limits are those of the retail game
- [x] Hovering a floor shows its type, name, angle, effect and steepness
- [x] The overlay follows edits, area changes and act changes, and works together with the invisible walls and with `render_collision_map`, which stays as it is
- [x] Hues can be told apart in both themes and by colorblind users, as far as 8 effects in one area allow
- [x] Real-ROM verification: `us.json` has the triangle count per area, effect and steepness for retail, with a few areas checked by hand. The `forks` test covers the decomp ROMs

Note: the original Quad64 has no such feature.

Notes:

- Retail differs from HackerSM64: type `07` is a default floor and type `15` can cause steep jumps. Both rules are in `FloorRules`, chosen by the dialect. The forks test checks them against the sources
- Quicksand that kills (`22` to `24`, `2D`) also names death. Hard floors only matter in snow and sand, where Mario does not get stuck in them
- Camera boundaries (`72`) and intangible floors (`12`) are left out, as Mario falls through them
- The colors were scored for normal, protan and deutan vision with the effects that share an area in retail. Some pairs stay close, so the legend and the tooltip name the effect
- The `■` in the legend of the invisible walls was an empty box, as the font has no such character. Both legends now draw it
