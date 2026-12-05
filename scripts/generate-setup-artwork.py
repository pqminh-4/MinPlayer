"""
Compatibility wrapper: delegates to `scripts/generate-brand-assets.py` (Single-Source
Obsidian Neo-M Brand Asset Pipeline) to regenerate all app icons, setup/uninstall ICOs,
NSIS 24-bit bitmaps, and WebView favicons from `assets/brand/minplayer-master.png`.
"""
from importlib.util import module_from_spec, spec_from_file_location
import os

_HERE = os.path.dirname(os.path.abspath(__file__))
_SPEC = spec_from_file_location("generate_brand_assets", os.path.join(_HERE, "generate-brand-assets.py"))
assert _SPEC and _SPEC.loader
_MOD = module_from_spec(_SPEC)
_SPEC.loader.exec_module(_MOD)


if __name__ == "__main__":
    _MOD.generate_all()
