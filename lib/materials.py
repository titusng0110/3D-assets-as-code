"""glTF-compatible Principled BSDF materials from hexadecimal sRGB colours."""

from math import isfinite
import re

import bpy

from surfaces import FINISHES


def _linear(channel: float) -> float:
    return channel / 12.92 if channel <= 0.04045 else ((channel + 0.055) / 1.055) ** 2.4


def _rgba(color: str, name: str, alpha: float = 1.0) -> tuple[float, float, float, float]:
    if not isinstance(color, str) or not re.fullmatch(r"#?[0-9A-Fa-f]{6}", color):
        raise ValueError(f"{name} must be a six-digit hexadecimal sRGB colour")
    red, green, blue = (_linear(channel / 255) for channel in bytes.fromhex(color.removeprefix("#")))
    return red, green, blue, alpha


def pbr_material(
    name: str, color: str, *, metallic: float = 0.0, roughness: float = 0.7,
    emission_color: str | None = None, emission_strength: float = 0.0,
    wear_color: str | None = None,
    opacity: float = 1.0, double_sided: bool = False, surface: str | None = None,
) -> bpy.types.Material:
    """Create an opaque or alpha-blended PBR material. Emission defaults to base RGB."""
    for parameter, value in (("metallic", metallic), ("roughness", roughness), ("opacity", opacity)):
        if not isfinite(value) or not 0 <= value <= 1:
            raise ValueError(f"{parameter} must be finite and between 0 and 1")
    if not isfinite(emission_strength) or emission_strength < 0:
        raise ValueError("emission_strength must be finite and non-negative")
    base = _rgba(color, "color", opacity)
    emission = _rgba(color if emission_color is None else emission_color, "emission_color")

    if surface is not None and surface not in FINISHES:
        raise ValueError(f"Unknown surface {surface}")
    worn = _rgba(wear_color, "wear_color") if wear_color is not None else None
    material = bpy.data.materials.new(name)
    if worn:
        material["wearColor"] = worn[:3]
    if surface:
        material["surface"] = surface
    material.diffuse_color = base
    material.use_backface_culling = not double_sided
    if opacity < 1:
        material.surface_render_method = "BLENDED"
    inputs = material.node_tree.nodes["Principled BSDF"].inputs
    inputs["Base Color"].default_value = base
    inputs["Metallic"].default_value = metallic
    inputs["Roughness"].default_value = roughness
    inputs["Emission Color"].default_value = emission
    inputs["Emission Strength"].default_value = emission_strength
    inputs["Alpha"].default_value = opacity
    return material
