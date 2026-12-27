# One object browser behind a magnifying glass

Sorting, search, act filtering and stepping through objects are one feature: the object list with a filter box, "Group by" (placement kind, acts, category), "Sort by" (ROM order, name) and a selected act. A magnifying glass button beside the list opens these controls. Until it is clicked the list looks as before, which keeps the main window clean without burying the feature in Settings.

An object's category (coins, stars, containers, enemies and so on) comes only from its behavior, through a bundled table. Behaviors missing from the table are "Other".

**Considered options**

- *A separate feature per request*: rejected, "all 1-ups in act 3, by name" would need them to be combined anyway.
- *Category by model*: rejected, hacks reuse models for unrelated objects.
- *A table users can edit*: rejected, not worth its UI.
- *Hiding objects outside the selected act*: rejected, they are grayed out in the list and the 3D view so their place in the level stays visible. Objects that no act has are a different case: hacks leave thousands of them in their levels, so a setting hides those in the 3D view and the list, except while they are selected.
- *Searching the whole ROM*: rejected, "any area" means the areas of the open level.

**Consequences**

- Act masks `0x1F` and `0x3F` are one "All acts" group, together with macro and special objects, which have no act mask. An empty mask is its own "Never appears" group.
- Search lists matches from every area of the level; choosing one in another area switches to that area.
- Up and Down step through the list as filtered and grouped, also in the plain list. In Fly mode they only do so while the list has focus, because the 3D view uses the arrows to fly. In every other mode they also step while the 3D view has focus, even during a drag. Orbit mode follows the selection, so stepping there tours the matches.
- The selected act is shared with the invisible wall search, which already takes an act.
