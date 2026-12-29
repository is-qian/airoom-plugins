"""Convert a single downloaded record. All paths are relative to a private staging area."""
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, "converter.whl")
from easyeda2kicad.easyeda.easyeda_importer import EasyedaFootprintImporter, EasyedaSymbolImporter
from easyeda2kicad.kicad.export_kicad_footprint import ExporterFootprintKicad
from easyeda2kicad.kicad.export_kicad_symbol import ExporterSymbolKicad

code = sys.argv[1]
lib = "LCSC_" + code
data = json.loads(Path("source.json").read_bytes())["result"]
symbol = EasyedaSymbolImporter(data).get_symbol()
footprint = EasyedaFootprintImporter(data).get_footprint()
if symbol.info.lcsc_id != code or footprint.info.lcsc_id not in ("", code):
    sys.exit(2)
sym_path = lib + ".kicad_sym"
if not ExporterSymbolKicad(symbol=symbol, lib_path=sym_path, custom_fields={}).save_to_lib(
    lib_path=sym_path, footprint_lib_name=lib, overwrite=False
):
    sys.exit(3)

model = footprint.model_3d
if model and re.fullmatch("[0-9a-fA-F]{32}", model.uuid):
    Path("model.id").write_text(model.uuid)
    model.name = lib
    ExporterFootprintKicad(footprint=footprint).export(
        footprint_full_path="with-model.kicad_mod",
        model_3d_path="${KIPRJMOD}",
        model_3d_extension="step",
    )
footprint.model_3d = None
ExporterFootprintKicad(footprint=footprint).export(
    footprint_full_path="part.kicad_mod", model_3d_path="${KIPRJMOD}"
)
