# 78: Size of Tweesters

**What to build:** Tweesters in Shifting Sand Land are drawn at about the size they have in the game. Today their models and boxes fill a large part of the level.

**Blocked by:** None

**Status:** completed

Native code sets the scale, which ticket 74 did not cover. According to HackerSM64 (`tweester_scale_and_move`) a grown Tweester swings between 0.4 and 0.52 in width and between 0.2 and 0.4 in height. It has a scale of 0 until Mario is near.

- [x] A scale in `ObjectLooks.json` can differ by axis. Existing entries do not change
- [x] Tweesters use the middle of the swing, about 0.46 wide and 0.3 high. The constants are checked against the machine code of the retail ROM
- [x] The model, its box and clicking use the same scale
- [x] Real-ROM verification: in `object_looks` of `us.json` only the scale of Tweesters changes, and a rendered view of Shifting Sand Land is reviewed

## Result

- The scale is set at `802C2CE8` in retail, with the same constants as in HackerSM64: 0.4, 0.3 and 0.5. The values used are 0.46 and 0.3.
- As for all native scales, this is for retail and its hacks only, not for decomp ROMs.
