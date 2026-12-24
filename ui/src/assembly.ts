const labels = {
  boardOnly: ['仅 PCB', 'PCB only'],
  dnp: ['不装配', 'Do not populate'],
  excludedFromBom: ['排除 BOM', 'Excluded from BOM'],
  excludedFromPlacement: ['排除贴装表', 'Excluded from placement'],
} as const;

export type AssemblyFlag = keyof typeof labels;
export type AssemblyChange = [string, AssemblyFlag[] | null, AssemblyFlag[] | null];
export type AssemblySummary = Record<AssemblyFlag, string[]> & { bomCount: number; placementCount: number };

export function assemblyLabel(flag: AssemblyFlag, zh: boolean) {
  return labels[flag][zh ? 0 : 1];
}

export function assemblyGroups(summary: AssemblySummary, zh: boolean) {
  return (Object.keys(labels) as AssemblyFlag[])
    .filter(flag => summary[flag].length > 0)
    .map(flag => ({ label: assemblyLabel(flag, zh), refs: summary[flag] }));
}
