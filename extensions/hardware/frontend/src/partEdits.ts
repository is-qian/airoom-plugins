export function bomChanges(refs: string[], fields: Record<string, string>) {
  const changes: Record<string, unknown> = { refs };
  for (const [key, raw] of Object.entries(fields)) {
    const value = raw.trim();
    if (value) changes[key] = key === 'dnp' ? value === 'yes' : key === 'lcsc' ? value.toUpperCase() : value;
  }
  return changes;
}

export function customExample(lib: string) {
  return {
    symbol: `(kicad_symbol_lib (version 20231120) (generator "airoom")
   (symbol "Contact" (in_bom yes) (on_board yes)
     (property "Reference" "J" (at 0 2.54 0) (effects (font (size 1.27 1.27))))
     (property "Value" "Contact" (at 0 -2.54 0) (effects (font (size 1.27 1.27))))
     (property "Footprint" "${lib}:Contact" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))
     (symbol "Contact_1_1"
       (circle (center 0 0) (radius 0.95) (stroke (width 0.2) (type default)) (fill (type none)))
       (pin passive line (at -3.81 0 0) (length 2.86)
         (name "P" (effects (font (size 1 1))))
         (number "1" (effects (font (size 1 1))))))))`,
    footprint: `(footprint "Contact" (version 20240108) (generator "airoom")
   (layer "F.Cu") (attr smd)
   (pad "1" smd circle (at 0 0) (size 2 2) (layers "F.Cu" "F.Mask")))`,
  };
}
