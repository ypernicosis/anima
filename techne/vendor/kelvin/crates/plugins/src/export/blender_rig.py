import base64
import json
import math
import sys

import addon_utils
import bpy
from mathutils import Vector

CONFIG = json.loads(base64.b64decode("__CONFIG_B64__").decode("utf-8"))

LOOKS = {
    "porcelain": {"world": (0.80, 0.79, 0.76), "strength": 0.45, "ground": (0.78, 0.77, 0.74), "key": (1.0, 0.96, 0.90), "fill": (0.86, 0.91, 1.0)},
    "dark": {"world": (0.035, 0.038, 0.045), "strength": 1.0, "ground": (0.030, 0.032, 0.036), "key": (1.0, 0.97, 0.93), "fill": (0.55, 0.68, 1.0)},
    "warm": {"world": (0.52, 0.42, 0.31), "strength": 0.40, "ground": (0.20, 0.12, 0.070), "key": (1.0, 0.86, 0.66), "fill": (0.72, 0.80, 1.0)},
}


def load():
    for item in list(bpy.data.objects):
        bpy.data.objects.remove(item, do_unlink=True)
    path = CONFIG["model"]
    if path.lower().endswith(".pcb3d"):
        if not any(module.__name__ == "pcb2blender_importer" for module in addon_utils.modules()):
            raise RuntimeError("the pcb2blender add-on is not installed in this Blender: export .glb instead")
        addon_utils.enable("pcb2blender_importer", default_set=True)
        bpy.ops.pcb2blender.import_pcb3d(filepath=path)
    else:
        bpy.ops.import_scene.gltf(filepath=path)
    meshes = [item for item in bpy.context.scene.objects if item.type == "MESH"]
    if not meshes:
        raise RuntimeError(f"{path} holds no mesh")
    bpy.context.view_layer.update()
    corners = [item.matrix_world @ Vector(corner) for item in meshes for corner in item.bound_box]
    low = Vector(min(point[axis] for point in corners) for axis in range(3))
    high = Vector(max(point[axis] for point in corners) for axis in range(3))
    return low, high


def material(name, colour, roughness):
    made = bpy.data.materials.new(name)
    made.use_nodes = True
    shader = made.node_tree.nodes["Principled BSDF"]
    shader.inputs["Base Color"].default_value = (*colour, 1.0)
    shader.inputs["Roughness"].default_value = roughness
    return made


def aim(item, target):
    item.rotation_euler = (target - item.location).to_track_quat("-Z", "Y").to_euler()


def light(name, place, colour, power, size, target):
    data = bpy.data.lights.new(name, "AREA")
    data.color = colour
    data.energy = power
    data.size = size
    item = bpy.data.objects.new(name, data)
    item.location = place
    bpy.context.scene.collection.objects.link(item)
    aim(item, target)


def stage(low, high):
    look = LOOKS[CONFIG["look"]]
    scene = bpy.context.scene
    centre = (low + high) / 2
    span = max((high - low).x, (high - low).y)

    world = bpy.data.worlds.new("Kelvin studio")
    world.use_nodes = True
    backdrop = world.node_tree.nodes["Background"]
    backdrop.inputs["Color"].default_value = (*look["world"], 1.0)
    backdrop.inputs["Strength"].default_value = look["strength"]
    scene.world = world

    bpy.ops.mesh.primitive_plane_add(size=span * 40, location=(centre.x, centre.y, low.z - span * 0.004))
    ground = bpy.context.object
    ground.name = "Studio floor"
    ground.data.materials.append(material("Studio floor", look["ground"], 0.72))

    def at(x, y, z):
        return centre + Vector((x, y, z)) * span

    power = span * span * 19
    light("Key softbox", at(-0.75, -0.55, 1.15), look["key"], power, span * 0.75, centre)
    light("Fill softbox", at(1.15, -0.35, 0.55), look["fill"], power * 0.35, span * 1.1, centre)
    light("Rim strip", at(0.25, 1.1, 0.5), (1.0, 1.0, 1.0), power * 0.55, span * 0.35, centre)

    data = bpy.data.cameras.new("Hero camera")
    data.lens = 85
    camera = bpy.data.objects.new("Hero camera", data)
    scene.collection.objects.link(camera)
    scene.camera = camera
    elevation, azimuth = math.radians(CONFIG["elevation"]), math.radians(CONFIG["azimuth"])
    towards = Vector((math.cos(elevation) * math.sin(azimuth), -math.cos(elevation) * math.cos(azimuth), math.sin(elevation)))
    width, height = CONFIG["resolution"]
    scene.render.resolution_x, scene.render.resolution_y = width, height
    camera.location = centre + towards * span * 4
    aim(camera, centre)
    bpy.context.view_layer.update()
    corners = [Vector((x, y, z)) for x in (low.x, high.x) for y in (low.y, high.y) for z in (low.z, high.z)]
    flat = [coordinate for corner in corners for coordinate in corner]
    fitted, _ = camera.camera_fit_coords(bpy.context.evaluated_depsgraph_get(), flat)
    camera.location = centre + (fitted - centre) * 1.09
    aim(camera, centre)
    data.clip_start = span * 0.01
    data.clip_end = span * 100

    scene.render.engine = "CYCLES"
    scene.cycles.samples = CONFIG["samples"]
    scene.cycles.use_denoising = True
    scene.view_settings.view_transform = "AgX"
    scene.view_settings.look = "AgX - Medium High Contrast"


def accelerate(processor):
    if processor:
        bpy.context.scene.cycles.device = "CPU"
        bpy.context.scene.cycles.denoising_use_gpu = False
        return "CPU"
    preferences = bpy.context.preferences.addons["cycles"].preferences
    kind = preferences.compute_device_type
    if kind != "NONE":
        preferences.get_devices()
        if any(device.use and device.type == kind for device in preferences.devices):
            bpy.context.scene.cycles.device = "GPU"
            return kind
    return "CPU"


def show():
    for window in bpy.context.window_manager.windows:
        for area in window.screen.areas:
            if area.type == "VIEW_3D":
                space = area.spaces.active
                space.region_3d.view_perspective = "CAMERA"
                space.shading.type = "RENDERED"
                space.overlay.show_overlays = False


def main():
    low, high = load()
    stage(low, high)
    arguments = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    device = accelerate("--cpu" in arguments)
    if "--render" in arguments:
        scene = bpy.context.scene
        scene.render.filepath = arguments[arguments.index("--render") + 1]
        scene.render.image_settings.file_format = "PNG"
        bpy.ops.render.render(write_still=True)
        print(f"KELVIN_RENDERED device={device} objects={len(scene.collection.objects)}")
    else:
        bpy.app.timers.register(show, first_interval=0.2)


main()
