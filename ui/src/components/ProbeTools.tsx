import { useState } from 'react';

export type Destination = 'source' | 'pcb' | 'components' | 'bom' | 'assembly' | 'plot' | 'copper';
export function ProbeTools({
  zh,
  disabled,
  board,
  schematic,
  focus,
  go,
  plots,
}: {
  zh: boolean;
  disabled: boolean;
  board: boolean;
  schematic: boolean;
  focus: string;
  go: (ref: string, dest: Destination) => void;
  plots: boolean;
}) {
  const [value, edit] = useState(focus);
  const ref = value.trim();
  const buttons: [Destination, string, boolean][] = [
    ['source', zh ? '原理图定位' : 'Sheet map', schematic],
    ['pcb', zh ? 'PCB 定位' : 'PCB map', board],
    ['plot', zh ? '原图高亮' : 'Sheet SVG', schematic && plots],
    ['copper', zh ? '板图高亮' : 'Board SVG', board && plots],
    ['assembly', '3D', board],
    ['bom', zh ? '查 BOM' : 'Find in BOM', schematic && plots],
    ['components', zh ? '器件审查' : 'Part review', schematic && plots],
  ];
  return (
    <form
      className="flex flex-wrap gap-1 items-center rounded border border-slate-700 bg-slate-900/50 p-1.5"
      onSubmit={(e) => {
        e.preventDefault();
        if (ref && !disabled) go(ref, schematic ? 'source' : 'pcb');
      }}
    >
      <input
        type="search"
        value={value}
        maxLength={128}
        onChange={(e) => edit(e.target.value)}
        disabled={disabled}
        className="min-w-20 w-24 grow rounded border border-slate-700 bg-slate-950 text-slate-100 px-2 py-1.5"
        aria-label={zh ? '联动位号' : 'Probe reference'}
        placeholder={
          zh
            ? '按位号联动原理图、PCB、3D 和 BOM，如 U1'
            : 'Cross-probe schematic, PCB, 3D and BOM by ref, e.g. U1'
        }
      />
      {ref &&
        buttons
          .filter(([, , show]) => show)
          .map(([dest, title]) => (
            <button
              type="button"
              key={dest}
              className="text-teal-200 px-1 py-1 enabled:cursor-pointer disabled:text-slate-500"
              disabled={disabled || !ref}
              onClick={() => go(ref, dest)}
            >
              {title}
            </button>
          ))}
    </form>
  );
}
