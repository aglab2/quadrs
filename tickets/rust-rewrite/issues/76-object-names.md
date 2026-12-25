# 76: Better object names

**What to build:** Fewer "Undefined Combo" objects, and clearer names for the known ones.

**Blocked by:** None

**Status:** open

Objects without a name, over all levels:

| ROM | Objects | Undefined | Of these, behavior has a name |
|---|---|---|---|
| Retail US | 2736 | 4 | 4 |
| `ma-opt` | 4545 | 255 | 250 |
| `za` | 5623 | 669 | 646 |
| `li` | 4811 | 1935 | 819 |
| `mm` (decomp) | 3003 | 2505 | 0 |

- [ ] A retail object without a combo is listed by the name of its behavior, as in decomp ROMs. A tooltip says that it is a guess, because hacks can put other code at the address
- [ ] The label of an object without any name is short and keeps the model and behavior
- [ ] Spelling is corrected in all regions: "Twhomp", "Pryamid", "Octogonal", "Scutlebug"
- [ ] Vague names are replaced after checking the behavior in the decomp: "Amp 2", "Boo Buddy 2", "Boo Buddy 3", "Fish 2", "Fish 3", "Twhomp 2", "Unknown", "In Sunken Ship 3?", "Required for WDW water?" and the others with a number or a question mark
- [ ] Names the user has saved are kept
- [ ] Everything that looks names up, such as the coin counter and categories, still works
- [ ] Real-ROM verification: only names change in `us.json`, and no retail US object is undefined

Not part of this: the behaviors of `mm`, which none of the known decomp behaviors match.
