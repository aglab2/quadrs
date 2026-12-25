# Quad64

An editor for the levels of Super Mario 64 ROMs and ROM hacks.

## Language

**Placement Kind**:
The way a level places an object: regular, macro or special. It says nothing about what the object is.
_Avoid_: Object type

**Act Mask**:
The set of acts in which a regular object appears. Macro and special objects have none and appear in every act.

**All Acts**:
An **Act Mask** of `0x1F` or `0x3F`. The retail game treats both as every act. Many decomp builds do not, there `0x1F` leaves out act 6.

**Selected Act**:
The act the user is looking at. Objects that do not appear in it are grayed out, not hidden.
_Avoid_: Act filter

**Object Category**:
What an object is to the player, such as a coin, star, container or enemy. It is decided by the object's behavior alone.
_Avoid_: Object type

**Floor Effect**:
What a floor does to Mario apart from its slope, such as burning him or being slippery. Many raw collision types share one effect.
_Avoid_: Floor type

**Steepness**:
What the slope of a floor does to Mario: he stands, makes a steep jump, or slides. It depends on the angle and on how slippery the floor is.

**Coin Value**:
The most an object can add to the coin count when collected or defeated once. A red coin has a value of 2, a blue coin 5.
