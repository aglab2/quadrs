# 84: Meaning of behavior parameters

**What to build:** Below each behavior parameter, the properties say what its value means when that is known, such as "Vertical ring, flying" for a coin formation.

**Blocked by:** None

**Status:** open

In retail, 116 of the 287 placed behaviors have an object with a parameter other than 0. `ObjectCombos_*.json` has names and descriptions of some parameters, shown as label and tooltip, but it does not interpret the value.

- [ ] A bundled table by behavior gives parameters a name and the meaning of their values. It covers lists of values, bits that combine, and numbers with a unit
- [ ] The meaning is a weak line below the number, and follows edits at once
- [ ] Unknown values say so when the parameter is known. Parameters without an entry look as today
- [ ] Coins come first: formations (shape, flying, collected coins), `!` boxes, breakable boxes, Goombas and their groups, Boos, Mr. I, Whomps, Bob-ombs, Mr. Blizzards, Koopas, posts and Fire Piranha Plants
- [ ] Then the most used others in retail: stars, signs, doors, warps, 1-ups, poles, flame throwers, Amps, fish and cannons
- [ ] Signs and Toads show the start of their dialog, and warps where they lead, if the ROM data for it is already read. Otherwise this becomes its own ticket
- [ ] Meanings come from the decomp and are checked against retail. Where they differ, the dialect decides, as for the coins of a Boo
- [ ] The coin counter and the table agree: a test compares the coins they give for every value listed
- [ ] Names saved by the user for a parameter win over the table
- [ ] The bundled descriptions in `ObjectCombos_*.json` are checked and agree with the table. One is known to be wrong: `!` boxes with content 5 give three coins, not five (ticket 61)
- [ ] Real-ROM verification: `us.json` has the meanings for every combination of behavior and parameters placed in retail, and lists those without one

Not part of this: choosing a value by its meaning from a list.
