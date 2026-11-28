https://github.com/user-attachments/assets/f1c5c924-ba71-4a95-b004-3f3e74c2ea15

# SolidCraft Grease Pencil

Unofficial patch for freehand 3D sketching in SolidCraft. Press **G** to start.

[Browse the changed source files](source/). The [color picker](grease-pencil-v0.49.1.patch#L2642) and [shader](grease-pencil-v0.49.1.patch#L2805) changes are in the patch.

## Apply to SolidCraft v0.49.1

From a checkout of this patch repository, build with the [upstream build requirements](https://github.com/tangency-labs/solidcraft/blob/v0.49.1/docs/building.md).

```sh
git clone --depth 1 --branch v0.49.1 https://github.com/tangency-labs/solidcraft.git
cd solidcraft
git apply --check ../grease-pencil-v0.49.1.patch
git apply ../grease-pencil-v0.49.1.patch
cargo build --locked --release -p solidcraft
```

Test the executable in `target/release` on a copy of a design. Back up the installed app before replacing its executable. On macOS, replace `Contents/MacOS/SolidCraft` inside the app bundle and re-sign the bundle with `packaging/macos/entitlements.plist`.
