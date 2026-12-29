export type LibraryStats = {
  symbol: number;
  footprint: number;
  step: number;
  persistent: boolean;
  runtime: string;
};
export type PartSource = {
  mpn: string;
  vendor: string;
  url: string;
  kind: 'pdf' | 'pinout' | 'link';
  cached: boolean;
  sha256?: string;
  ratings?: string;
  evidence?: string;
};
export type Summary = {
  total: number;
  uniqueMpn: number;
  missingMpn: number;
  missingGroups: number;
  noDatasheet: number;
  unindexedStep: string[];
  excluded: string[];
  boardOnly: string[];
  flagConflicts: string[];
  extraPcb: string[];
};
export type PartsReport = {
  rows: string[][];
  summary: Summary;
  documents: PartSource[];
  skippedLibraries?: number;
  groups: { value: string; footprint: string; refs: string[] }[];
};
export function filterParts(rows: string[][], term: string, mode: string) {
  const q = term.trim().toLowerCase();
  return rows.filter((row) => {
    if (mode === 'missing' && row[2]) return false;
    if (mode === 'step' && ['indexed','digest_matched'].includes(row[5])) return false;
    if (mode === 'conflict' && !/conflict|difference/.test(row[8])) return false;
    return row.some((field) => field.toLowerCase().includes(q));
  });
}
export function sourcesFor(row: string[], docs: PartSource[]) {
  const mpn = (row[2] || row[7]).toUpperCase();
  return docs.filter((d) => d.mpn.toUpperCase() === mpn);
}
