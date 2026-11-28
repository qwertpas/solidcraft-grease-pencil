https://github.com/user-attachments/assets/f1c5c924-ba71-4a95-b004-3f3e74c2ea15

# SolidCraft Grease Pencil

Freehand 3D sketching in SolidCraft, inspired by Blender's Grease Pencil. 

Quickly annotate your CAD by drawing on it, great for brainstorming and sharing ideas. Orbit to draw on different planes (set by the camera), and hover over objects to set the depth. Drawings are saved as sketches that can be moved, rotated, copied, or deleted. 

Keyboard shortcut: **G**

Drag while holding Option/Alt to rotate objects and drawings. 

I believe this could also be an efficient way to prompt agents to edit the CAD in a particular way. There could also be an automatic tool that for example, turns a freehand drawing into a closed shape or cutout.


## How can I get this?
Point your agent to this repository to have it apply the changes to your version of SolidCraft.

[Changed source files](source/)

Example to apply the patch for my particular version:
```sh
git clone --depth 1 --branch v0.49.1 https://github.com/tangency-labs/solidcraft.git
cd solidcraft
git apply --check ../grease-pencil-v0.49.1.patch
git apply ../grease-pencil-v0.49.1.patch
cargo build --locked --release -p solidcraft
```
