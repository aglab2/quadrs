# JSON export instead of CSV and a ROM comparison view

The goal behind the requests for a CSV export and for ROM comparison is to see what changed between versions of a hack. We export JSON with one record per line, in the row format of `ROMs/golden/us.json`, and leave the comparison to existing diff tools. The code that builds the rows moves from the golden tests into `quad64-sm64`, so both use the same rows.

Exported rows leave out the list index and the ROM address, and are sorted by level, area, placement kind and content. The golden file keeps both: there, one inserted object shifts the index of every later object of its kind, and a text diff would report all of them. ROM addresses can be switched on.

**Considered options**

- *CSV*: rejected, a second format to maintain beside one that already exists.
- *CSV or JSON import*: rejected, the customer wants to compare, not to edit in a spreadsheet.
- *A comparison view in the app*: rejected, diff tools do it. `quad64-cli diff` stays, but it matches objects by index and so is a poor fit for versions with inserted objects.
- *The golden format unchanged*: rejected for the reason above.

**Consequences**

- The default export aims to stay under 100 KB, so it holds the objects of the open level: about 25 KB for the largest level of retail. The objects of the entire ROM are about 440 KB in retail and more in large hacks, so that scope is opt-in.
- Warps, levels and areas are optional. Collision and level models are opt-in because they are far larger. The golden tests still cover everything.
- A moved object shows as one removed and one added row.
- Rebuilt decomp hacks can move their behaviors, which changes the behavior address in rows of objects that are otherwise the same.
- Moving the row code must not change `us.json`.
