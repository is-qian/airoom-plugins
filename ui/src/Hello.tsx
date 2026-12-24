import { useState } from 'react';

export function Panel({ query }: { query: (params: object) => Promise<unknown> }) {
  const [result, setResult] = useState('');
  return (
    <section className="p-3 text-slate-200">
      <button
        onClick={() =>
          query({ name: 'airoom' }).then(
            (r) => setResult(JSON.stringify(r)),
            (e) => setResult(String(e)),
          )
        }
      >
        Hello
      </button>
      <p>{result}</p>
    </section>
  );
}
