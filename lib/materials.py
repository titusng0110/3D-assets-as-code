"""Create glTF-compatible Principled BSDF materials."""

import bpy


def linear_channel(srgb):
    if srgb <= 0.04045:
        return srgb / 12.92
    return ((srgb + 0.055) / 1.055) ** 2.4


def pbr_material(name, color, *, metallic=0.0, roughness=0.7):
    """Make an opaque material from a six-digit sRGB hex color."""
    rgb = tuple(linear_channel(channel / 255) for channel in bytes.fromhex(color))
    rgba = (*rgb, 1.0)
    material = bpy.data.materials.new(name)
    material.diffuse_color = rgba
    material.use_nodes = True
    shader = material.node_tree.nodes.get("Principled BSDF")
    shader.inputs["Base Color"].default_value = rgba
    shader.inputs["Metallic"].default_value = metallic
    shader.inputs["Roughness"].default_value = roughness
    return material
