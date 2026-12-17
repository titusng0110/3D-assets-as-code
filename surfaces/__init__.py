"""Named finishes available to asset scripts through pbr_material(surface=...)."""

from functools import partial

from lib.baking import Finish
from . import recipes


FINISHES = {
    "oak": Finish(recipes.wood, .78, .003, .80, 512),
    "iron": Finish(recipes.iron, .36, .00055, .7),
    "bark": Finish(partial(recipes.wood, bark=True), .65, .009, .75, 512),
    "reed": Finish(recipes.reed, .54, .008, .80, 512),
    "stone": Finish(recipes.stone, .48, .007, .75),
    "linen": Finish(recipes.weave, .22, .0011, .8),
    "trim": Finish(partial(recipes.weave, trim=True), .065, .0008, .8),
    "leather": Finish(recipes.skin, .24, .0012, .65),
    "wool": Finish(recipes.wool, .72, .005, .78, 512),
    "hide": Finish(partial(recipes.skin, hide=True), .43, .005, .70),
    "scales": Finish(recipes.scales, 1.06, .005, .55, 512),
    "membrane": Finish(recipes.membrane, 1.5, .002, .5),
}
