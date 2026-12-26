# 75: Objects in the pose of their animation

**What to build:** Animated models are drawn in the first frame of the animation their behavior starts, so enemies stand on the ground with their limbs in place. Today no animation is read, and limbs are drawn unrotated around the root. A Goomba reaches 32 units below its own position, King Bob-omb 170.

**Blocked by:** 74

**Status:** open

- [ ] The animation table and index set by the behavior script are read, and the first frame moves and turns the animated parts
- [ ] Models without an animation look as before
- [ ] Rotation, translation and scale nodes of retail geo layouts apply to their children only. Decomp ROMs already apply rotation and translation; retail drops them, and in both a scale leaks to later nodes (see ticket 33). Done in ticket 74
- [ ] Of a switch, only the first case is drawn, instead of all of them on top of each other. Done in ticket 74
- [ ] Boxes and clicking follow the pose
- [ ] Broken or missing animation data leaves the model unposed and does not fail the level
- [ ] Differences from the pictures recorded from the original are listed and explained, since the original has no poses
- [ ] Real-ROM verification: `us.json` changes are explained model by model, the ROMs in the `forks` test are compared too, and before and after pictures of the common enemies are reviewed

Note: textures scrolled or set by the game at run time are not part of this.
