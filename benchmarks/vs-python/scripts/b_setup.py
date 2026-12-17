"""B setup with stock Blender: tex.png (64x64 colour grid) and notes.txt in the work folder.
    blender -b --python-exit-code 1 --python b_setup.py -- WORKDIR"""
import bpy, sys, os
root = sys.argv[sys.argv.index("--") + 1]
img = bpy.data.images.new("Orig", 64, 64)
img.generated_type = "COLOR_GRID"
img.filepath_raw = os.path.join(root, "tex.png")
img.file_format = "PNG"
img.save()
with open(os.path.join(root, "notes.txt"), "w") as f:
    f.write("original notes\n")
print("SETUP done")