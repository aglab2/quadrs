# 84: Meaning of behavior parameters

**What to build:** Below each behavior parameter, the properties say what its value means when that is known, such as "Vertical ring, flying" for a coin formation.

**Blocked by:** None

**Status:** completed

In retail, 116 of the 287 placed behaviors have an object with a parameter other than 0. `ObjectCombos_*.json` has names and descriptions of some parameters, shown as label and tooltip, but it does not interpret the value.

- [x] A bundled table by behavior gives parameters a name and the meaning of their values. It covers lists of values, bits that combine, and numbers with a unit
- [x] The meaning is a weak line below the number, and follows edits at once
- [x] Unknown values say so when the parameter is known. Parameters without an entry look as today
- [x] Coins come first: formations (shape, flying, collected coins), `!` boxes, breakable boxes, Goombas and their groups, Boos, Mr. I, Whomps, Bob-ombs, Mr. Blizzards, Koopas, posts and Fire Piranha Plants
- [x] Then the most used others in retail: stars, signs, doors, warps, 1-ups, poles, flame throwers, Amps, fish and cannons
- [x] Signs and Toads show the start of their dialog, and warps where they lead, if the ROM data for it is already read. Otherwise this becomes its own ticket
- [x] Meanings come from the decomp and are checked against retail. Where they differ, the dialect decides, as for the coins of a Boo
- [x] The coin counter and the table agree: a test compares the coins they give for every value listed
- [x] Names saved by the user for a parameter win over the table
- [x] The bundled descriptions in `ObjectCombos_*.json` are checked and agree with the table. One is known to be wrong: `!` boxes with content 5 give three coins, not five (ticket 61)
- [x] Real-ROM verification: `us.json` has the meanings for every combination of behavior and parameters placed in retail, and lists those without one

Not part of this: choosing a value by its meaning from a list.

## Result

- `ParameterMeanings.json` has the table and `RomSession::parameter_meanings` reads it: lists of values, flags, numbers with a unit, bits, and conditions on another parameter.
- Special objects store how their preset is placed instead of parameter 1, and a default instead of parameter 2. `LevelObject::game_params` gives what the game gets. The star doors of the castle now say "Needs 1 star" and "Needs 3 stars", although presets hide their parameters.
- Warps say which level, area and warp they lead to. Signs, Toads and Bob-omb Buddies say the number of their dialog. The text of dialogs is not read by any code yet, so it is ticket 85.
- Names in an object combo file win over the names of the table.
- The bundled descriptions of `!` boxes were wrong in two places: content 5 is three coins, and 10 to 14 are stars 2 to 6. Both are as in the table at `0xEBBA0` of the retail ROM. The `object_combos` checksums in `us.json` changed for this.
- 363 combinations with 1102 objects have a meaning. `parameters_without_meaning` lists the rest, mostly shapes and paths of single platforms.
- A test compares every meaning in the levels of retail and HackerSM64. Only the fish of the Secret Aquarium differ, with values that HackerSM64 itself does not know.
