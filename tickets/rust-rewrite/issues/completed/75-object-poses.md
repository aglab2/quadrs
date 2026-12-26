# 75: Objects in the pose of their animation

**What to build:** Animated models are drawn in the first frame of the animation their behavior starts, so enemies stand on the ground with their limbs in place. Today no animation is read, and limbs are drawn unrotated around the root. A Goomba reaches 32 units below its own position, King Bob-omb 170.

**Blocked by:** 74

**Status:** completed

- [x] The animation table and index set by the behavior script are read, and the first frame moves and turns the animated parts
- [x] Models without an animation look as before
- [x] Rotation, translation and scale nodes of retail geo layouts apply to their children only. Decomp ROMs already apply rotation and translation; retail drops them, and in both a scale leaks to later nodes (see ticket 33). Done in ticket 74
- [x] Of a switch, only the first case is drawn, instead of all of them on top of each other. Done in ticket 74
- [x] Boxes and clicking follow the pose
- [x] Broken or missing animation data leaves the model unposed and does not fail the level
- [x] Differences from the pictures recorded from the original are listed and explained, since the original has no poses
- [x] Real-ROM verification: `us.json` changes are explained model by model, the ROMs in the `forks` test are compared too, and before and after pictures of the common enemies are reviewed

Note: textures scrolled or set by the game at run time are not part of this.

## Result

- 372 placed objects of retail have an animation. Of the 121 models they use, 111 changed in `object_models`; all others are as after ticket 74, and no other section of `us.json` changed.
- 16 behaviors load animations but start one in native code. Those that do not start with the first one are in `ObjectLooks.json`: Bowser, King Bob-omb, Butterfly, Dorrie, Skeeter and Swoop. They are used for decomp ROMs too, while scales are not.
- The frame shown is the one the animation starts with, which is not always frame 0.
- The pictures and picks recorded from the original are compared with the stored models, as the original has no poses, scales or billboards. The helper `with_original_objects` of the viewer tests does that, so areas, textures and cameras are still compared.
- `forks.rs` poses the models of 14 other ROMs and compares some of HackerSM64 with retail. In hacks, some animations change nothing, since the object has another model than the animation is made for.
- Parts turned by native code stay as they are, such as the head of Bowser, and so does everything spawned at run time, such as the body of Pokey or the chain of the Chain Chomp.
