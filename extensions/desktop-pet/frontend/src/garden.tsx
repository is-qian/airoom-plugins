export function Garden() {
  return (
    <div className="pet-view" aria-hidden="true">
      <div className="pet-orb" />
      <svg viewBox="0 0 340 250" preserveAspectRatio="none">
        <g className="pet-clouds" fill="currentColor">
          <path d="M-8 89q3-10 20-9c6-25 39-23 44-6q22-5 27 10q17-1 19 5Z" />
          <path d="M200 69q3-7 16-7q4-14 21-10c10-25 43-20 45 3q14-5 23 7q15 0 20 7Z" />
          <path d="M98 36q4-6 14-5q9-17 24-3q12-1 17 8Z" opacity=".58" />
        </g>
        <g className="pet-stars" fill="#fff6cb">
          <path d="M96 16q0 7 6 8q-6 0-6 8q0-8-6-8q6-1 6-8M268 73q1 9 8 9q-7 1-8 9q-1-8-8-9q7 0 8-9M30 108l2 5 4 1-4 1-2 5-1-5-5-1 5-1Z" />
          {[[22,31],[120,55],[184,16],[232,44],[280,120],[315,68],[67,97],[157,33],[209,76],[102,129],[299,94]].map(([x,y]) => (
            <circle key={x} cx={x} cy={y} r="1.4" />
          ))}
        </g>
        <path fill="var(--far)" d="M0 150Q46 102 108 145T230 151Q283 103 340 126V250H0Z" />
        <g fill="var(--hill)">
          <path d="M0 151C92 143 106 204 202 178S296 136 340 149V250H0Z" />
          <path d="M287 160v-17h-11l9-15h-5l9-18 10 18h-5l9 15h-11v17Zm25-6v-18h-9l8-12h-4l8-16 8 16h-4l8 12h-9v18Z" />
        </g>
        <path fill="var(--grass)" d="M0 180Q56 167 152 198T340 174V250H0Z" />
        <g fill="var(--bloom)">
          {[[24,207],[52,224],[76,194],[264,220],[296,206],[318,230]].map(([x,y]) => (
            <path key={x} transform={`translate(${x} ${y})`} d="M0-1c-5-6-8 2-2 2-3 5 4 7 4 1 6 0 4-7-1-4 2-6-5-5-1 1" />
          ))}
        </g>
      </svg>
    </div>
  );
}
