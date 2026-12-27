# 78: Size of Tweesters

**What to build:** Tweesters in Shifting Sand Land are drawn at about the size they have in the game. Today their models and boxes fill a large part of the level.

**Blocked by:** None

**Status:** open

Native code sets the scale, which ticket 74 did not cover. According to HackerSM64 (`tweester_scale_and_move`) a grown Tweester swings between 0.4 and 0.52 in width and between 0.2 and 0.4 in height. It has a scale of 0 until Mario is near.

- [ ] A scale in `ObjectLooks.json` can differ by axis. Existing entries do not change
- [ ] Tweesters use the middle of the swing, about 0.46 wide and 0.3 high. The constants are checked against the machine code of the retail ROM
- [ ] The model, its box and clicking use the same scale
- [ ] Real-ROM verification: in `object_looks` of `us.json` only the scale of Tweesters changes, and a rendered view of Shifting Sand Land is reviewed
